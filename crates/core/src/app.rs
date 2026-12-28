//! The operations of the app, one method per action of the interface.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use url::Url;

use crate::agents::setup::Setups;
use crate::agents::{claude, codex, codex_account, folder, install};
use crate::browser::AdminSignIn;
use crate::core::{Core, Host};
use crate::error::{AppError, ErrorCode, Result};
use crate::files::{self, Paths};
use crate::gateway::Gateway;
use crate::instructions::Runtime;
use crate::mcp::{self, McpServers};
use crate::model::{
    AgentFolder, AgentKind, AgentModel, AgentStatus, AppEvent, ApprovalDecision, Chat, ChatItem,
    ChatMatch, FileVersion, InstallLink, LocalProjectInput, McpServer, McpServerInput, ModelChoice,
    NewSheet, OpenAccess, ProjectPreview, Sheet, TerminalOutput, Workspace, WorkspaceFile,
};
use crate::project_file::{MAX_NAME_CHARS, one_line};
use crate::projects::{self, Projects, SignIn};
use crate::results::{self, Deletions};
use crate::store::{ChatRecord, Store, new_id, now_ms};
use crate::terminal::Terminals;
use crate::turns::{self, Start, Turns};
use crate::{
    attachments, backups, browser_tools, documents, feedback, http, instructions, links, text,
};

/// How long a deleted chat can come back.
const DELETED_CHAT_MS: i64 = 30 * 24 * 60 * 60 * 1000;
/// Tells the interface that the data is a copy of before, and of when.
const RECOVERED_PREFERENCE: &str = "recoveredCopy";

#[derive(Debug)]
pub struct Dupla {
    core: Arc<Core>,
    gateway: Arc<Gateway>,
    turns: Arc<Turns>,
    terminals: Arc<Terminals>,
    setups: Arc<Setups>,
    deletions: Deletions,
}

impl Dupla {
    /// `data` is the app's data folder and `home` the person's.
    pub async fn start(data: &Path, home: &Path, host: Arc<dyn Host>) -> Result<Arc<Self>> {
        let paths = Paths::new(data, home)?;
        let opened = if backups::is_lost(&paths)? {
            // An empty one in its place would look as if everything was lost.
            Err(AppError::new(ErrorCode::DatabaseDamaged, "it isn't there"))
        } else {
            Store::open(&paths.database())
        };
        let (store, copy_of) = match opened {
            Err(error) if error.code == ErrorCode::DatabaseDamaged => {
                tracing::error!(%error, "The database can't be read: back to its last copy");
                let (store, copy_of) = backups::recover(&paths)?;
                (store, Some(copy_of))
            }
            store => (store?, None),
        };
        if let Some(moment) = copy_of {
            store.set_setting(&format!("ui.{RECOVERED_PREFERENCE}"), &moment.to_string())?;
        }
        let core = Arc::new(Core {
            store,
            running: Mutex::default(),
            projects: Projects::default(),
            mcp: McpServers::default(),
            http: http::client()?,
            paths,
            host,
            own_removals: Mutex::default(),
        });
        let app = Arc::new(Self {
            gateway: Gateway::start(Arc::clone(&core)).await?,
            turns: Arc::default(),
            terminals: Arc::default(),
            setups: Arc::default(),
            deletions: Deletions::default(),
            core,
        });
        // One of before doesn't know the last messages, which can name the same files.
        if copy_of.is_none()
            && let Err(error) = app.erase_old_chats().await
        {
            tracing::warn!(%error, "Could not erase the chats deleted long ago");
        }
        for workspace in app.core.store.workspaces()? {
            if let Err(error) = app.tidy_workspace(&workspace, copy_of.is_some()) {
                tracing::warn!(%error, "Could not tidy the folder of a workspace");
            }
        }
        if let Err(error) = turns::close_interrupted(&app.core) {
            tracing::error!(%error, "Could not end the answers that were cut");
        }
        app.forget_conversations();
        tokio::spawn(Arc::clone(&app.setups).keep_updated(Arc::clone(&app.core)));
        tokio::spawn(projects::keep_fresh(Arc::clone(&app.core)));
        tokio::spawn(backups::keep_daily(Arc::clone(&app.core)));
        Ok(app)
    }

    // Workspaces.

    pub fn workspaces(&self) -> Result<Vec<Workspace>> {
        let workspaces = self.core.store.workspaces()?;
        let ids = workspaces.iter().map(|workspace| &workspace.id);
        ids.map(|id| self.core.workspace(id)).collect()
    }

    /// Marks the workspace as the current one.
    pub fn open_workspace(&self, id: &str) -> Result<Workspace> {
        self.core.store.touch_workspace(id)?;
        self.core.workspace(id)
    }

    /// Creates a local (offline) project with no remote platform required.
    pub fn create_local_project(&self, input: &LocalProjectInput) -> Result<Workspace> {
        let (name, admin_url, site_url) = validate_local_input(input)?;
        let id = new_id();
        let folder = self.core.paths.workspace_folder(&id);
        files::prepare_workspace(&folder)?;
        self.core
            .store
            .create_workspace(&id, &name, &folder.to_string_lossy())?;
        if admin_url.is_some() || site_url.is_some() {
            self.core.store.update_workspace_details(
                &id,
                &name,
                admin_url.as_deref(),
                site_url.as_deref(),
            )?;
        }
        self.core.announce_workspace(&id);
        self.core.workspace(&id)
    }

    /// Updates a local (offline) project's name and optional browser URLs.
    pub fn update_local_project(&self, id: &str, input: &LocalProjectInput) -> Result<Workspace> {
        if self.core.store.find_project(id)?.is_some() {
            return Err(AppError::new(
                ErrorCode::ProjectInvalid,
                "platform projects are managed by their project file",
            ));
        }
        let (name, admin_url, site_url) = validate_local_input(input)?;
        self.core.store.update_workspace_details(
            id,
            &name,
            admin_url.as_deref(),
            site_url.as_deref(),
        )?;
        self.core.announce_workspace(id);
        self.core.workspace(id)
    }

    /// Ends the access of the workspace's project and removes both from the app. What the
    /// assistant made goes to the Trash. Answers the access that may still be open.
    pub async fn remove_workspace(&self, id: &str) -> Result<Option<OpenAccess>> {
        let store = &self.core.store;
        for chat in [store.chats(id)?, store.deleted_chats(id)?].concat() {
            self.erase(&chat.id).await?;
        }
        self.trash_results(&self.core.store.workspace(id)?)?;
        self.core.mcp.cancel_workspace(id);
        let open = projects::remove(&self.core, id).await?;
        self.core.store.delete_workspace(id)?;
        // Codex could be deleting the conversations in the folder: it would write it again.
        if let Err(error) = turns::forget_conversations(&self.core).await {
            tracing::warn!(%error, "Could not delete what an assistant kept of a project");
        }
        self.core.paths.remove_project_dir(id);
        self.renew_copies();
        Ok(open)
    }

    fn trash_results(&self, workspace: &Workspace) -> Result<()> {
        let folder = Path::new(&workspace.folder);
        let listed = files::results(folder)?;
        if listed.iter().all(|file| file.path.ends_with('/')) {
            return Ok(());
        }
        // By the name the person knows, and where the assistant can't have put another one.
        let private = self.core.paths.project_dir(&workspace.id)?.removed()?;
        let named = private.join(files::folder_name(&workspace.name));
        let results = folder.join(files::RESULTS_FOLDER);
        std::fs::rename(&results, &named)?;
        self.core.host.trash(&named).inspect_err(|_| {
            // Nothing is deleted if the person can't get it back.
            let _ = std::fs::rename(&named, &results);
        })?;
        Ok(())
    }

    /// Leaves the folder of a workspace where it goes, without attachments nobody uses.
    /// A database of before (`is_of_before`) doesn't know the last ones that were sent.
    fn tidy_workspace(&self, workspace: &Workspace, is_of_before: bool) -> Result<()> {
        let folder = self.core.paths.workspace_folder(&workspace.id);
        let old = Path::new(&workspace.folder);
        if old != folder {
            files::bring_workspace(old, &folder)?;
            let id = &workspace.id;
            let store = &self.core.store;
            store.move_workspace(id, &folder.to_string_lossy())?;
        }
        self.core.versions(&workspace.id)?.tidy();
        // The ones the end of the app cut.
        let _ = std::fs::remove_dir_all(self.downloads(&workspace.id)?);
        if is_of_before {
            return Ok(());
        }
        self.forget_attachments(&workspace.id)
    }

    fn forget_attachments(&self, workspace_id: &str) -> Result<()> {
        let store = &self.core.store;
        let folder = store.workspace(workspace_id)?.folder;
        // What isn't sent yet. The interface keeps it as JSON too.
        let drafts = self.preference("drafts")?.unwrap_or_default();
        // What the person asks often, as `src/lib/requests.ts` keeps it.
        let requests = self.preference(&format!("requests.{workspace_id}"))?;
        let requests = requests.unwrap_or_default();
        attachments::forget(Path::new(&folder), |path| {
            Ok(drafts.contains(path)
                || requests.contains(path)
                || store.is_said(workspace_id, path)?)
        })
    }

    // Projects.

    /// What a link proposes. Nothing of it runs until [`Self::install_project`].
    pub async fn preview_project(&self, link: &InstallLink) -> Result<ProjectPreview> {
        projects::preview(&self.core, link).await
    }

    /// Adds the project of a link the person accepted, or returns to it, and connects it.
    pub async fn install_project(&self, link: &InstallLink) -> Result<Workspace> {
        projects::install(&self.core, link).await
    }

    /// What the browser opens instead of the admin of a project, to sign the person in.
    pub fn admin_sign_in(&self, id: &str, url: &Url) -> Option<AdminSignIn> {
        projects::admin_sign_in(&self.core, id, url)
    }

    /// Does what is missing for a project to work, or signs in again.
    pub fn connect_project(&self, id: &str) {
        projects::connect(&self.core, id, SignIn::Usual { code: None });
    }

    /// Signs in a project again, with the account the person chooses in their browser.
    pub fn change_project_account(&self, id: &str) {
        projects::connect(&self.core, id, SignIn::Another);
    }

    /// Stops connecting a project, or forgets that it failed.
    pub fn cancel_project_setup(&self, id: &str) {
        self.core.projects.cancel(&self.core, id);
    }

    // Remote HTTP MCP servers.

    pub fn save_mcp_server(&self, workspace_id: &str, input: &McpServerInput) -> Result<McpServer> {
        mcp::save(&self.core, workspace_id, input)
    }

    pub fn remove_mcp_server(&self, workspace_id: &str, server_id: &str) -> Result<()> {
        mcp::remove(&self.core, workspace_id, server_id)
    }

    pub fn connect_mcp_server(&self, workspace_id: &str, server_id: &str) -> Result<()> {
        mcp::connect_oauth(&self.core, workspace_id, server_id)
    }

    pub fn disconnect_mcp_server(&self, workspace_id: &str, server_id: &str) -> Result<()> {
        mcp::disconnect(&self.core, workspace_id, server_id)
    }

    pub fn cancel_mcp_setup(&self, workspace_id: &str, server_id: &str) {
        self.core.mcp.cancel(&self.core, workspace_id, server_id);
    }

    /// A link that opened the app. Anything else is ignored.
    pub fn open_link(&self, link: &str) {
        if let Some(link) = links::parse_deep_link(link) {
            self.core.host.emit(AppEvent::InstallLink { link });
        }
    }

    /// A notice of a chat that the person chose. It may have been deleted since then.
    pub fn open_chat(&self, chat_id: &str) {
        if let Ok(chat) = self.core.store.chat(chat_id)
            && chat.deleted_at.is_none()
        {
            self.core.host.emit(AppEvent::OpenChat {
                workspace_id: chat.workspace_id,
                chat_id: chat.id,
            });
        }
    }

    /// The link someone pasted.
    pub fn read_link(link: &str) -> Result<InstallLink> {
        links::parse(link).ok_or_else(|| AppError::new(ErrorCode::InvalidUrl, "not a link"))
    }

    // Assistants.

    pub async fn agent_status(&self, agent: AgentKind) -> Result<AgentStatus> {
        self.setups.status(&self.core, agent).await
    }

    /// The folders of this computer where the assistant's program can have a session.
    pub fn agent_folders(&self, agent: AgentKind) -> Result<Vec<AgentFolder>> {
        folder::list(&self.core, agent)
    }

    /// Connects the assistant as its program does with another folder. Answers when it is known
    /// whether it can answer.
    pub async fn choose_agent_folder(&self, agent: AgentKind, path: &str) -> Result<()> {
        self.setups.choose_folder(&self.core, agent, path).await
    }

    /// Does what is missing for the assistant to answer. Without a session that works, it
    /// continues in the person's browser.
    pub fn activate_agent(&self, agent: AgentKind) {
        self.setups.activate(&self.core, agent);
    }

    /// Activates the assistant again, with the account the person chooses in their browser.
    pub fn change_agent_account(&self, agent: AgentKind) {
        self.setups.change_account(&self.core, agent);
    }

    /// Installs the last version of the assistant's program now.
    pub fn update_agent(&self, agent: AgentKind) {
        self.setups.update(&self.core, agent);
    }

    pub fn cancel_agent_setup(&self, agent: AgentKind) {
        self.setups.cancel(&self.core, agent);
    }

    pub async fn agent_models(&self, agent: AgentKind) -> Result<Vec<AgentModel>> {
        match agent {
            AgentKind::Codex => {
                let program = install::require(install::CODEX).await?;
                let home = self.core.paths.codex_home()?;
                let codex = codex::Codex {
                    program: &program,
                    home: &home,
                    connection: &codex_account::connection(&self.core, &home)?,
                };
                codex.models().await
            }
            AgentKind::Claude => {
                let program = install::require(install::CLAUDE).await?;
                let claude = claude::Claude {
                    program: &program,
                    folder: &folder::current(&self.core, agent)?,
                };
                claude.models().await
            }
            AgentKind::ClaudeTerminal => Ok(Vec::new()),
        }
    }

    // Chats.

    pub fn chats(&self, workspace_id: &str) -> Result<Vec<Chat>> {
        let chats = self.core.store.chats(workspace_id)?;
        Ok(chats.iter().map(|chat| self.chat_view(chat)).collect())
    }

    pub fn search_chats(&self, workspace_id: &str, search: &str) -> Result<Vec<ChatMatch>> {
        self.core.store.search_chats(workspace_id, search)
    }

    fn chat_view(&self, chat: &ChatRecord) -> Chat {
        chat.view(self.core.is_running(&chat.id))
    }

    pub fn create_chat(&self, workspace_id: &str, choice: &ModelChoice) -> Result<Chat> {
        let title = match choice.agent {
            AgentKind::ClaudeTerminal => "Claude Code",
            AgentKind::Codex | AgentKind::Claude => text::NEW_CHAT_TITLE,
        };
        let chat = self.core.store.create_chat(workspace_id, choice, title)?;
        self.core.announce_chat(&chat.id);
        Ok(self.chat_view(&chat))
    }

    /// Changes who answers from the next message on. The original Claude Code interface stays
    /// as it is: its conversation isn't the app's.
    pub fn choose_model(&self, chat_id: &str, choice: &ModelChoice) -> Result<Chat> {
        let chat = self.core.store.chat(chat_id)?;
        let is_terminal = |agent| agent == AgentKind::ClaudeTerminal;
        if is_terminal(chat.choice.agent) || is_terminal(choice.agent) {
            return Err(AppError::internal("a terminal keeps its own model"));
        }
        // Its conversation can't be forgotten while it writes.
        if chat.choice.agent != choice.agent && self.turns.is_running(chat_id) {
            return Err(AppError::new(ErrorCode::TurnInProgress, chat_id));
        }
        self.core.store.set_chat_choice(chat_id, choice)?;
        self.forget_conversations();
        self.core.announce_chat(chat_id);
        Ok(self.chat_view(&self.core.store.chat(chat_id)?))
    }

    /// The workspace of a chat.
    pub fn chat_workspace(&self, chat_id: &str) -> Result<String> {
        Ok(self.core.store.chat(chat_id)?.workspace_id)
    }

    pub fn rename_chat(&self, id: &str, title: &str) -> Result<Chat> {
        self.core.store.rename_chat(id, title.trim())?;
        Ok(self.chat_view(&self.core.store.chat(id)?))
    }

    /// Chats that can still come back.
    pub fn deleted_chats(&self, workspace_id: &str) -> Result<Vec<Chat>> {
        let chats = self.core.store.deleted_chats(workspace_id)?;
        Ok(chats.iter().map(|chat| self.chat_view(chat)).collect())
    }

    /// Takes a chat out of the list. All of it stays for a while, so it can come back.
    pub async fn delete_chat(&self, id: &str) -> Result<()> {
        self.core.store.set_chat_deleted(id, Some(now_ms()))?;
        self.turns.stop(id);
        self.terminals.close(&self.core, id);
        self.close_pages(id).await;
        self.core.announce_chat(id);
        Ok(())
    }

    pub fn restore_chat(&self, id: &str) -> Result<Chat> {
        self.core.store.set_chat_deleted(id, None)?;
        self.core.announce_chat(id);
        Ok(self.chat_view(&self.core.store.chat(id)?))
    }

    async fn erase_old_chats(&self) -> Result<()> {
        let old = self
            .core
            .store
            .chats_deleted_before(now_ms() - DELETED_CHAT_MS)?;
        let has_old = !old.is_empty();
        for chat in old {
            self.erase(&chat.id).await?;
        }
        if has_old {
            self.renew_copies();
        }
        Ok(())
    }

    async fn close_pages(&self, chat_id: &str) {
        let browser = self.core.host.browser();
        for tab in browser.tabs(chat_id) {
            if let Err(error) = browser.close(&tab.id).await {
                tracing::warn!(%error, "Could not close a page of a deleted chat");
            }
        }
    }

    /// Deletes a chat for good, with what its assistant kept of it. A conversation of the original
    /// Claude Code is in the person's own history, which the app doesn't touch.
    pub async fn erase_chat(&self, id: &str) -> Result<()> {
        // One whose first message failed never had anything to forget.
        let has_items = !self.core.store.items(id)?.is_empty();
        self.erase(id).await?;
        if has_items {
            self.renew_copies();
        }
        Ok(())
    }

    async fn erase(&self, id: &str) -> Result<()> {
        self.turns.stop(id);
        self.terminals.close(&self.core, id);
        // The assistant writes until it ends, and only then is the conversation's id certain.
        self.turns.wait(id).await;
        self.turns.forget(id);
        self.gateway.forget_chat(id);
        self.close_pages(id).await;
        let chat = self.core.store.chat(id);
        self.core.store.delete_chat(id)?;
        self.core.paths.remove_chat_dir(id);
        self.forget_conversations();
        if let Ok(ChatRecord { workspace_id, .. }) = chat
            && let Err(error) = self.forget_attachments(&workspace_id)
        {
            tracing::warn!(%error, "Could not delete the attachments of a chat");
        }
        Ok(())
    }

    /// For good means in the copies too.
    fn renew_copies(&self) {
        let paths = self.core.paths.clone();
        tokio::task::spawn_blocking(move || {
            if let Err(error) = backups::renew(&paths) {
                tracing::warn!(%error, "Could not renew the copies of the database");
            }
        });
    }

    /// Deletes what the assistants kept of the chats already deleted. What can't be done now is
    /// tried again after the next one and when the app starts.
    fn forget_conversations(&self) {
        let core = Arc::clone(&self.core);
        tokio::spawn(async move {
            if let Err(error) = turns::forget_conversations(&core).await {
                tracing::warn!(%error, "Could not delete what an assistant kept of a chat");
            }
        });
    }

    pub fn chat_items(&self, chat_id: &str) -> Result<Vec<ChatItem>> {
        self.core.store.items(chat_id)
    }

    pub async fn send_message(
        &self,
        chat_id: &str,
        text: &str,
        attachments: &[String],
    ) -> Result<()> {
        let start = Start::Message { text, attachments };
        self.turns
            .start(&self.core, &self.gateway, chat_id, start)
            .await
    }

    /// Asks for the end of the last answer, which was cut. `attachments` are the ones of the
    /// message it answers.
    pub async fn resume_turn(&self, chat_id: &str, attachments: &[String]) -> Result<()> {
        let start = Start::Resume { attachments };
        self.turns
            .start(&self.core, &self.gateway, chat_id, start)
            .await
    }

    /// How many assistants are working.
    pub fn working_count(&self) -> usize {
        self.turns.count()
    }

    /// Stops every assistant before the app ends, and waits for what they did to be saved.
    pub async fn stop_all(&self) {
        self.turns.stop_all().await;
    }

    pub fn stop_turn(&self, chat_id: &str) {
        self.turns.stop(chat_id);
    }

    pub fn decide(&self, item_id: &str, decision: ApprovalDecision) -> Result<()> {
        self.turns
            .decide(&self.core, &self.gateway, item_id, decision)
    }

    /// The person's answers to the questions of an item, or `None` when they closed it.
    pub async fn answer(
        &self,
        item_id: &str,
        answers: Option<HashMap<String, Vec<String>>>,
    ) -> Result<()> {
        let chat_id = self.core.store.item(item_id)?.chat_id;
        // Nobody was waiting: the answer is the next message.
        if let Some(message) = self.turns.answer(&self.core, item_id, answers)? {
            self.send_message(&chat_id, &message, &[]).await?;
        }
        Ok(())
    }

    // Feedback for the makers of the app.

    /// Sends what an assistant proposed: the person accepted.
    pub async fn send_feedback(&self, item_id: &str) -> Result<()> {
        feedback::send(&self.core, item_id).await
    }

    pub fn decline_feedback(&self, item_id: &str) -> Result<()> {
        feedback::decline(&self.core, item_id)
    }

    // Attachments. A file comes in parts, because it can be longer than what fits in a call.

    /// Creates a file for something the person attaches, or a folder. `inside` is another folder
    /// created like this. Answers its path in the workspace.
    pub fn create_attachment(
        &self,
        workspace_id: &str,
        inside: Option<&str>,
        name: &str,
        is_folder: bool,
    ) -> Result<String> {
        attachments::create(&self.folder(workspace_id)?, inside, name, is_folder)
            .map_err(attachments::failed)
    }

    pub fn write_attachment(&self, workspace_id: &str, path: &str, bytes: &[u8]) -> Result<()> {
        attachments::write(&self.folder(workspace_id)?, path, bytes).map_err(attachments::failed)
    }

    /// Answers the path the attachment has from now on.
    pub async fn finish_attachment(&self, workspace_id: &str, path: &str) -> Result<String> {
        attachments::finish(&self.folder(workspace_id)?, path)
            .await
            .map_err(attachments::failed)
    }

    // Terminals.

    /// Opens the original Claude Code interface of a chat, or returns to it if it is open.
    /// Answers what it wrote so far.
    pub async fn open_terminal(
        &self,
        chat_id: &str,
        columns: u16,
        rows: u16,
    ) -> Result<TerminalOutput> {
        if let Some(output) = self.terminals.attach(chat_id, columns, rows) {
            return Ok(output);
        }
        let chat = self.core.store.chat(chat_id)?;
        let workspace = self.core.store.workspace(&chat.workspace_id)?;
        let project = self.core.store.find_project(&workspace.id)?;
        let tool = projects::program(&self.core, &workspace.id)?;
        let mcp_servers = mcp::prepare_for_turn(&self.core, &workspace.id).await?;
        let program = install::require(install::CLAUDE).await?;
        let chat_dir = self.core.paths.chat_dir(chat_id)?;
        let access = self.gateway.open(chat_id, &workspace.id);
        let agent = chat.choice.agent;
        // It goes on where it started: the rest of what was said is only there.
        let started_in = chat.native_connection.as_deref();
        let started_in = folder::of_conversation(&self.core, agent, started_in);
        let (history, session_id, is_new) = match &chat.native_id {
            Some(id) if claude::has_conversation(&started_in.path, id) => {
                (started_in, id.clone(), false)
            }
            _ => {
                let id = uuid::Uuid::new_v4().to_string();
                (folder::current(&self.core, agent)?, id, true)
            }
        };
        let runtime = Runtime {
            harness: "Claude Code",
            model: None,
            effort: None,
        };
        let instructions = instructions::prepare(
            &workspace,
            project.as_ref(),
            tool.as_ref(),
            &mcp_servers,
            &chat_dir,
            runtime,
        )?;
        let command = claude::terminal_command(&claude::TerminalSession {
            program: &program,
            history: &history,
            access: &access,
            tool: tool.as_ref(),
            mcp_servers: &mcp_servers,
            instructions: &instructions.text(),
            folder: Path::new(&workspace.folder),
            chat_dir: &chat_dir,
            session_id: &session_id,
            is_new,
        })?;
        self.core.store.set_chat_conversation(
            chat_id,
            &session_id,
            &history.path.to_string_lossy(),
        )?;
        self.core.store.touch_chat(chat_id)?;
        self.terminals
            .start(&self.core, chat_id, command, access, columns, rows)?;
        Ok(TerminalOutput::default())
    }

    pub fn write_terminal(&self, id: &str, text: &str) -> Result<()> {
        self.terminals.write(id, text)
    }

    pub fn resize_terminal(&self, id: &str, columns: u16, rows: u16) {
        self.terminals.resize(id, columns, rows);
    }

    // Files.

    fn folder(&self, workspace_id: &str) -> Result<PathBuf> {
        Ok(self.core.store.workspace(workspace_id)?.folder.into())
    }

    /// What the assistant has made for the person.
    pub fn files(&self, workspace_id: &str) -> Result<Vec<WorkspaceFile>> {
        files::results(&self.folder(workspace_id)?)
    }

    pub fn read_file(&self, workspace_id: &str, path: &str) -> Result<Vec<u8>> {
        let folder = self.folder(workspace_id)?;
        files::read(&folder, path, files::MAX_VIEWED_FILE_BYTES)
    }

    /// Copies a file of the workspace where the person chose.
    pub fn copy_file(&self, workspace_id: &str, path: &str, target: &Path) -> Result<()> {
        files::copy_out(&self.folder(workspace_id)?, path, target)
    }

    /// The real path of a file or a folder of the workspace.
    pub fn file_path(&self, workspace_id: &str, path: &str) -> Result<PathBuf> {
        files::resolve_inside(&self.folder(workspace_id)?, path)
    }

    /// The real path of a document of the workspace, to open it with the person's own app.
    pub fn document_path(&self, workspace_id: &str, path: &str) -> Result<PathBuf> {
        let document = self.file_path(workspace_id, path)?;
        if document.is_file() && files::is_document(&document) {
            Ok(document)
        } else {
            Err(AppError::new(ErrorCode::NotFound, "not a document"))
        }
    }

    /// Creates a folder in `inside`, a folder of the results. Answers its path.
    pub fn create_folder(&self, workspace_id: &str, inside: &str, name: &str) -> Result<String> {
        results::create_folder(&self.folder(workspace_id)?, inside, name)
    }

    /// Moves results to `inside`, another of their folders. Answers their paths there.
    pub fn move_files(
        &self,
        workspace_id: &str,
        paths: &[String],
        inside: &str,
    ) -> Result<Vec<String>> {
        self.core.note_own_removal(workspace_id, paths);
        let moved = results::move_to(&self.folder(workspace_id)?, paths, inside)?;
        let versions = self.core.versions(workspace_id)?;
        for (from, to) in paths.iter().zip(&moved) {
            versions.follow(from, to);
        }
        Ok(moved)
    }

    /// Copies what the person sent to `inside`, a folder of the results. Answers the new paths.
    pub fn keep_files(
        &self,
        workspace_id: &str,
        paths: &[String],
        inside: &str,
    ) -> Result<Vec<String>> {
        results::keep(&self.folder(workspace_id)?, paths, inside)
    }

    /// Where a page can leave what it downloads until it is complete.
    pub fn downloads(&self, workspace_id: &str) -> Result<PathBuf> {
        self.core.paths.project_dir(workspace_id)?.downloads()
    }

    /// Moves a complete download to the results. Answers its path.
    pub fn keep_download(&self, workspace_id: &str, file: &Path, name: &str) -> Result<String> {
        results::bring_download(&self.folder(workspace_id)?, file, name)
    }

    /// Moves a file that the app made to the results. Answers its path.
    pub fn keep_made(&self, workspace_id: &str, file: &Path, name: &str) -> Result<String> {
        results::bring_made(&self.folder(workspace_id)?, file, name)
    }

    /// Answers the path the result has from now on.
    pub fn rename_file(&self, workspace_id: &str, path: &str, name: &str) -> Result<String> {
        self.core
            .note_own_removal(workspace_id, &[path.to_string()]);
        let renamed = results::rename(&self.folder(workspace_id)?, path, name)?;
        self.core.versions(workspace_id)?.follow(path, &renamed);
        Ok(renamed)
    }

    /// The real path of a file of the workspace, or of how it was in a `version`.
    fn content_path(
        &self,
        workspace_id: &str,
        path: &str,
        version: Option<&str>,
    ) -> Result<PathBuf> {
        match version {
            Some(id) => self.core.versions(workspace_id)?.place(path, id),
            None => self.file_path(workspace_id, path),
        }
    }

    /// A part of a file that is too long to read at once, such as a video.
    pub fn read_part(
        &self,
        workspace_id: &str,
        path: &str,
        version: Option<&str>,
        start: u64,
        length: u64,
    ) -> Result<Vec<u8>> {
        let path = self.content_path(workspace_id, path, version)?;
        files::read_part(&path, start, length)
    }

    /// The sheets of a workbook.
    pub async fn read_sheets(
        &self,
        workspace_id: &str,
        path: &str,
        version: Option<&str>,
    ) -> Result<Vec<Sheet>> {
        documents::sheets(&self.content_path(workspace_id, path, version)?).await
    }

    /// A document of Word or another program for texts, as a page.
    pub async fn read_document(
        &self,
        workspace_id: &str,
        path: &str,
        version: Option<&str>,
    ) -> Result<String> {
        documents::page(&self.content_path(workspace_id, path, version)?).await
    }

    /// Leaves a workbook of Excel in the results. Answers its path.
    pub fn save_workbook(
        &self,
        workspace_id: &str,
        name: &str,
        sheets: &[NewSheet],
    ) -> Result<String> {
        let folder = self.folder(workspace_id)?;
        results::write(
            &folder,
            &format!("{name}.xlsx"),
            &documents::workbook(sheets)?,
        )
    }

    /// How a result was before, the last one first.
    pub fn file_versions(&self, workspace_id: &str, path: &str) -> Result<Vec<FileVersion>> {
        Ok(self.core.versions(workspace_id)?.of(path))
    }

    pub fn read_version(&self, workspace_id: &str, path: &str, id: &str) -> Result<Vec<u8>> {
        files::read_whole(&self.content_path(workspace_id, path, Some(id))?)
    }

    /// Leaves a result as it was in a version. Answers the version it had, to go back to it.
    pub fn restore_version(&self, workspace_id: &str, path: &str, id: &str) -> Result<String> {
        self.core.versions(workspace_id)?.restore(path, id)
    }

    /// Brings back results that an assistant deleted. Answers their paths.
    pub fn recover_files(&self, workspace_id: &str, paths: &[String]) -> Result<Vec<String>> {
        let versions = self.core.versions(workspace_id)?;
        paths.iter().map(|path| versions.recover(path)).collect()
    }

    /// Puts results in the Trash. Answers the id to undo it.
    pub fn delete_files(&self, workspace_id: &str, paths: &[String]) -> Result<String> {
        self.core.note_own_removal(workspace_id, paths);
        let folder = self.folder(workspace_id)?;
        self.deletions
            .delete(self.core.host.as_ref(), &folder, paths)
    }

    pub fn undo_deletion(&self, id: &str) -> Result<()> {
        self.deletions.undo(id)
    }

    /// Fails if the file is too long: showing a part of it, and saving it, would lose the rest.
    pub fn instructions(&self, workspace_id: &str) -> Result<String> {
        let notes = files::instructions(&self.folder(workspace_id)?)?;
        if notes.is_cut {
            return Err(AppError::new(
                ErrorCode::InstructionsTooLong,
                files::INSTRUCTIONS_FILE,
            ));
        }
        Ok(notes.text)
    }

    pub fn set_instructions(&self, workspace_id: &str, text: &str) -> Result<()> {
        files::write_instructions(&self.folder(workspace_id)?, text)
    }

    /// Checks an address before the app opens it.
    pub fn web_address(url: &str) -> Result<Url> {
        http::trusted_url(url)
    }

    /// An address as people write it, without `https://`.
    pub fn typed_address(text: &str) -> Result<Url> {
        browser_tools::web_address(text).map_err(|_| AppError::new(ErrorCode::InvalidUrl, text))
    }

    // Preferences.

    pub fn preference(&self, name: &str) -> Result<Option<String>> {
        self.core.store.setting(&format!("ui.{name}"))
    }

    pub fn set_preference(&self, name: &str, value: &str) -> Result<()> {
        self.core.store.set_setting(&format!("ui.{name}"), value)
    }
}

fn validate_local_input(
    input: &LocalProjectInput,
) -> Result<(String, Option<String>, Option<String>)> {
    let name = one_line(&input.name);
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        return Err(AppError::new(
            ErrorCode::ProjectInvalid,
            "project name is empty or too long",
        ));
    }
    let normalize = |raw: &Option<String>| -> Result<Option<String>> {
        let Some(text) = raw.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(None);
        };
        Ok(Some(Dupla::typed_address(text)?.into()))
    };
    Ok((
        name,
        normalize(&input.admin_url)?,
        normalize(&input.site_url)?,
    ))
}
