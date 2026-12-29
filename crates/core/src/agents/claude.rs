//! Claude Code, the program Anthropic publishes, unmodified, with the session it already has.
//!
//! It keeps the session where only its own folder can find it, so it runs with the person's
//! (`folder.rs`): what they have there for other work stays out with options. Those options also
//! leave out where it connects, so that is passed to it. The app never reads the session, and
//! signing in is Claude Code's own.
//!
//! The chat drives it ([`Claude::run`]). In the terminal it is the original interface
//! ([`terminal_command`]).
//!
//! Read `docs/ai-providers.md` before giving the app to other people: Anthropic has rules.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::Duration;

use portable_pty::CommandBuilder;
use serde_json::{Value, json};
use url::Url;
use uuid::Uuid;

use super::folder::Folder;
use super::install::Program;
use super::process::{self, JsonProcess};
use super::{
    AgentEvent, Answer, GATEWAY_TOKEN_VARIABLE, Inbox, Input, Message, Outcome, Request,
    TOOL_TIMEOUT_SECONDS, Turn, app_tool, output,
};
use crate::dev;
use crate::error::{AppError, ErrorCode, Result};
use crate::files::{self, ChatDir};
use crate::gateway::{APP_SERVER, Access};
use crate::mcp::{self, ReadyMcpServer};
use crate::model::{
    Activity, ActivityStatus, AgentAccount, AgentModel, Approval, ApprovalDecision, ApprovalKind,
    ApprovalStatus, AskedQuestion, QuestionOption,
};
use crate::pictures;
use crate::programs::ProjectProgram;
use crate::system::{self, TEMPORARY_VARIABLES};

/// Commands, files, the web and questions.
const TOOLS: [&str; 9] = [
    SHELL_TOOL,
    "Read",
    "Edit",
    "Write",
    "Glob",
    "Grep",
    "WebSearch",
    "WebFetch",
    QUESTION_TOOL,
];
/// Its terminal. Windows always has PowerShell, and Bash only with a program that few people have.
const SHELL_TOOL: &str = if cfg!(windows) { "PowerShell" } else { "Bash" };
/// Without it, Claude Code looks for Bash first.
const POWERSHELL_VARIABLE: &str = "CLAUDE_CODE_USE_POWERSHELL_TOOL";
/// The folder it uses instead of the default one. With the default one it can't be set: Claude
/// Code would look for the session of another folder.
const FOLDER_VARIABLE: &str = "CLAUDE_CONFIG_DIR";
const ACCOUNT_SERVERS_VARIABLE: &str = "ENABLE_CLAUDEAI_MCP_SERVERS";
const QUESTION_TOOL: &str = "AskUserQuestion";
/// What the `env` of the person's settings says about where Claude Code connects.
const CONNECTION_VARIABLES: [&str; 4] = [
    BASE_URL_VARIABLE,
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_CUSTOM_HEADERS",
];
const BASE_URL_VARIABLE: &str = "ANTHROPIC_BASE_URL";
/// What configures an assistant or runs commands when a program opens the folder. The person
/// isn't asked either: nobody can tell from a card what such a file will do.
const PROTECTED: &str = "Edit(**/.agents/**),Edit(**/.claude/**),Edit(**/.codex/**),\
    Edit(**/.git/**),Edit(**/.mcp.json),Edit(**/.vscode/**)";
/// What the app keeps for itself in its data folder, where the workspaces also are.
const OWN_DATA: [&str; 6] = [
    "dupla.sqlite*",
    "backups/**",
    "codex/**",
    "projects/*/codex/**",
    "projects/*/home/**",
    "projects/*/versions/**",
];
/// Another run of the model reviews every action that isn't read-only, as in T3 Code. Only what
/// it leaves open is asked.
const PERMISSION_MODE: &str = "auto";

/// The file where the program that stands in for the browser, when Claude Code signs in, leaves the
/// address it wanted to open.
const SIGN_IN_PAGE: &str = "page";
const PAGE_CHECK: Duration = Duration::from_millis(100);

#[derive(Debug)]
pub struct Claude<'a> {
    pub program: &'a Program,
    /// The person's.
    pub folder: &'a Folder,
}

/// Deletes a conversation of the chats from the history in `folder`.
pub fn delete_conversation(folder: &Path, session_id: &str) -> Result<()> {
    let Ok(projects) = std::fs::read_dir(folder.join("projects")) else {
        return Ok(());
    };
    for project in projects.flatten() {
        let transcript = project.path().join(format!("{session_id}.jsonl"));
        if transcript.is_file() {
            std::fs::remove_file(transcript)?;
        }
        // Results too long for the transcript.
        let results = project.path().join(session_id);
        if results.is_dir() {
            std::fs::remove_dir_all(results)?;
        }
    }
    Ok(())
}

impl Claude<'_> {
    pub async fn run(
        &self,
        turn: &Turn,
        inbox: &mut Inbox,
        on_event: &mut (dyn FnMut(AgentEvent) + Send),
    ) -> Result<Outcome> {
        let servers = write_servers(&turn.chat_dir, &turn.access, &turn.mcp_servers)?;
        let instructions = write_instructions(&turn.chat_dir, &turn.instructions.text())?;
        let mut command = self.command();
        command
            .args(["--include-partial-messages", "--replay-user-messages"])
            // Without what the person has for other work: their settings, connectors and skills.
            .args(["--setting-sources", "", "--strict-mcp-config"])
            .args(["--permission-mode", PERMISSION_MODE])
            .args(["--permission-prompt-tool", "stdio"])
            .args(["--tools", &TOOLS.join(",")])
            .args(["--disallowedTools", PROTECTED])
            .arg("--mcp-config")
            .arg(servers)
            .arg("--settings")
            .arg(settings_of(turn).to_string())
            .arg("--add-dir")
            .arg(turn.chat_dir.guides())
            .arg("--append-system-prompt-file")
            .arg(instructions)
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
        command.arg("--allowedTools").args(unreviewed(
            &turn.access,
            turn.program.as_ref(),
            &turn.mcp_servers,
        ));
        for (name, value) in timeouts() {
            command.env(name, value);
        }
        if let Some(program) = &turn.program {
            command
                .env("PATH", program.search_path(&self.program.search_path()))
                .envs(program.env.iter().cloned());
        }
        if let Some(model) = &turn.model {
            command.args(["--model", model]);
        }
        if let Some(effort) = &turn.effort {
            command.args(["--effort", effort]);
        }
        if let Some(id) = &turn.native_id {
            command.args(["--resume", id]);
        }

        let mut process = JsonProcess::spawn(command)?;
        process.send(&initialize()).await?;
        let mut work = Work {
            scratch: turn.chat_dir.temporary(),
            ..Work::default()
        };
        work.send(&mut process, turn.message.clone()).await?;
        let result = work.follow(&mut process, inbox, on_event).await;
        for (_, message) in work.unread {
            inbox.keep(message);
        }
        result
    }

    /// The models of the account, with how much each one can reason.
    pub async fn models(&self) -> Result<Vec<AgentModel>> {
        let answer = self.describe().await?;
        let models = answer["models"].as_array().into_iter().flatten();
        Ok(models.filter_map(model).collect())
    }

    /// Who Claude Code is signed in as, with the same options as the chat.
    pub async fn account(&self) -> Result<AgentAccount> {
        let answer = self.describe().await?;
        let account = &answer["account"];
        let has = |name: &str| {
            let value = account[name].as_str();
            value.is_some_and(|value| !value.is_empty() && value != "none")
        };
        Ok(if has("email") || has("subscriptionType") {
            AgentAccount::SignedIn {
                email: account["email"].as_str().map(String::from),
            }
        } else if !has("apiKeySource") && !has("tokenSource") {
            AgentAccount::None
        } else if let Some(name) = provider(&self.folder.path) {
            AgentAccount::Provider { name }
        } else if has("apiKeySource") {
            AgentAccount::ApiKey
        } else {
            AgentAccount::SignedIn { email: None }
        })
    }

    fn connection(&self) -> Vec<(&'static str, String)> {
        let settings = settings(&self.folder.path);
        let value = |name| settings["env"][name].as_str().map(String::from);
        CONNECTION_VARIABLES
            .into_iter()
            .filter_map(|name| Some((name, value(name)?)))
            .collect()
    }

    /// What Claude Code says of itself when it starts.
    async fn describe(&self) -> Result<Value> {
        let mut command = self.command();
        command.args(["--restricted", "--strict-mcp-config", "--tools", ""]);
        let mut process = JsonProcess::spawn(command)?;
        process.send(&initialize()).await?;
        while let Some(message) = process.next().await? {
            if message["type"] == "control_response" {
                return Ok(message["response"]["response"].clone());
            }
        }
        Err(process.failure().await)
    }

    /// Claude Code's own sign-in, for the person's Claude Code and not only for this app.
    /// `on_page` gets the page they have to open. Ends when they finish there.
    pub async fn sign_in(&self, on_page: impl FnOnce(&str) + Send) -> Result<()> {
        let browser = CapturedBrowser::new()?;
        let mut command = self.program();
        command
            .args(["auth", "login", "--claudeai"])
            .env("BROWSER", &browser.program);
        let mut sign_in = std::pin::pin!(process::run(command));
        let failed = |error: AppError| AppError::new(ErrorCode::SignInFailed, error.detail);
        tokio::select! {
            page = browser.page() => on_page(&page),
            ended = &mut sign_in => {
                let printed = ended.map_err(failed)?;
                return Err(AppError::new(ErrorCode::SignInFailed, printed));
            }
        }
        sign_in.await.map(drop).map_err(failed)
    }

    fn program(&self) -> tokio::process::Command {
        let mut command = process::command(self.program);
        if !self.folder.is_default {
            command.env(FOLDER_VARIABLE, &self.folder.path);
        }
        command
    }

    fn command(&self) -> tokio::process::Command {
        let mut command = self.program();
        command
            .args(["--print", "--verbose"])
            .args(["--input-format", "stream-json"])
            .args(["--output-format", "stream-json"])
            // The person's connectors in claude.ai aren't in any configuration.
            .env(ACCOUNT_SERVERS_VARIABLE, "false")
            .envs(self.connection());
        if cfg!(windows) {
            command.env(POWERSHELL_VARIABLE, "1");
        }
        if let Some(url) = dev::setting(dev::ANTHROPIC_API_URL) {
            command.env(BASE_URL_VARIABLE, url);
        }
        command
    }
}

/// A program that Claude Code runs as the browser. It is deleted when this is dropped.
struct CapturedBrowser {
    folder: PathBuf,
    program: PathBuf,
}

impl CapturedBrowser {
    fn new() -> Result<Self> {
        let folder = std::env::temp_dir().join(format!("dupla-{}", Uuid::new_v4()));
        files::create_private_dir(&folder)?;
        let program = system::write_browser(&folder, SIGN_IN_PAGE)?;
        Ok(Self { folder, program })
    }

    /// Waits for the page.
    async fn page(&self) -> String {
        loop {
            if let Ok(page) = std::fs::read_to_string(self.folder.join(SIGN_IN_PAGE)) {
                return page;
            }
            tokio::time::sleep(PAGE_CHECK).await;
        }
    }
}

impl Drop for CapturedBrowser {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.folder) {
            tracing::warn!(%error, "Could not delete the folder of a sign-in");
        }
    }
}

fn initialize() -> Value {
    json!({
        "type": "control_request",
        "request_id": "initialize",
        "request": {"subtype": "initialize"},
    })
}

/// Asks it to leave what it is doing.
fn interruption() -> Value {
    json!({
        "type": "control_request",
        "request_id": "interrupt",
        "request": {"subtype": "interrupt"},
    })
}

/// A model as Claude Code lists it. Its «default» repeats another one of the list.
fn model(model: &Value) -> Option<AgentModel> {
    let id = model["value"].as_str().filter(|id| *id != "default")?;
    // With an API key, «Opus 5.6 · For complex work and everyday tasks · $4/$20 per Mtok». With a
    // subscription only what is in the middle, and the name is apart.
    let text = model["description"].as_str().unwrap_or_default();
    let mut parts = text.split(" · ");
    let (name, description) = match (parts.next(), parts.next()) {
        (Some(name), Some(description)) => (name, description),
        _ => (model["displayName"].as_str().unwrap_or(id), text),
    };
    Some(AgentModel {
        id: id.to_string(),
        name: name.to_string(),
        description: Some(description.to_string()).filter(|text| !text.is_empty()),
        efforts: model["supportedEffortLevels"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|effort| effort.as_str().map(String::from))
            .collect(),
        default_effort: None,
        is_default: id == "opus",
    })
}

/// A turn in progress.
#[derive(Debug, Default)]
struct Work {
    reader: Reader,
    /// A folder for what only lasts a moment.
    scratch: PathBuf,
    /// Messages Claude Code hasn't read yet, by their id, the oldest first.
    unread: VecDeque<(String, Message)>,
    /// What it is waiting for, by the id of the request.
    requests: HashMap<String, Value>,
}

impl Work {
    async fn send(&mut self, process: &mut JsonProcess, message: Message) -> Result<()> {
        let id = Uuid::new_v4().to_string();
        let mut content = vec![json!({"type": "text", "text": message.text})];
        content.extend(pictures::blocks(&message.attachments, &self.scratch).await);
        process
            .send(&json!({
                "type": "user",
                "uuid": id,
                "message": {"role": "user", "content": content},
            }))
            .await?;
        self.unread.push_back((id, message));
        Ok(())
    }

    async fn follow(
        &mut self,
        process: &mut JsonProcess,
        inbox: &mut Inbox,
        on_event: &mut (dyn FnMut(AgentEvent) + Send),
    ) -> Result<Outcome> {
        loop {
            let message = tokio::select! {
                message = process.next() => message?,
                input = inbox.next() => {
                    match input {
                        Input::Stop => {
                            // The signal of Ctrl+C only reaches it in the other systems.
                            if cfg!(windows) {
                                process.send(&interruption()).await?;
                            }
                            process.interrupt().await;
                            return Ok(Outcome::Stopped);
                        }
                        Input::Message(message) => self.send(process, message).await?,
                        Input::Answer { key, answer } => {
                            if let Some(request) = self.requests.remove(&key) {
                                process.send(&response(&key, &request, &answer)).await?;
                            }
                        }
                    }
                    continue;
                }
            };
            let Some(message) = message else {
                return Err(process.failure().await);
            };
            match message["type"].as_str() {
                Some("result") => {
                    outcome(&message)?;
                    if self.unread.is_empty() {
                        return Ok(Outcome::Finished);
                    }
                }
                Some("control_request") => {
                    let key = message["request_id"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string();
                    let request = &message["request"];
                    match (request["subtype"].as_str(), ask(request)) {
                        (Some("can_use_tool"), Some(asked)) => {
                            self.requests.insert(key.clone(), request.clone());
                            on_event(AgentEvent::Asked {
                                key,
                                request: asked,
                                outlives_turn: false,
                            });
                        }
                        _ => process.send(&refusal_of(&key)).await?,
                    }
                }
                Some("control_cancel_request") => {
                    let key = message["request_id"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string();
                    if self.requests.remove(&key).is_some() {
                        on_event(AgentEvent::Withdrawn { key });
                    }
                }
                // It read one of the messages.
                Some("user") if message["isReplay"] == true => {
                    self.unread.retain(|(id, _)| message["uuid"] != *id);
                }
                // Claude Code retries for minutes even when the account can't work.
                Some("system") if message["subtype"] == "api_retry" => {
                    if let Some(code) = refusal(&message["error_status"]) {
                        let detail = message["error"].as_str().unwrap_or("refused");
                        return Err(AppError::new(code, detail));
                    }
                    on_event(AgentEvent::Retrying);
                }
                Some("rate_limit_event") => {
                    if let Some(at) = renewal(&message["rate_limit_info"]) {
                        on_event(AgentEvent::LimitRenews { at });
                    }
                }
                _ => {
                    if let Some(code) = account_error(&message) {
                        let limit = &message["api_error_params"]["rate_limit_info"];
                        if let Some(at) = renewal(limit) {
                            on_event(AgentEvent::LimitRenews { at });
                        }
                        let detail = message["message"]["content"][0]["text"].as_str();
                        return Err(AppError::new(code, detail.unwrap_or("refused")));
                    }
                    for event in self.reader.read(&message) {
                        on_event(event);
                    }
                }
            }
        }
    }
}

/// What Claude Code asks of the person.
fn ask(request: &Value) -> Option<Request> {
    let text = |value: &Value| value.as_str().map(String::from);
    let (name, input) = (request["tool_name"].as_str()?, &request["input"]);
    if name == QUESTION_TOOL {
        return Some(Request::Question(questions(input)));
    }
    let reason = text(&request["decision_reason"]);
    if let Some((server, tool)) = mcp::parse_tool_name(name) {
        return Some(Request::Tool {
            server: server.to_string(),
            tool: tool.to_string(),
            arguments: input.clone(),
            reason,
        });
    }
    let kind = match name {
        "Edit" | "Write" => ApprovalKind::FileChange,
        "Read" | "Glob" | "Grep" => ApprovalKind::FileRead,
        "Bash" | "PowerShell" => ApprovalKind::Command,
        _ => ApprovalKind::Permission,
    };
    Some(Request::Approval(Approval {
        kind,
        detail: text(&input["file_path"])
            .or_else(|| text(&input["command"]))
            .or_else(|| text(&input["pattern"]))
            .or_else(|| text(&input["url"]))
            .or_else(|| text(&input["query"]))
            .or_else(|| text(&request["title"]))
            .unwrap_or_else(|| name.to_string()),
        arguments: None,
        reason,
        can_allow_in_session: request["permission_suggestions"]
            .as_array()
            .is_some_and(|suggestions| !suggestions.is_empty()),
        status: ApprovalStatus::Waiting,
    }))
}

fn questions(input: &Value) -> Vec<AskedQuestion> {
    let text = |value: &Value| value.as_str().map(String::from);
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    list(&input["questions"])
        .iter()
        .filter_map(|question| {
            Some(AskedQuestion {
                // Claude Code expects the answers by the text of the question.
                id: text(&question["question"])?,
                header: text(&question["header"]).unwrap_or_default(),
                question: text(&question["question"])?,
                multi_select: question["multiSelect"] == true,
                options: list(&question["options"])
                    .iter()
                    .filter_map(|option| {
                        Some(QuestionOption {
                            label: text(&option["label"])?,
                            description: text(&option["description"]),
                            preview: text(&option["preview"]),
                        })
                    })
                    .collect(),
            })
        })
        .collect()
}

/// The person's answer to `request`, as Claude Code expects it.
fn response(key: &str, request: &Value, answer: &Answer) -> Value {
    let mut result = match answer {
        Answer::Approval(ApprovalDecision::Decline) | Answer::Question(None) => json!({
            "behavior": "deny",
            "message": match answer {
                Answer::Approval(_) => "The person declined this action, so nothing was done. Ask what they would like instead.",
                Answer::Question(_) => "The person closed the question without answering.",
            },
        }),
        Answer::Approval(decision) => {
            let mut result = json!({"behavior": "allow", "updatedInput": request["input"]});
            if *decision == ApprovalDecision::ApproveInSession {
                result["updatedPermissions"] = request["permission_suggestions"].clone();
            }
            result
        }
        Answer::Question(Some(answers)) => {
            let answers: serde_json::Map<String, Value> = answers
                .iter()
                .map(|(question, answers)| (question.clone(), answers.join(", ").into()))
                .collect();
            json!({
                "behavior": "allow",
                "updatedInput": {"questions": request["input"]["questions"], "answers": answers},
            })
        }
    };
    result["toolUseID"] = request["tool_use_id"].clone();
    json!({
        "type": "control_response",
        "response": {"subtype": "success", "request_id": key, "response": result},
    })
}

fn refusal_of(key: &str) -> Value {
    json!({
        "type": "control_response",
        "response": {"subtype": "error", "request_id": key, "error": "not available"},
    })
}

/// Follows the stream of one turn.
#[derive(Debug, Default)]
struct Reader {
    /// The text and the reasoning being written, and how many there have been.
    open_text: Option<String>,
    open_reasoning: Option<String>,
    written: usize,
    /// The tools of the app it called, by the id of the call: a blocked one only names it.
    calls: HashMap<String, Value>,
    /// The commands it ran, by the id of the call: what they print is shown.
    commands: HashSet<String>,
}

impl Reader {
    fn read(&mut self, message: &Value) -> Vec<AgentEvent> {
        // Helpers of the assistant write their own messages.
        if message["parent_tool_use_id"].is_string() {
            return Vec::new();
        }
        let blocks = || {
            message["message"]["content"]
                .as_array()
                .into_iter()
                .flatten()
        };
        match (message["type"].as_str(), message["subtype"].as_str()) {
            (Some("system"), Some("init")) => message["session_id"]
                .as_str()
                .map(|id| AgentEvent::Started { id: id.to_string() })
                .into_iter()
                .collect(),
            (Some("system"), Some("permission_denied")) => {
                self.denied(message).into_iter().collect()
            }
            (Some("stream_event"), _) => self.read_delta(&message["event"]).into_iter().collect(),
            (Some("assistant"), _) => blocks()
                .filter_map(|block| self.read_block(block))
                .collect(),
            (Some("user"), _) => blocks()
                .filter(|block| block["type"] == "tool_result")
                .filter_map(|block| {
                    let is_error = block["is_error"] == true;
                    let key = block["tool_use_id"].as_str()?;
                    Some(AgentEvent::ActivityDone {
                        key: key.to_string(),
                        end: if is_error {
                            ActivityStatus::Failed
                        } else {
                            ActivityStatus::Completed
                        },
                        output: printed(&block["content"])
                            .filter(|_| is_error || self.commands.contains(key))
                            .as_deref()
                            .and_then(output),
                    })
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The automatic review blocked an action, which didn't start.
    fn denied(&mut self, message: &Value) -> Option<AgentEvent> {
        let reason = message["decision_reason"].as_str().map(String::from);
        let call = message["tool_use_id"].as_str().unwrap_or_default();
        Some(match mcp::parse_tool_name(message["tool_name"].as_str()?) {
            Some((server, tool)) => AgentEvent::ToolDenied {
                server: server.to_string(),
                tool: tool.to_string(),
                arguments: self.calls.remove(call).unwrap_or_default(),
                reason,
            },
            None => AgentEvent::ActivityDone {
                key: call.to_string(),
                end: ActivityStatus::Denied,
                output: reason,
            },
        })
    }

    fn read_delta(&mut self, event: &Value) -> Option<AgentEvent> {
        if event["type"] != "content_block_delta" {
            return None;
        }
        let delta = &event["delta"];
        match delta["type"].as_str()? {
            "text_delta" => Some(AgentEvent::TextDelta {
                key: self.text_key(),
                text: delta["text"].as_str()?.to_string(),
            }),
            "thinking_delta" => Some(AgentEvent::ReasoningDelta {
                key: self.reasoning_key(),
                text: delta["thinking"].as_str()?.to_string(),
            }),
            _ => None,
        }
    }

    fn read_block(&mut self, block: &Value) -> Option<AgentEvent> {
        match block["type"].as_str()? {
            "text" => {
                let key = self.text_key();
                self.open_text = None;
                Some(AgentEvent::TextDone {
                    key,
                    text: block["text"].as_str()?.to_string(),
                })
            }
            "thinking" => {
                let key = self.reasoning_key();
                self.open_reasoning = None;
                Some(AgentEvent::ReasoningDone {
                    key,
                    text: block["thinking"].as_str()?.to_string(),
                })
            }
            "tool_use" => {
                let id = block["id"].as_str()?.to_string();
                let name = block["name"].as_str()?;
                if app_tool(name).is_some() {
                    self.calls.insert(id, block["input"].clone());
                    return None;
                }
                if let Some((server, tool)) = mcp::parse_tool_name(name) {
                    self.calls.insert(id.clone(), block["input"].clone());
                    return Some(AgentEvent::ActivityStarted {
                        key: id,
                        activity: Activity::Mcp {
                            server: server.to_string(),
                            tool: tool.to_string(),
                        },
                    });
                }
                let input = |name: &str| block["input"][name].as_str().map(String::from);
                let activity = match name {
                    "Bash" | "PowerShell" => {
                        self.commands.insert(id.clone());
                        Activity::Command {
                            command: input("command")?,
                        }
                    }
                    "Read" => Activity::ReadFile {
                        path: input("file_path")?,
                    },
                    "Write" | "Edit" => Activity::WriteFile {
                        path: input("file_path")?,
                    },
                    "Glob" | "Grep" => Activity::SearchFiles {
                        query: input("pattern")?,
                    },
                    "WebSearch" => Activity::SearchWeb {
                        query: input("query")?,
                    },
                    "WebFetch" => Activity::ReadPage { url: input("url")? },
                    _ => return None,
                };
                Some(AgentEvent::ActivityStarted { key: id, activity })
            }
            _ => None,
        }
    }

    fn text_key(&mut self) -> String {
        Self::key(&mut self.open_text, &mut self.written)
    }

    fn reasoning_key(&mut self) -> String {
        Self::key(&mut self.open_reasoning, &mut self.written)
    }

    fn key(open: &mut Option<String>, written: &mut usize) -> String {
        open.get_or_insert_with(|| {
            *written += 1;
            format!("text-{written}")
        })
        .clone()
    }
}

fn outcome(result: &Value) -> Result<()> {
    if result["is_error"] != true {
        return Ok(());
    }
    let detail = result["result"]
        .as_str()
        .or_else(|| result["errors"][0].as_str())
        .or_else(|| result["subtype"].as_str())
        .unwrap_or("the turn failed");
    let status = &result["api_error_status"];
    let code = match status.as_u64() {
        Some(429) => ErrorCode::UsageLimitReached,
        _ => refusal(status).unwrap_or(ErrorCode::AgentFailed),
    };
    Err(AppError::new(code, detail))
}

/// When a limit that is over renews, in milliseconds. `None` while there is some left.
fn renewal(limit: &Value) -> Option<i64> {
    let seconds = limit["resetsAt"].as_i64()?;
    (limit["status"] == "rejected").then_some(seconds * 1000)
}

/// What the account of the person can't do, in a message Claude Code wrote itself.
fn account_error(message: &Value) -> Option<ErrorCode> {
    match message["error"].as_str()? {
        "authentication_failed" | "oauth_org_not_allowed" => Some(ErrorCode::AgentNotSignedIn),
        "billing_error" | "rate_limit" => Some(ErrorCode::UsageLimitReached),
        _ => None,
    }
}

/// An answer of Anthropic that trying again won't change.
fn refusal(status: &Value) -> Option<ErrorCode> {
    match status.as_u64()? {
        401 | 403 => Some(ErrorCode::AgentNotSignedIn),
        402 => Some(ErrorCode::UsageLimitReached),
        _ => None,
    }
}

/// A conversation in the original interface.
#[derive(Debug)]
pub struct TerminalSession<'a> {
    pub program: &'a Program,
    /// The person's.
    pub history: &'a Folder,
    pub access: &'a Access,
    /// The program of the project.
    pub tool: Option<&'a ProjectProgram>,
    /// Connected remote HTTP MCP servers for this workspace.
    pub mcp_servers: &'a [ReadyMcpServer],
    pub instructions: &'a str,
    pub folder: &'a Path,
    pub chat_dir: &'a ChatDir,
    pub session_id: &'a str,
    pub is_new: bool,
}

/// The person's settings. Claude Code goes on without the ones it can't read, and so does this.
fn settings(folder: &Path) -> Value {
    let settings = std::fs::read(folder.join("settings.json")).unwrap_or_default();
    serde_json::from_slice(&settings).unwrap_or_default()
}

/// The service the settings in `folder` choose instead of Anthropic's, by its address.
pub fn provider(folder: &Path) -> Option<String> {
    let settings = settings(folder);
    let url = settings["env"][BASE_URL_VARIABLE].as_str()?;
    Url::parse(url).ok()?.host_str().map(String::from)
}

/// Whether the person wants the Claude Code of `folder` to update by itself.
pub fn allows_updates(folder: &Path) -> bool {
    let settings = settings(folder);
    let variables = ["DISABLE_AUTOUPDATER", "DISABLE_UPDATES"];
    !variables.iter().any(|name| {
        let value = settings["env"][name].as_str().unwrap_or_default();
        !["", "0", "false"].contains(&value)
    })
}

/// Whether the person chose the versions that Anthropic releases a week later.
pub fn is_on_stable_channel(folder: &Path) -> bool {
    settings(folder)["autoUpdatesChannel"] == "stable"
}

/// Whether the history in `folder` has a conversation. Claude Code gives it an id before writing
/// it, so one that was stopped at once doesn't exist.
pub fn has_conversation(folder: &Path, session_id: &str) -> bool {
    let Ok(projects) = std::fs::read_dir(folder.join("projects")) else {
        return false;
    };
    let name = format!("{session_id}.jsonl");
    projects
        .flatten()
        .any(|project| project.path().join(&name).is_file())
}

/// The original Claude Code interface, for a terminal.
pub fn terminal_command(session: &TerminalSession<'_>) -> Result<CommandBuilder> {
    let TerminalSession {
        program,
        history,
        access,
        tool,
        mcp_servers,
        instructions,
        folder,
        chat_dir,
        session_id,
        is_new,
    } = *session;
    let mut command = CommandBuilder::new(&program.path);
    command.cwd(folder);
    let path = program.search_path();
    command.env(
        "PATH",
        tool.map_or(path.clone(), |tool| tool.search_path(&path)),
    );
    for (name, value) in tool.into_iter().flat_map(|tool| &tool.env) {
        command.env(name, value);
    }
    command.env("TERM", "xterm-256color");
    command.env("COLORTERM", "truecolor");
    command.env(GATEWAY_TOKEN_VARIABLE, &access.token);
    for (index, server) in mcp_servers.iter().enumerate() {
        for (name, value) in mcp::env_for(index, server).env {
            command.env(name, value);
        }
    }
    if history.is_default {
        command.env_remove(FOLDER_VARIABLE);
    } else {
        command.env(FOLDER_VARIABLE, &history.path);
    }
    for (name, value) in timeouts() {
        command.env(name, value);
    }
    // Only what is in this project: something else's would let the assistant mix them up.
    command.env(ACCOUNT_SERVERS_VARIABLE, "false");
    if cfg!(windows) {
        command.env(POWERSHELL_VARIABLE, "1");
    }
    command.arg("--strict-mcp-config");
    command.arg("--mcp-config");
    command.arg(write_servers(chat_dir, access, mcp_servers)?);
    command.args(["--permission-mode", PERMISSION_MODE]);
    command.arg("--allowedTools");
    command.args(unreviewed(access, tool, mcp_servers));
    command.arg("--add-dir");
    command.arg(chat_dir.guides());
    command.arg("--append-system-prompt-file");
    command.arg(write_instructions(chat_dir, instructions)?);
    command.arg(if is_new { "--session-id" } else { "--resume" });
    command.arg(session_id);
    Ok(command)
}

/// What runs without a review, for `--allowedTools`: tools of the app, project MCP tools, and
/// commands of the project's program.
fn unreviewed(
    access: &Access,
    program: Option<&ProjectProgram>,
    mcp_servers: &[ReadyMcpServer],
) -> Vec<String> {
    let tools = access.unreviewed.iter();
    let tools = tools.map(|tool| format!("mcp__{APP_SERVER}__{tool}"));
    let mcp_tools = mcp_servers.iter().flat_map(|server| {
        server
            .unreviewed
            .iter()
            .map(move |tool| format!("mcp__{}__{tool}", server.id))
    });
    let commands = program.into_iter().flat_map(|program| {
        let rules = program.unreviewed.iter();
        rules.map(|rule| format!("{SHELL_TOOL}({} {} *)", program.command, rule.join(" ")))
    });
    tools.chain(mcp_tools).chain(commands).collect()
}

/// What the chats add to Claude Code's settings. The app's own data has the sessions and the
/// chats of every project.
fn settings_of(turn: &Turn) -> Value {
    let data = rule_path(&turn.data);
    let own = OWN_DATA.map(|path| format!("Read(/{data}/{path})"));
    json!({"permissions": {"deny": own}})
}

/// A path as Claude Code writes it in its rules: `C:\\Users` is `/c/Users`.
fn rule_path(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    match path.split_once(":/") {
        Some((disk, inside)) if cfg!(windows) => {
            format!("/{}/{inside}", disk.to_ascii_lowercase())
        }
        _ => path,
    }
}

/// Leaves the app's instructions in a file: Windows doesn't start a program with so much text.
fn write_instructions(chat_dir: &ChatDir, text: &str) -> Result<PathBuf> {
    let path = chat_dir.instructions_file();
    files::write_private(&path, text.as_bytes())?;
    Ok(path)
}

/// The text of a tool's result.
fn printed(content: &Value) -> Option<String> {
    let text = content.as_str().map(String::from);
    text.or_else(|| {
        let blocks = content.as_array()?.iter();
        Some(blocks.filter_map(|block| block["text"].as_str()).collect())
    })
}

/// A tool can take as long as a page or a provider needs.
fn timeouts() -> [(&'static str, String); 2] {
    let milliseconds = (TOOL_TIMEOUT_SECONDS * 1000).to_string();
    [
        ("MCP_TOOL_TIMEOUT", milliseconds.clone()),
        ("CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT", milliseconds),
    ]
}

/// Writes the app's MCP server and every connected remote MCP server of the workspace. Secrets
/// stay in environment variables: Claude Code expands `${VAR}` in headers.
fn write_servers(
    chat_dir: &ChatDir,
    access: &Access,
    mcp_servers: &[ReadyMcpServer],
) -> Result<PathBuf> {
    let mut entries = serde_json::Map::new();
    entries.insert(
        APP_SERVER.to_string(),
        json!({
            "type": "http",
            "url": access.url,
            "headers": {"Authorization": format!("Bearer ${{{GATEWAY_TOKEN_VARIABLE}}}")},
            "timeout": TOOL_TIMEOUT_SECONDS * 1000,
        }),
    );
    for (index, server) in mcp_servers.iter().enumerate() {
        let env = mcp::env_for(index, server);
        let mut headers = serde_json::Map::new();
        if let Some(var) = env.bearer_var {
            headers.insert(
                "Authorization".to_string(),
                json!(format!("Bearer ${{{var}}}")),
            );
        }
        for (name, var) in env.header_vars {
            headers.insert(name, json!(format!("${{{var}}}")));
        }
        let mut config = json!({
            "type": "http",
            "url": server.url,
            "timeout": TOOL_TIMEOUT_SECONDS * 1000,
        });
        if !headers.is_empty() {
            config["headers"] = Value::Object(headers);
        }
        entries.insert(server.id.clone(), config);
    }
    let path = chat_dir.servers_file();
    let servers = json!({"mcpServers": Value::Object(entries)});
    files::write_private(&path, servers.to_string().as_bytes())?;
    Ok(path)
}
