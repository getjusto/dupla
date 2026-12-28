//! What the interface sees. TypeScript gets these types from `cargo run --bin export-types`.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::error::AppError;
use crate::project_file::{McpAuthKind, Starter};
use crate::store::ProjectRecord;

/// A folder with its chats, optional platform project, and remote MCP servers.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub folder: String,
    /// As a `data:` address.
    pub logo: Option<String>,
    /// Where people manage it (panel / admin), opened in the browser beside the chat.
    pub admin_url: Option<String>,
    /// Public site, opened in the browser beside the chat.
    pub site_url: Option<String>,
    /// `None` for local (offline) projects that aren't linked to a remote platform.
    pub project: Option<Project>,
    /// Remote HTTP MCP servers available in this workspace (from the platform or added by hand).
    pub mcp_servers: Vec<McpServer>,
}

/// A brand, a store or a client of a platform.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    /// The platform that has it.
    pub provider: String,
    pub provider_url: Option<String>,
    /// The address of its file.
    pub url: String,
    /// Its program, and the package that has it. `None` when the platform has no CLI.
    pub command: Option<String>,
    pub package: Option<String>,
    pub is_connected: bool,
    /// Who signed in, when the program says it.
    pub account: Option<String>,
    /// Its program can sign out, to sign in with another one.
    pub can_change_account: bool,
    pub starters: Vec<Starter>,
    /// What the app is doing to connect it.
    pub setup: Option<ProjectSetup>,
}

impl From<ProjectRecord> for Project {
    fn from(project: ProjectRecord) -> Self {
        let file = project.file;
        let (command, package, can_change_account) = match file.cli {
            Some(cli) => (Some(cli.command), Some(cli.package), cli.logout.is_some()),
            None => (None, None, false),
        };
        Self {
            provider: file.provider.name,
            provider_url: file.provider.url.map(String::from),
            url: project.url,
            command,
            package,
            is_connected: project.is_connected,
            account: project.account,
            can_change_account,
            starters: file.starters,
            setup: None,
        }
    }
}

/// A remote HTTP MCP server attached to a workspace.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct McpServer {
    pub id: String,
    pub name: String,
    pub url: String,
    pub auth: McpAuthKind,
    /// Came from the platform's project file rather than being added by hand.
    pub is_from_project: bool,
    /// Ready for the assistant (open server, credentials saved, or OAuth token present).
    pub is_connected: bool,
    /// Names of configured custom HTTP headers (never their values).
    pub header_names: Vec<String>,
    /// Optional static OAuth client ID.
    pub client_id: Option<String>,
    /// What the app is doing to authorize it.
    pub setup: Option<McpSetup>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum McpSetup {
    Connecting,
    /// The person has to finish in this page.
    Authorizing {
        page: String,
    },
    Failed {
        error: AppError,
    },
}

/// What the person fills in to create or update a local (offline) project.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LocalProjectInput {
    pub name: String,
    pub admin_url: Option<String>,
    pub site_url: Option<String>,
}

/// What the person fills in to add or update a remote HTTP MCP server.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct McpServerInput {
    /// Existing server id when updating credentials or settings; omitted when adding a new one.
    pub id: Option<String>,
    pub name: String,
    pub url: String,
    pub auth: McpAuthKind,
    pub client_id: Option<String>,
    pub bearer_token: Option<String>,
    pub headers: Option<HashMap<String, String>>,
}

/// Summary of an MCP server shown before accepting a platform project.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct McpServerPreview {
    pub id: String,
    pub name: String,
    pub host: String,
    pub auth: McpAuthKind,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ProjectSetup {
    /// Looking for what is missing, or downloading what the app needs to run programs.
    Preparing,
    /// The project's program.
    Installing,
    Connecting,
    /// The person has to finish in this page.
    Authorizing {
        page: String,
    },
    Failed {
        error: AppError,
    },
}

/// What the person sees before adding a project.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectPreview {
    /// The project is already here.
    pub workspace_id: Option<String>,
    pub name: String,
    pub logo: Option<String>,
    pub provider: String,
    /// Where the file comes from: the only thing a platform can't make up.
    pub host: String,
    pub command: Option<String>,
    pub package: Option<String>,
    pub mcp_servers: Vec<McpServerPreview>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum AgentKind {
    /// Codex in Dupla's own chat.
    Codex,
    /// Claude Code in Dupla's own chat.
    Claude,
    /// The original Claude Code interface in a terminal.
    ClaudeTerminal,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Chat {
    pub id: String,
    pub workspace_id: String,
    #[serde(flatten)]
    pub choice: ModelChoice,
    pub title: String,
    #[ts(type = "number")]
    pub updated_at: i64,
    pub running: bool,
    /// When the person deleted it. It can still come back.
    #[ts(type = "number | null")]
    pub deleted_at: Option<i64>,
    /// What the assistant is waiting for the person to answer.
    pub waiting_for: Option<WaitingFor>,
}

/// Who answers in a chat. It can change between messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ModelChoice {
    pub agent: AgentKind,
    /// `None` uses the assistant's default.
    pub model: Option<String>,
    /// How much it reasons, by the assistant's own name. `None` uses the model's default.
    pub effort: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum WaitingFor {
    Approval,
    Question,
}

/// A chat where something was said.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ChatMatch {
    pub chat_id: String,
    /// The last message that has it.
    pub item_id: String,
    /// The part of the message that has it.
    pub excerpt: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ChatItem {
    pub id: String,
    pub chat_id: String,
    #[ts(type = "number")]
    pub created_at: i64,
    pub content: ItemContent,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ItemContent {
    /// Its files are Markdown links in the text, relative to the workspace folder.
    User {
        text: String,
    },
    Assistant {
        text: String,
    },
    /// What the assistant thinks before acting, when its maker shows it.
    Reasoning {
        text: String,
    },
    /// Work on the computer: a command, a file or the browser beside the chat.
    Activity {
        activity: Activity,
        status: ActivityStatus,
        /// The end of what a command printed, or why it failed.
        #[serde(default)]
        output: Option<String>,
    },
    View {
        view: View,
    },
    Approval(Approval),
    Question(Question),
    Feedback(Feedback),
    /// The assistant finished with a message.
    TurnDone {
        #[ts(type = "number")]
        milliseconds: i64,
        was_stopped: bool,
        /// The app closed in the middle.
        #[serde(default)]
        was_interrupted: bool,
        /// The results that the assistant deleted. The app has how they were.
        #[serde(default)]
        removed: Vec<String>,
        /// The results that appeared or changed meanwhile, relative to the workspace folder.
        #[serde(default)]
        files: Vec<String>,
    },
    /// The assistant goes on with the last message, whose answer was cut.
    TurnResumed,
    Error {
        error: StoredError,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Activity {
    Command {
        command: String,
    },
    /// The program of the project.
    Program {
        provider: String,
        command: String,
        /// It is one of the commands that run without a review.
        only_reads: bool,
    },
    ReadFile {
        path: String,
    },
    WriteFile {
        path: String,
    },
    SearchFiles {
        query: String,
    },
    SearchWeb {
        query: String,
    },
    /// A page read by its address, not in the browser beside the chat.
    ReadPage {
        url: String,
    },
    /// A tool of the browser beside the chat, and what it acts on.
    Browser {
        tool: String,
        detail: Option<String>,
    },
    /// A tool of a remote MCP server configured for the workspace.
    Mcp {
        server: String,
        tool: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ActivityStatus {
    Running,
    Completed,
    Failed,
    /// The assistant's automatic review didn't allow it.
    Denied,
}

/// Something the assistant's automatic review left to the person.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Approval {
    pub kind: ApprovalKind,
    /// What would run, as it would run.
    pub detail: String,
    /// The arguments of a tool.
    #[ts(type = "unknown")]
    pub arguments: Option<Value>,
    /// Why the assistant asks.
    pub reason: Option<String>,
    /// The assistant can remember the answer for the rest of its session.
    pub can_allow_in_session: bool,
    pub status: ApprovalStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ApprovalKind {
    Command,
    FileChange,
    FileRead,
    Permission,
    Tool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ApprovalStatus {
    Waiting,
    Approved,
    Declined,
    /// The assistant stopped waiting.
    Expired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ApprovalDecision {
    Approve,
    ApproveInSession,
    Decline,
}

/// What the assistant proposes to tell the makers of the app. It has everything that is sent.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Feedback {
    pub category: FeedbackCategory,
    pub text: String,
    /// What the person was trying to do.
    pub task: Option<String>,
    pub files: Vec<FeedbackFile>,
    /// The size of its files together. `None` without files.
    #[ts(type = "number | null")]
    pub zip_bytes: Option<u64>,
    pub app_version: String,
    pub system: String,
    pub assistant: AgentKind,
    pub model: Option<String>,
    /// The address of the project's file. A local project has none.
    pub project: Option<String>,
    pub status: FeedbackStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackFile {
    /// Relative to the workspace folder.
    pub path: String,
    #[ts(type = "number")]
    pub size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackCategory {
    MissingCapability,
    Bug,
    Confusing,
    Performance,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum FeedbackStatus {
    /// Nobody waits for the person: the assistant goes on.
    Offered,
    Sent,
    Declined,
}

/// Questions of the assistant, answered together.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub questions: Vec<AskedQuestion>,
    /// By the id of each question. An answer is the labels chosen, or what the person wrote.
    pub answers: HashMap<String, Vec<String>>,
    pub status: QuestionStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AskedQuestion {
    pub id: String,
    /// A few words that name the question.
    pub header: String,
    pub question: String,
    pub multi_select: bool,
    pub options: Vec<QuestionOption>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(optional_fields)]
pub struct QuestionOption {
    pub label: String,
    pub description: Option<String>,
    /// Markdown shown under the option.
    pub preview: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum QuestionStatus {
    Waiting,
    Answered,
    /// The person closed it without answering.
    Dismissed,
    /// The assistant stopped waiting.
    Expired,
}

/// An error kept in the history of a chat.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StoredError {
    /// An `ErrorCode`, kept as text so an old history never fails to load.
    pub code: String,
    pub detail: String,
    /// When the limit of the account renews, if it is about one and its maker said it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub renews_at: Option<i64>,
}

impl From<AppError> for StoredError {
    fn from(error: AppError) -> Self {
        let code = serde_json::to_value(error.code)
            .ok()
            .and_then(|code| code.as_str().map(String::from))
            .unwrap_or_default();
        Self {
            code,
            detail: error.detail,
            renews_at: None,
        }
    }
}

/// What the panel beside the chat can show.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum View {
    Website {
        title: String,
        url: String,
    },
    Table {
        title: String,
        #[serde(flatten)]
        table: Table,
    },
    Comparison {
        title: String,
        rows: Vec<ComparisonRow>,
    },
    Report {
        title: String,
        metrics: Vec<Metric>,
        chart: Option<Chart>,
        table: Option<Table>,
    },
    File {
        title: String,
        /// Relative to the workspace folder.
        path: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ComparisonRow {
    pub name: String,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct Metric {
    pub label: String,
    pub value: String,
    /// How it moved against the previous period, already written («+12%»).
    pub change: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Chart {
    pub title: String,
    pub kind: ChartKind,
    pub points: Vec<ChartPoint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ChartKind {
    Bar,
    Line,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(optional_fields)]
pub struct ChartPoint {
    pub label: String,
    pub value: f64,
    /// The value as people read it («$1.250.000»).
    pub text: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceFile {
    /// Relative to the workspace folder. A folder without files is here too, and ends in `/`.
    pub path: String,
    #[ts(type = "number")]
    pub size: u64,
    #[ts(type = "number")]
    pub modified_at: i64,
}

/// A sheet of a workbook, as texts.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<String>>,
    /// All it has: `rows` are only the first ones of a long one.
    #[ts(type = "number")]
    pub row_count: usize,
}

/// A sheet of a workbook that the app writes.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NewSheet {
    pub name: String,
    /// The first row names the columns.
    pub has_head: bool,
    pub rows: Vec<Vec<Cell>>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Cell {
    Text {
        text: String,
    },
    Number {
        value: f64,
        /// How Excel shows it, by its own rules: `"$"#,##0`.
        format: String,
    },
}

/// How a file was before.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FileVersion {
    pub id: String,
    #[ts(type = "number")]
    pub saved_at: i64,
    #[ts(type = "number")]
    pub size: u64,
}

/// Whether an assistant can answer, and what is missing.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentStatus {
    /// `None` when it isn't installed.
    pub version: Option<String>,
    /// Too old to run with the app's protections.
    pub is_outdated: bool,
    /// The version that is out, when the program is behind it.
    pub update: Option<AgentUpdate>,
    /// Where it keeps its settings and its session, by [`AgentFolder::path`].
    pub folder: String,
    pub account: AgentAccount,
    /// What the app is doing to get it ready.
    pub setup: Option<AgentSetup>,
}

/// A folder where the program of an assistant can keep its settings and its session.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentFolder {
    /// With `~` for the person's home.
    pub path: String,
    /// The one the program uses by itself.
    pub is_default: bool,
    /// The service its settings choose instead of the maker's.
    pub provider: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentUpdate {
    pub version: String,
    /// The app installs it without asking.
    pub is_automatic: bool,
}

/// The version of the app, and what it knows of the next one.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AppVersion {
    pub version: String,
    /// `None` in a copy that doesn't update itself, as the ones built from the code.
    pub update: Option<AppUpdate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AppUpdate {
    /// There is no newer one.
    Current,
    Checking,
    Downloading {
        version: String,
    },
    /// It takes the place of this one when the person leaves the app.
    Ready {
        version: String,
    },
    Failed,
    /// The Mac doesn't let the app change where it is, as in its installer.
    Misplaced,
}

/// The session the assistant's own program has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AgentAccount {
    None,
    /// There is a session, but its maker doesn't accept it anymore.
    Expired,
    SignedIn {
        /// `None` when the program couldn't tell it.
        email: Option<String>,
    },
    /// The program itself is configured with an API key.
    ApiKey,
    /// Another provider, chosen in the program's configuration.
    Provider {
        name: String,
    },
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AgentSetup {
    /// Looking for what is missing, or waiting for the program to give the page.
    Activating,
    Installing,
    Updating,
    /// The person has to finish in this page.
    Authorizing {
        page: String,
    },
    Failed {
        error: AppError,
    },
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentModel {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    /// How much it can reason, from less to more, by the assistant's own names.
    pub efforts: Vec<String>,
    pub default_effort: Option<String>,
    pub is_default: bool,
}

/// A page open beside a chat.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BrowserTab {
    pub id: String,
    pub chat_id: String,
    pub url: Option<String>,
    pub title: Option<String>,
    pub is_loading: bool,
    /// Why the last page couldn't load.
    pub load_error: Option<String>,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub viewport: Viewport,
    /// How much bigger the person sees it. 1 is its own size.
    pub zoom: f64,
    /// A page is waiting for an answer to its dialog.
    pub dialog: Option<PageDialog>,
    pub is_recording: bool,
}

/// What is under the pointer when the person uses the right button in a page.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PagePlace {
    /// Where it is in the interface. The page doesn't know it.
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    /// Where the link goes, if it is one.
    pub link: Option<String>,
    pub image: Option<String>,
    /// Text of the page that is selected.
    pub selected: String,
    /// What is written there, to name the place in a message.
    pub words: String,
    /// The person can write there.
    pub is_field: bool,
}

/// The size a page sees.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(
    tag = "mode",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Viewport {
    /// The space it has.
    #[default]
    Fill,
    Fixed {
        width: u32,
        height: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PageDialog {
    pub kind: PageDialogKind,
    pub message: String,
    pub default_text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum PageDialogKind {
    Alert,
    Confirm,
    Prompt,
}

/// An access that this computer forgot but whose end the provider didn't confirm.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(optional_fields)]
pub struct OpenAccess {
    /// Who gave the access.
    pub name: String,
    /// Its site, to end it by hand.
    pub url: Option<String>,
}

/// A piece of what a terminal wrote.
#[derive(Debug, Clone, Default, Serialize, TS)]
pub struct TerminalOutput {
    /// Bytes the terminal had written before this piece.
    #[ts(type = "number")]
    pub offset: usize,
    /// Base64: terminal output isn't always valid text.
    pub data: String,
}

/// A link that opened the app to add a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InstallLink {
    /// The address of the project's file.
    pub project: String,
    /// Signs in once, without the browser.
    pub code: Option<String>,
    /// Signs the person in once to the platform's admin, in the browser beside the chat.
    pub admin_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AppEvent {
    /// A new item, or a new version of an existing one.
    Item {
        item: ChatItem,
    },
    /// More text of an assistant item.
    Delta {
        chat_id: String,
        item_id: String,
        text: String,
    },
    /// The assistant ended without reading a message: it leaves the chat, and goes back to where
    /// the person writes.
    MessageReturned {
        chat_id: String,
        item_id: String,
        text: String,
    },
    /// The assistant of a chat can't reach its maker and tries again, or could at last.
    Retrying {
        chat_id: String,
        is_retrying: bool,
    },
    ChatChanged {
        chat: Chat,
    },
    WorkspaceChanged {
        workspace: Workspace,
    },
    TerminalOutput {
        chat_id: String,
        output: TerminalOutput,
    },
    TerminalExited {
        chat_id: String,
    },
    InstallLink {
        link: InstallLink,
    },
    /// The person chose a notice of a chat: they want to see it.
    OpenChat {
        workspace_id: String,
        chat_id: String,
    },
    /// What the app is doing to get an assistant ready changed.
    AgentSetup {
        agent: AgentKind,
        setup: Option<AgentSetup>,
    },
    /// It finished, and this is how the assistant ended.
    AgentChanged {
        agent: AgentKind,
        status: AgentStatus,
    },
    /// The pages open beside a chat, in order, after one of them changed.
    BrowserTabs {
        chat_id: String,
        tabs: Vec<BrowserTab>,
    },
    /// The assistant opened a page and wants the person to see it.
    BrowserShown {
        chat_id: String,
        tab_id: String,
    },
    /// Something that a page downloaded is in the files. Without `path`, it couldn't be.
    Downloaded {
        chat_id: String,
        name: String,
        path: Option<String>,
    },
    /// The person used the right button in a page.
    PageMenu {
        tab_id: String,
        place: PagePlace,
    },
    /// The same in a frame of the interface, which doesn't hear what happens inside.
    FrameMenu {
        x: f64,
        y: f64,
    },
    /// What the app knows of its own next version changed.
    AppUpdate {
        update: AppUpdate,
    },
}
