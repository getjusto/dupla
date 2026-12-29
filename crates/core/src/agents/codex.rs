//! Codex through its app server (`codex app-server`), the interface OpenAI documents for other
//! apps. It runs with a home of its own and the connection `codex_account.rs` gives it.
//!
//! It works in its automatic mode, as in T3 Code, with the whole Mac to read and the internet:
//! another run of the model reviews what it changes outside the folder and every tool that changes
//! something, and only what it leaves open is asked.
//!
//! <https://learn.chatgpt.com/docs/app-server>

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};
use uuid::Uuid;

use super::codex_account::Connection;
use super::install::Program;
use super::process::{self, JsonProcess};
use super::{
    AgentEvent, Answer, GATEWAY_TOKEN_VARIABLE, Inbox, Input, Message, Outcome, Request,
    TOOL_TIMEOUT_SECONDS, Turn, output, script,
};
use crate::error::{AppError, ErrorCode, Result};
use crate::files;
use crate::gateway::APP_SERVER;
use crate::identity::{APP_ID, APP_NAME, APP_VERSION};
use crate::mcp;
use crate::model::{
    Activity, ActivityStatus, AgentAccount, AgentModel, Approval, ApprovalDecision, ApprovalKind,
    ApprovalStatus, AskedQuestion, QuestionOption,
};
use crate::programs::ProjectProgram;
use crate::system::TEMPORARY_VARIABLES;

/// Codex can only share a session kept in a file: in the Keychain it belongs to one folder.
const SESSION_IN_FILE: &str = "cli_auth_credentials_store=\"file\"";
const INTERRUPT_TIMEOUT: Duration = Duration::from_secs(3);
const IMAGE_EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];
/// Codex silently cuts longer entries of `additionalContext`: 1,000 tokens of 4 bytes.
const MAX_CONTEXT_BYTES: usize = 4_000;

#[derive(Debug)]
pub struct Codex<'a> {
    pub program: &'a Program,
    pub home: &'a Path,
    pub connection: &'a Connection,
}

/// `value` as TOML: its strings are written like JSON's.
fn toml(value: impl serde::Serialize) -> String {
    serde_json::to_string(&value).unwrap_or_default()
}

impl Codex<'_> {
    pub async fn run(
        &self,
        turn: &Turn,
        inbox: &mut Inbox,
        on_event: &mut (dyn FnMut(AgentEvent) + Send),
    ) -> Result<Outcome> {
        write_rules(self.home, turn.program.as_ref())?;
        let mut server = self.start(&self.settings(turn), Some(turn)).await?;
        let mut thread = json!({
            "cwd": turn.folder,
            "approvalPolicy": "on-request",
            "approvalsReviewer": "auto_review",
            "modelProvider": self.connection.provider(),
        });
        if let Some(model) = &turn.model {
            thread["model"] = json!(model);
        }
        let method = match &turn.native_id {
            Some(id) => {
                thread["threadId"] = json!(id);
                thread["excludeTurns"] = json!(true);
                "thread/resume"
            }
            None => "thread/start",
        };
        let started = server.request(method, thread).await?;
        let thread_id = started["thread"]["id"].clone();
        if let (None, Some(id)) = (&turn.native_id, thread_id.as_str()) {
            on_event(AgentEvent::Started { id: id.to_string() });
        }

        let mut start = json!({
            "threadId": thread_id,
            "input": input(&turn.message),
            "additionalContext": additional_context(turn),
        });
        if let Some(effort) = &turn.effort {
            start["effort"] = json!(effort);
        }
        let started = server.request("turn/start", start).await?;
        let mut work = Work {
            ids: json!({"threadId": thread_id, "expectedTurnId": started["turn"]["id"]}),
            requests: HashMap::new(),
            steers: Vec::new(),
            arguments: HashMap::new(),
            denials: HashMap::new(),
            was_blocked: false,
        };
        let result = work.follow(&mut server, inbox, on_event).await;
        for steer in work.steers {
            inbox.keep(steer.message);
        }
        result
    }

    fn settings(&self, turn: &Turn) -> Vec<String> {
        let mut settings = vec![
            format!("permissions.{APP_ID}.filesystem={}", filesystem(turn)),
            format!("permissions.{APP_ID}.network={{enabled=true}}"),
            format!("default_permissions={}", toml(APP_ID)),
        ];
        let access = &turn.access;
        let key = format!("mcp_servers.{APP_SERVER}");
        settings.extend([
            format!("{key}.url={}", toml(&access.url)),
            format!(
                "{key}.bearer_token_env_var={}",
                toml(GATEWAY_TOKEN_VARIABLE)
            ),
            // Reviews what isn't read-only.
            format!("{key}.default_tools_approval_mode=\"auto\""),
            format!("{key}.tool_timeout_sec={TOOL_TIMEOUT_SECONDS}"),
            format!("{key}.startup_timeout_sec=30"),
        ]);
        let unreviewed = access.unreviewed.iter();
        settings
            .extend(unreviewed.map(|tool| format!("{key}.tools.{tool}.approval_mode=\"approve\"")));
        for (index, server) in turn.mcp_servers.iter().enumerate() {
            let key = format!("mcp_servers.{}", toml(&server.id));
            let env = mcp::env_for(index, server);
            settings.extend([
                format!("{key}.url={}", toml(&server.url)),
                format!("{key}.default_tools_approval_mode=\"auto\""),
                format!("{key}.tool_timeout_sec={TOOL_TIMEOUT_SECONDS}"),
                format!("{key}.startup_timeout_sec=30"),
            ]);
            if let Some(var) = env.bearer_var {
                settings.push(format!("{key}.bearer_token_env_var={}", toml(var)));
            }
            if !env.header_vars.is_empty() {
                let pairs: Vec<String> = env
                    .header_vars
                    .iter()
                    .map(|(name, var)| format!("{}={}", toml(name), toml(var)))
                    .collect();
                settings.push(format!("{key}.env_http_headers={{{}}}", pairs.join(", ")));
            }
            settings.extend(
                server
                    .unreviewed
                    .iter()
                    .map(|tool| format!("{key}.tools.{}.approval_mode=\"approve\"", toml(tool))),
            );
        }
        if let Some(program) = &turn.program {
            let path = program.search_path(&self.program.search_path());
            let path = [("PATH", path.to_string_lossy().into_owned())];
            let env = program.env.iter();
            let env = env.map(|(name, value)| (name.as_str(), value.clone()));
            let env: Vec<String> = path
                .into_iter()
                .chain(env)
                .map(|(name, value)| format!("{name}={}", toml(value)))
                .collect();
            settings.push(format!(
                "shell_environment_policy.set={{{}}}",
                env.join(", ")
            ));
        }
        settings
    }

    /// The models Codex offers.
    pub async fn models(&self) -> Result<Vec<AgentModel>> {
        let mut server = self.start(&[], None).await?;
        let answer = server.request("model/list", json!({})).await?;
        Ok(answer["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|model| model["hidden"] != true)
            .filter_map(|model| {
                let text = |name: &str| model[name].as_str().map(String::from);
                Some(AgentModel {
                    id: text("model")?,
                    name: text("displayName")?,
                    description: text("description").filter(|text| !text.is_empty()),
                    efforts: model["supportedReasoningEfforts"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|option| option["reasoningEffort"].as_str().map(String::from))
                        .collect(),
                    default_effort: text("defaultReasoningEffort"),
                    is_default: model["isDefault"] == true,
                })
            })
            .collect())
    }

    /// Who Codex is signed in as.
    pub async fn account(&self) -> Result<AgentAccount> {
        let mut server = self.start(&[], None).await?;
        let params = json!({"refreshToken": false});
        let answer = server.request("account/read", params).await?;
        let account = &answer["account"];
        Ok(match account["type"].as_str() {
            Some("chatgpt") => AgentAccount::SignedIn {
                email: account["email"].as_str().map(String::from),
            },
            Some(_) => AgentAccount::ApiKey,
            // A provider that needs no account.
            None if answer["requiresOpenaiAuth"] == false => AgentAccount::ApiKey,
            None => AgentAccount::None,
        })
    }

    /// Codex's own sign-in. Ends when the person finishes in the page.
    pub async fn sign_in(&self, on_page: impl FnOnce(&str) + Send) -> Result<()> {
        let mut server = self.start(&[], None).await?;
        let params = json!({"type": "chatgpt"});
        let started = server.request("account/login/start", params).await?;
        let page = started["authUrl"].as_str();
        on_page(page.ok_or_else(|| failure("Codex gave no sign-in page"))?);
        while let Some(message) = server.process.next().await? {
            let end = &message["params"];
            if message["method"] == "account/login/completed"
                && end["loginId"] == started["loginId"]
            {
                return if end["success"] == true {
                    Ok(())
                } else {
                    let detail = end["error"].as_str().unwrap_or("not completed");
                    Err(AppError::new(ErrorCode::SignInFailed, detail))
                };
            }
        }
        Err(server.process.failure().await)
    }

    /// Deletes a conversation from Codex's own history. One that isn't there is already deleted.
    pub async fn delete_conversation(&self, id: &str) -> Result<()> {
        let mut server = self.start(&[], None).await?;
        let params = json!({"threadId": id});
        match server.request("thread/delete", params).await {
            Err(error) if error.detail.contains("no rollout found") => Ok(()),
            result => result.map(drop),
        }
    }

    async fn start(&self, settings: &[String], turn: Option<&Turn>) -> Result<Server> {
        let base = [
            SESSION_IN_FILE.to_string(),
            "approval_policy=\"on-request\"".to_string(),
            "approvals_reviewer=\"auto_review\"".to_string(),
            // Lets it ask the person, with options, in the middle of its work.
            "features.default_mode_request_user_input=true".to_string(),
            "suppress_unstable_features_warning=true".to_string(),
            // Commands get no variable but the basic ones, so no credential.
            "shell_environment_policy.inherit=\"core\"".to_string(),
            // The person's shell files could put another program before the project's.
            "allow_login_shell=false".to_string(),
            // The person's own skills are for their other work.
            "skills.include_instructions=false".to_string(),
            "skills.bundled.enabled=false".to_string(),
            "web_search=\"live\"".to_string(),
            // Of no use here.
            "features.image_generation=false".to_string(),
            "features.apps=false".to_string(),
            "features.plugins=false".to_string(),
            "features.multi_agent=false".to_string(),
            "features.memories=false".to_string(),
            "check_for_update_on_startup=false".to_string(),
        ];
        let mut command = process::command(self.program);
        command.args(["app-server", "--listen", "stdio://"]);
        // The one of Windows 11 where there is one, and if not the one that doesn't ask for an
        // administrator.
        let sandbox = [
            "features.prefer_mxc=true".to_string(),
            "windows.sandbox=\"unelevated\"".to_string(),
        ];
        let sandbox = sandbox.iter().filter(|_| cfg!(windows));
        for setting in base.iter().chain(sandbox).chain(settings) {
            command.args(["-c", setting]);
        }
        command.env("CODEX_HOME", self.home);
        if let Some(turn) = turn {
            command
                .current_dir(&turn.folder)
                .envs(
                    TEMPORARY_VARIABLES
                        .iter()
                        .map(|name| (name, turn.chat_dir.temporary())),
                )
                .env(GATEWAY_TOKEN_VARIABLE, &turn.access.token);
            for (index, server) in turn.mcp_servers.iter().enumerate() {
                command.envs(mcp::env_for(index, server).env);
            }
        }
        let mut server = Server {
            process: JsonProcess::spawn(command)?,
            last_id: 0,
        };
        server
            .request(
                "initialize",
                json!({
                    "clientInfo": {"name": APP_NAME, "title": APP_NAME, "version": APP_VERSION},
                    "capabilities": {"experimentalApi": true, "requestAttestation": false},
                }),
            )
            .await?;
        server
            .process
            .send(&json!({"method": "initialized"}))
            .await?;
        Ok(server)
    }
}

/// What commands can read and write without leaving the sandbox, as an inline TOML table: they
/// read the whole Mac and write in the workspace and the temporary folders.
///
/// Nothing can be denied here: with a denied path Codex keeps every command in the sandbox, even
/// the ones a rule or the review let out, and the project's program can't start inside.
fn filesystem(turn: &Turn) -> String {
    // Other assistants run what these say when the person opens them in this folder, and
    // they may not be in a sandbox. Only here and not in the folders inside: a pattern for
    // those would also stop Codex from moving or deleting folders.
    let configuration = [
        ".agents",
        ".claude",
        ".codex",
        ".git",
        ".mcp.json",
        ".vscode",
    ]
    .map(|name| format!("{}=\"read\"", toml(name)))
    .join(", ");
    let shared = if cfg!(windows) {
        ""
    } else {
        "\":slash_tmp\"=\"write\", "
    };
    format!(
        "{{\":root\"=\"read\", \":workspace_roots\"={{\".\"=\"write\", {configuration}}}, \
         {shared}{}=\"write\"}}",
        toml(turn.chat_dir.temporary()),
    )
}

/// The commands of the project's program that run at once, outside Codex's sandbox: they have
/// their own. <https://developers.openai.com/codex/rules>
fn write_rules(home: &Path, program: Option<&ProjectProgram>) -> Result<()> {
    let rules: String = program
        .into_iter()
        .flat_map(|program| {
            program.unreviewed.iter().map(|rule| {
                let words: Vec<&String> = [&program.command].into_iter().chain(rule).collect();
                format!(
                    "prefix_rule(pattern = {}, decision = \"allow\")\n",
                    toml(words)
                )
            })
        })
        .collect();
    let folder = home.join("rules");
    files::create_private_dir(&folder)?;
    files::write_private(&folder.join("project.rules"), rules.as_bytes())
}

fn input(message: &Message) -> Vec<Value> {
    let mut input = vec![json!({"type": "text", "text": message.text, "text_elements": []})];
    let images = message.attachments.iter().filter(|path| {
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                IMAGE_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
            })
    });
    input.extend(images.map(|path| json!({"type": "localImage", "path": path})));
    input
}

/// The app's instructions, as entries Codex keeps apart from the conversation. It sorts them by
/// name, and only repeats to the model the ones that changed.
fn additional_context(turn: &Turn) -> Value {
    let sections = turn
        .instructions
        .sections()
        .flat_map(|(name, text)| split(text, MAX_CONTEXT_BYTES).map(move |part| (name, part)));
    sections
        .enumerate()
        .map(|(index, (name, text))| {
            (
                format!("{APP_ID}_{:02}_{name}", index + 1),
                json!({"kind": "application", "value": text}),
            )
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// Parts of `text` of at most `max` bytes, cut at line ends where possible.
fn split(text: &str, max: usize) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let end = if rest.len() <= max {
            rest.len()
        } else {
            let limit = rest.floor_char_boundary(max);
            rest[..limit].rfind('\n').map_or(limit, |line| line + 1)
        };
        let (part, after) = rest.split_at(end);
        rest = after;
        Some(part)
    })
}

struct Server {
    process: JsonProcess,
    last_id: u64,
}

impl Server {
    async fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        let id = self.send_request(method, params).await?;
        while let Some(message) = self.process.next().await? {
            if message.get("method").is_none() && message["id"] == id {
                return match message.get("error") {
                    Some(error) => Err(failure(error["message"].as_str().unwrap_or(method))),
                    None => Ok(message["result"].clone()),
                };
            }
            // Before the turn there is nothing to ask.
            if let (Some(id), Some(_)) = (message.get("id"), message.get("method")) {
                self.refuse(id).await?;
            }
        }
        Err(self.process.failure().await)
    }

    /// Sends a request and answers its id.
    async fn send_request(&mut self, method: &str, params: Value) -> Result<u64> {
        self.last_id += 1;
        self.process
            .send(&json!({"id": self.last_id, "method": method, "params": params}))
            .await?;
        Ok(self.last_id)
    }

    async fn answer(&mut self, id: &Value, result: Value) -> Result<()> {
        self.process
            .send(&json!({"id": id, "result": result}))
            .await
    }

    async fn refuse(&mut self, id: &Value) -> Result<()> {
        self.process
            .send(&json!({"id": id, "error": {"code": -32601, "message": "not available"}}))
            .await
    }
}

/// A turn in progress.
struct Work {
    ids: Value,
    /// What Codex is waiting for, by the key given to the app.
    requests: HashMap<String, Waiting>,
    /// Messages sent while it works, until it reads them.
    steers: Vec<Steer>,
    /// Arguments of the tools it called, by item: a blocked one only names it.
    arguments: HashMap<String, Value>,
    /// Why the automatic review blocked an item.
    denials: HashMap<String, String>,
    was_blocked: bool,
}

/// A message sent while Codex works.
#[derive(Debug)]
struct Steer {
    /// Of the request that sends it.
    request: u64,
    /// Codex gives it back in the item of the message, once it reads it.
    id: String,
    message: Message,
}

/// A request of Codex and how to answer it.
#[derive(Debug)]
struct Waiting {
    id: Value,
    kind: WaitingKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WaitingKind {
    /// A command or a change to a file.
    Action,
    Tool,
    Question,
    /// Questions in a message: the answer is another message.
    MessageQuestion,
}

impl Work {
    async fn follow(
        &mut self,
        server: &mut Server,
        inbox: &mut Inbox,
        on_event: &mut (dyn FnMut(AgentEvent) + Send),
    ) -> Result<Outcome> {
        let mut is_stopping = false;
        loop {
            let message = if is_stopping {
                match tokio::time::timeout(INTERRUPT_TIMEOUT, server.process.next()).await {
                    Ok(message) => message?,
                    Err(_) => return Ok(Outcome::Stopped),
                }
            } else {
                tokio::select! {
                    message = server.process.next() => message?,
                    input = inbox.next() => {
                        is_stopping = self.receive(server, input).await?;
                        continue;
                    }
                }
            };
            let Some(message) = message else {
                return if is_stopping {
                    Ok(Outcome::Stopped)
                } else {
                    Err(server.process.failure().await)
                };
            };
            let Some(method) = message["method"].as_str() else {
                self.steered(&message, inbox);
                continue;
            };
            let params = &message["params"];
            if method == "account/rateLimits/updated" {
                if let Some(at) = renewal(&params["rateLimits"]) {
                    on_event(AgentEvent::LimitRenews { at });
                }
                continue;
            }
            // Codex can start helper threads; only this one is the chat.
            let is_chat = params["threadId"] == self.ids["threadId"];
            if let Some(id) = message.get("id") {
                match request(method, params).filter(|_| is_chat) {
                    Some((kind, request)) => {
                        let key = id.to_string();
                        self.requests.insert(
                            key.clone(),
                            Waiting {
                                id: id.clone(),
                                kind,
                            },
                        );
                        on_event(AgentEvent::Asked {
                            key,
                            request,
                            outlives_turn: false,
                        });
                    }
                    None => server.refuse(id).await?,
                }
                continue;
            }
            if !is_chat {
                continue;
            }
            match method {
                "turn/completed" => {
                    let outcome = outcome(&params["turn"])?;
                    // Nobody stopped it: it gave up after several blocks in a row.
                    if outcome == Outcome::Stopped && !is_stopping && self.was_blocked {
                        return Err(AppError::new(ErrorCode::ReviewBlocked, ""));
                    }
                    return Ok(if is_stopping {
                        Outcome::Stopped
                    } else {
                        outcome
                    });
                }
                "serverRequest/resolved" => {
                    let key = params["requestId"].to_string();
                    if self.requests.remove(&key).is_some() {
                        on_event(AgentEvent::Withdrawn { key });
                    }
                }
                _ => {
                    for event in self.events(method, params) {
                        on_event(event);
                    }
                }
            }
        }
    }

    /// Passes on what the person did. Answers whether the turn has to stop.
    async fn receive(&mut self, server: &mut Server, input: Input) -> Result<bool> {
        match input {
            Input::Stop => {
                let params = json!({
                    "threadId": self.ids["threadId"],
                    "turnId": self.ids["expectedTurnId"],
                });
                server.send_request("turn/interrupt", params).await?;
                return Ok(true);
            }
            Input::Message(message) => self.steer(server, message).await?,
            Input::Answer { key, answer } => {
                let Some(waiting) = self.requests.remove(&key) else {
                    return Ok(false);
                };
                if let (WaitingKind::MessageQuestion, Answer::Question(answers)) =
                    (waiting.kind, &answer)
                {
                    if let Some(text) = answers.as_ref().map(super::answers_text) {
                        let message = Message {
                            text,
                            attachments: Vec::new(),
                            items: Vec::new(),
                        };
                        self.steer(server, message).await?;
                    }
                } else {
                    server
                        .answer(&waiting.id, response(waiting.kind, &answer))
                        .await?;
                }
            }
        }
        Ok(false)
    }

    async fn steer(&mut self, server: &mut Server, message: Message) -> Result<()> {
        let mut params = self.ids.clone();
        params["input"] = input(&message).into();
        let id = Uuid::new_v4().to_string();
        params["clientUserMessageId"] = json!(id);
        let request = server.send_request("turn/steer", params).await?;
        self.steers.push(Steer {
            request,
            id,
            message,
        });
        Ok(())
    }

    /// The answer to a message sent while Codex worked. One that arrived too late waits for the
    /// next turn.
    fn steered(&mut self, answer: &Value, inbox: &mut Inbox) {
        if answer.get("error").is_none() {
            return;
        }
        let place = self
            .steers
            .iter()
            .position(|steer| answer["id"] == steer.request);
        if let Some(place) = place {
            inbox.keep(self.steers.remove(place).message);
        }
    }

    fn events(&mut self, method: &str, params: &Value) -> Vec<AgentEvent> {
        let item = &params["item"];
        let id = || item["id"].as_str().map(String::from);
        match (method, item["type"].as_str()) {
            ("item/started" | "item/completed", Some("userMessage")) => {
                // An older version doesn't say which one it is.
                let is_read = |steer: &Steer| {
                    if item["clientId"].is_null() {
                        item["content"][0]["text"] == steer.message.text
                    } else {
                        item["clientId"] == steer.id
                    }
                };
                if let Some(place) = self.steers.iter().position(is_read) {
                    self.steers.remove(place);
                }
                Vec::new()
            }
            ("item/started", Some("mcpToolCall")) => {
                if let Some(key) = id() {
                    self.arguments
                        .insert(key.clone(), item["arguments"].clone());
                    if let (Some(server), Some(tool)) =
                        (item["server"].as_str(), item["tool"].as_str())
                        && server != APP_SERVER
                    {
                        return vec![AgentEvent::ActivityStarted {
                            key,
                            activity: Activity::Mcp {
                                server: server.to_string(),
                                tool: tool.to_string(),
                            },
                        }];
                    }
                }
                Vec::new()
            }
            ("item/completed", Some("mcpToolCall")) => {
                let Some(server) = item["server"].as_str() else {
                    return Vec::new();
                };
                if server == APP_SERVER {
                    return Vec::new();
                }
                id().map(|key| {
                    let denial = self.denials.remove(&key);
                    let detail = item["error"]["message"]
                        .as_str()
                        .and_then(output)
                        .or(denial.clone());
                    AgentEvent::ActivityDone {
                        end: match (&denial, item["status"].as_str()) {
                            (Some(_), Some("declined")) => ActivityStatus::Denied,
                            (_, Some("completed")) => ActivityStatus::Completed,
                            _ => ActivityStatus::Failed,
                        },
                        output: detail,
                        key,
                    }
                })
                .into_iter()
                .collect()
            }
            ("item/autoApprovalReview/completed", _) => self.reviewed(params).into_iter().collect(),
            ("item/completed", Some("commandExecution" | "fileChange")) => id()
                .map(|key| {
                    let denial = self.denials.remove(&key);
                    AgentEvent::ActivityDone {
                        end: match (&denial, item["status"].as_str()) {
                            (Some(_), Some("declined")) => ActivityStatus::Denied,
                            (_, Some("completed")) => ActivityStatus::Completed,
                            _ => ActivityStatus::Failed,
                        },
                        output: item["aggregatedOutput"]
                            .as_str()
                            .and_then(output)
                            .or(denial),
                        key,
                    }
                })
                .into_iter()
                .collect(),
            // What it looks for is only known once it ends.
            ("item/completed", Some("webSearch")) => id()
                .zip(web_activity(item))
                .map(|(key, activity)| {
                    vec![
                        AgentEvent::ActivityStarted {
                            key: key.clone(),
                            activity,
                        },
                        AgentEvent::ActivityDone {
                            key,
                            end: ActivityStatus::Completed,
                            output: None,
                        },
                    ]
                })
                .unwrap_or_default(),
            ("item/completed", Some("agentMessage")) => {
                id().map(|key| self.message(key, item)).unwrap_or_default()
            }
            _ => event(method, params).into_iter().collect(),
        }
    }

    /// The automatic review ended. An action it blocked never reached the gateway.
    fn reviewed(&mut self, params: &Value) -> Option<AgentEvent> {
        let review = &params["review"];
        if !matches!(review["status"].as_str(), Some("denied" | "timedOut")) {
            return None;
        }
        self.was_blocked = true;
        let reason = review["rationale"].as_str().map(String::from);
        let target = params["targetItemId"].as_str().unwrap_or_default();
        let action = &params["action"];
        if action["type"] != "mcpToolCall" {
            self.denials
                .insert(target.to_string(), reason.unwrap_or_default());
            return None;
        }
        let server = action["server"]
            .as_str()
            .or_else(|| action["serverName"].as_str())
            .unwrap_or(APP_SERVER)
            .to_string();
        Some(AgentEvent::ToolDenied {
            server,
            tool: action["toolName"].as_str()?.to_string(),
            arguments: self.arguments.remove(target).unwrap_or_default(),
            reason,
        })
    }

    /// A finished message, with the questions it may have.
    fn message(&mut self, key: String, item: &Value) -> Vec<AgentEvent> {
        let text = item["text"].as_str().unwrap_or_default().to_string();
        let questions: Vec<AskedQuestion> = item["questions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|question| {
                let title = question["title"].as_str()?.to_string();
                Some(AskedQuestion {
                    id: title.clone(),
                    header: String::new(),
                    question: title,
                    multi_select: false,
                    options: options(&question["options"]),
                })
            })
            .collect();
        let mut events = Vec::new();
        if questions.is_empty() || !text.trim().is_empty() {
            events.push(AgentEvent::TextDone {
                key: key.clone(),
                text,
            });
        }
        if !questions.is_empty() {
            self.requests.insert(
                key.clone(),
                Waiting {
                    id: Value::Null,
                    kind: WaitingKind::MessageQuestion,
                },
            );
            events.push(AgentEvent::Asked {
                key,
                request: Request::Question(questions),
                outlives_turn: true,
            });
        }
        events
    }
}

/// Options as texts or as objects with a label.
fn options(options: &Value) -> Vec<QuestionOption> {
    let options = options.as_array().into_iter().flatten();
    options
        .filter_map(|option| {
            Some(QuestionOption {
                label: option
                    .as_str()
                    .or_else(|| option["label"].as_str())?
                    .to_string(),
                description: option["description"].as_str().map(String::from),
                preview: None,
            })
        })
        .collect()
}

/// What Codex asks of the person. `None` for what the app doesn't offer.
fn request(method: &str, params: &Value) -> Option<(WaitingKind, Request)> {
    let text = |value: &Value| value.as_str().map(String::from);
    let approval = |kind, detail: String| Approval {
        kind,
        detail,
        arguments: None,
        reason: text(&params["reason"]),
        can_allow_in_session: true,
        status: ApprovalStatus::Waiting,
    };
    match method {
        "item/commandExecution/requestApproval" => Some((
            WaitingKind::Action,
            Request::Approval(approval(
                ApprovalKind::Command,
                script(params["command"].as_str()?),
            )),
        )),
        "item/fileChange/requestApproval" => Some((
            WaitingKind::Action,
            Request::Approval(approval(
                ApprovalKind::FileChange,
                text(&params["grantRoot"]).unwrap_or_default(),
            )),
        )),
        "mcpServer/elicitation/request" => {
            let meta = &params["_meta"];
            // Only Codex's own question about a tool. Forms of a provider aren't offered.
            if meta["codex_approval_kind"] != "mcp_tool_call" {
                return None;
            }
            let server = text(&meta["server_name"])
                .or_else(|| text(&params["serverName"]))
                .unwrap_or_else(|| APP_SERVER.to_string());
            Some((
                WaitingKind::Tool,
                Request::Tool {
                    server,
                    tool: text(&meta["tool_name"])?,
                    arguments: meta["tool_params"].clone(),
                    reason: None,
                },
            ))
        }
        "item/tool/requestUserInput" => {
            let questions = params["questions"].as_array()?.iter();
            let questions: Vec<AskedQuestion> = questions
                .filter_map(|question| {
                    Some(AskedQuestion {
                        id: text(&question["id"])?,
                        header: text(&question["header"]).unwrap_or_default(),
                        question: text(&question["question"])?,
                        multi_select: false,
                        options: options(&question["options"]),
                    })
                })
                .collect();
            Some((WaitingKind::Question, Request::Question(questions)))
        }
        _ => None,
    }
}

/// The person's answer, as Codex expects it.
fn response(kind: WaitingKind, answer: &Answer) -> Value {
    match (kind, answer) {
        (WaitingKind::Action, Answer::Approval(decision)) => json!({"decision": match decision {
            ApprovalDecision::Approve => "accept",
            ApprovalDecision::ApproveInSession => "acceptForSession",
            ApprovalDecision::Decline => "decline",
        }}),
        (WaitingKind::Tool, Answer::Approval(ApprovalDecision::Decline)) => {
            json!({"action": "decline", "content": null, "_meta": null})
        }
        (WaitingKind::Tool, Answer::Approval(decision)) => {
            let is_kept = *decision == ApprovalDecision::ApproveInSession;
            let meta = is_kept.then(|| json!({"persist": "session"}));
            json!({"action": "accept", "content": {}, "_meta": meta})
        }
        (_, Answer::Question(Some(answers))) => {
            let answers: serde_json::Map<String, Value> = answers
                .iter()
                .map(|(id, answers)| (id.clone(), json!({"answers": answers})))
                .collect();
            json!({"answers": answers})
        }
        // Closed without an answer, or an answer to something else.
        _ => json!({"answers": {}}),
    }
}

fn event(method: &str, params: &Value) -> Option<AgentEvent> {
    let item = &params["item"];
    let text = |value: &Value| value.as_str().map(String::from);
    let key = || text(&item["id"]);
    match (method, item["type"].as_str()) {
        ("item/agentMessage/delta", _) => Some(AgentEvent::TextDelta {
            key: text(&params["itemId"])?,
            text: text(&params["delta"])?,
        }),
        ("item/reasoning/summaryTextDelta", _) => Some(AgentEvent::ReasoningDelta {
            key: text(&params["itemId"])?,
            text: text(&params["delta"])?,
        }),
        ("item/reasoning/summaryPartAdded", _) if params["summaryIndex"] != 0 => {
            Some(AgentEvent::ReasoningDelta {
                key: text(&params["itemId"])?,
                text: "\n\n".to_string(),
            })
        }
        ("item/completed", Some("reasoning")) => Some(AgentEvent::ReasoningDone {
            key: key()?,
            text: item["summary"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join("\n\n"),
        }),
        ("item/started", Some("commandExecution")) => Some(AgentEvent::ActivityStarted {
            key: key()?,
            activity: command_activity(item)?,
        }),
        ("item/started", Some("fileChange")) => Some(AgentEvent::ActivityStarted {
            key: key()?,
            activity: Activity::WriteFile {
                path: text(&item["changes"][0]["path"])?,
            },
        }),
        ("error", _) if params["willRetry"] == true => Some(AgentEvent::Retrying),
        _ => None,
    }
}

/// When the limit that is over renews, in milliseconds. `None` while there is some left.
fn renewal(limits: &Value) -> Option<i64> {
    [&limits["primary"], &limits["secondary"]]
        .into_iter()
        .filter(|window| {
            window["usedPercent"]
                .as_f64()
                .is_some_and(|used| used >= 100.0)
        })
        .filter_map(|window| window["resetsAt"].as_i64())
        .max()
        .map(|seconds| seconds * 1000)
}

/// What Codex looked for on the web, or the page it read there.
fn web_activity(item: &Value) -> Option<Activity> {
    let action = &item["action"];
    let text = |value: &Value| {
        let text = value.as_str().filter(|text| !text.is_empty());
        text.map(String::from)
    };
    if let Some(url) = text(&action["url"]) {
        return Some(Activity::ReadPage { url });
    }
    let query = text(&action["query"]).or_else(|| text(&item["query"]))?;
    Some(Activity::SearchWeb { query })
}

/// What a command does, when Codex recognizes it.
fn command_activity(item: &Value) -> Option<Activity> {
    let actions = item["commandActions"].as_array()?;
    if let [action] = actions.as_slice() {
        let text = |name: &str| action[name].as_str().map(String::from);
        match action["type"].as_str() {
            Some("read") => {
                return Some(Activity::ReadFile {
                    path: text("path")?,
                });
            }
            Some("search") if action["query"].is_string() => {
                return Some(Activity::SearchFiles {
                    query: text("query")?,
                });
            }
            _ => {}
        }
    }
    Some(Activity::Command {
        command: script(item["command"].as_str()?),
    })
}

fn outcome(turn: &Value) -> Result<Outcome> {
    match turn["status"].as_str() {
        Some("failed") => {}
        Some("interrupted") => return Ok(Outcome::Stopped),
        _ => return Ok(Outcome::Finished),
    }
    let error = &turn["error"];
    let detail = [&error["message"], &error["additionalDetails"]]
        .iter()
        .filter_map(|text| text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let specific = failure(&detail);
    if specific.code != ErrorCode::AgentFailed {
        return Err(specific);
    }
    let info = &error["codexErrorInfo"];
    // `{"responseTooManyFailedAttempts": {"httpStatusCode": 429}}`
    let status = info
        .as_object()
        .and_then(|info| info.values().next()?["httpStatusCode"].as_u64());
    let code = match (info.as_str(), status) {
        (
            Some(
                "usageLimitExceeded"
                | "apiKeySpendLimitExceeded"
                | "projectSpendLimitExceeded"
                | "organizationSpendLimitExceeded"
                | "rateLimitExceeded",
            ),
            _,
        )
        | (_, Some(429)) => ErrorCode::UsageLimitReached,
        (Some("unauthorized"), _) | (_, Some(401)) => ErrorCode::AgentNotSignedIn,
        _ => ErrorCode::AgentFailed,
    };
    Err(AppError::new(code, detail))
}

/// An error with the code OpenAI put in its text.
fn failure(detail: &str) -> AppError {
    let code = if detail.contains("insufficient_quota") {
        ErrorCode::UsageLimitReached
    } else {
        ErrorCode::AgentFailed
    };
    AppError::new(code, detail)
}
