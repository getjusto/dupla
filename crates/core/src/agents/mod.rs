//! The assistants. Each one runs the program its maker publishes, unmodified, once per
//! message: a fresh process always has a current token and the project as it is today.

pub mod claude;
pub mod codex;
pub mod codex_account;
pub mod folder;
pub mod install;
pub mod process;
pub mod setup;

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

use serde_json::Value;
use tokio::sync::mpsc;

use crate::files::ChatDir;
use crate::gateway::{APP_SERVER, Access};
use crate::instructions::Instructions;
use crate::mcp::ReadyMcpServer;
use crate::model::{Activity, ActivityStatus, Approval, ApprovalDecision, AskedQuestion};
use crate::programs::ProjectProgram;

/// Environment variable with the gateway's token. The configuration files only name it.
pub const GATEWAY_TOKEN_VARIABLE: &str = "DUPLA_GATEWAY_TOKEN";
/// A tool can take as long as a page or a provider needs.
const TOOL_TIMEOUT_SECONDS: u64 = 60 * 60;
/// Of what a command prints, the end is what tells how it went.
const MAX_OUTPUT_CHARS: usize = 8_000;

/// What an assistant needs to answer.
#[derive(Debug)]
pub struct Turn {
    pub message: Message,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// The conversation to continue, by the assistant's own id.
    pub native_id: Option<String>,
    pub instructions: Instructions,
    pub folder: PathBuf,
    /// Outside the workspace folder.
    pub chat_dir: ChatDir,
    /// The app's own folder, with the sessions of the projects.
    pub data: PathBuf,
    pub access: Access,
    /// The program of the project, for its terminal.
    pub program: Option<ProjectProgram>,
    /// Connected remote HTTP MCP servers for this workspace.
    pub mcp_servers: Vec<ReadyMcpServer>,
}

/// A message of the person, as the assistant reads it.
#[derive(Debug, Clone)]
pub struct Message {
    pub text: String,
    /// Files in the workspace folder.
    pub attachments: Vec<PathBuf>,
    /// The items that show it in the chat.
    pub items: Vec<String>,
}

impl Message {
    /// Several messages as one. `None` without any.
    pub fn join(messages: Vec<Self>) -> Option<Self> {
        messages.into_iter().reduce(|mut all, next| {
            all.text = format!("{}\n\n{}", all.text, next.text);
            all.attachments.extend(next.attachments);
            all.items.extend(next.items);
            all
        })
    }
}

/// What the person does while the assistant works.
#[derive(Debug)]
pub enum Input {
    Stop,
    /// Another message, without waiting for the answer to the last one.
    Message(Message),
    /// The answer to an [`AgentEvent::Asked`], by its key.
    Answer {
        key: String,
        answer: Answer,
    },
}

#[derive(Debug)]
pub enum Answer {
    Approval(ApprovalDecision),
    /// By the id of each question. `None` when the person closed it.
    Question(Option<HashMap<String, Vec<String>>>),
}

/// What the person sends to a turn. Messages the assistant couldn't take while working wait
/// here for the next one.
#[derive(Debug)]
pub struct Inbox {
    receiver: mpsc::UnboundedReceiver<Input>,
    later: VecDeque<Message>,
}

impl Inbox {
    pub fn new(receiver: mpsc::UnboundedReceiver<Input>) -> Self {
        Self {
            receiver,
            later: VecDeque::new(),
        }
    }

    pub async fn next(&mut self) -> Input {
        match self.receiver.recv().await {
            Some(input) => input,
            // Nobody can send anything anymore: the turn goes on by itself.
            None => std::future::pending().await,
        }
    }

    pub fn keep(&mut self, message: Message) {
        self.later.push_back(message);
    }

    /// The messages nobody read. What was meant for the turn that ended is dropped.
    pub fn unread(&mut self) -> Vec<Message> {
        while let Ok(input) = self.receiver.try_recv() {
            if let Input::Message(message) = input {
                self.later.push_back(message);
            }
        }
        self.later.drain(..).collect()
    }
}

/// How a turn ended, when it didn't fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Finished,
    Stopped,
}

/// What an assistant reports while it works. `key` identifies a text, an activity or a request
/// within the turn. Calls to the app's own tools aren't here: the gateway sees them.
#[derive(Debug)]
pub enum AgentEvent {
    /// The conversation the assistant started.
    Started {
        id: String,
    },
    TextDelta {
        key: String,
        text: String,
    },
    TextDone {
        key: String,
        text: String,
    },
    ReasoningDelta {
        key: String,
        text: String,
    },
    ReasoningDone {
        key: String,
        text: String,
    },
    ActivityStarted {
        key: String,
        activity: Activity,
    },
    ActivityDone {
        key: String,
        end: ActivityStatus,
        output: Option<String>,
    },
    /// The assistant's own review blocked a tool: the gateway or server never saw the call.
    ToolDenied {
        server: String,
        tool: String,
        arguments: Value,
        reason: Option<String>,
    },
    /// The assistant asks the person.
    Asked {
        key: String,
        request: Request,
        /// The assistant goes on without the answer, and can get it after the turn.
        outlives_turn: bool,
    },
    /// The assistant stopped waiting.
    Withdrawn {
        key: String,
    },
    /// It couldn't reach its maker, and is trying again.
    Retrying,
    /// When the limit of the account that is nearest to its end renews, in milliseconds.
    LimitRenews {
        at: i64,
    },
}

#[derive(Debug)]
pub enum Request {
    /// A command or a file.
    Approval(Approval),
    /// A tool of the app or of a project MCP server.
    Tool {
        server: String,
        tool: String,
        arguments: Value,
        reason: Option<String>,
    },
    Question(Vec<AskedQuestion>),
}

/// The end of what a command printed. `None` when it printed nothing.
fn output(text: &str) -> Option<String> {
    let text = text.trim_end();
    if text.trim().is_empty() {
        return None;
    }
    let start = text
        .char_indices()
        .rev()
        .nth(MAX_OUTPUT_CHARS)
        .map_or(0, |(start, _)| start);
    Some(if start == 0 {
        text.to_string()
    } else {
        format!("…{}", &text[start..])
    })
}

/// A tool of the app: `mcp__dupla__show_table` → `show_table`.
fn app_tool(name: &str) -> Option<&str> {
    let (server, tool) = name.strip_prefix("mcp__")?.split_once("__")?;
    (server == APP_SERVER).then_some(tool)
}

/// What the shell runs, without the shell: `/bin/zsh -c 'ls -la'` → `ls -la`. On Windows,
/// `'C:\…\powershell.exe' -NoProfile -Command 'ls'` → `ls`.
fn script(command: &str) -> String {
    match shlex::split(command).as_deref() {
        Some([shell, flag, script])
            if shell.ends_with("sh") && matches!(flag.as_str(), "-c" | "-lc") =>
        {
            script.clone()
        }
        Some([shell, .., flag, script])
            if ["powershell.exe", "pwsh.exe"]
                .iter()
                .any(|name| shell.ends_with(name))
                && flag.eq_ignore_ascii_case("-command") =>
        {
            script.clone()
        }
        _ => command.to_string(),
    }
}

/// Answers to questions that weren't waited for, as a message.
pub fn answers_text(answers: &HashMap<String, Vec<String>>) -> String {
    let mut lines: Vec<String> = answers
        .iter()
        .map(|(question, answers)| format!("{question}\n{}", answers.join(", ")))
        .collect();
    lines.sort();
    lines.join("\n\n")
}
