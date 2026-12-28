//! What every part of the app shares.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::browser::Browser;
use crate::error::Result;
use crate::files::Paths;
use crate::mcp::{self, McpServers};
use crate::model::{AppEvent, ChatItem, ItemContent, Workspace};
use crate::projects::Projects;
use crate::store::{Store, new_id, now_ms};
use crate::versions::Versions;

/// Something of a chat the person should know, even if they are doing something else.
#[derive(Debug, Clone)]
pub struct Notice {
    pub chat_id: String,
    /// Its name.
    pub title: String,
    pub kind: NoticeKind,
}

#[derive(Debug, Clone)]
pub enum NoticeKind {
    /// How the answer starts.
    Answered(String),
    /// The answer couldn't end.
    Failed,
    /// The assistant waits for the person.
    Approval,
    Question(String),
}

/// The window around the core.
pub trait Host: Send + Sync + 'static {
    fn emit(&self, event: AppEvent);
    fn notify(&self, notice: Notice);
    /// Opens `url` in the person's browser.
    fn open_url(&self, url: &str) -> Result<()>;
    /// Puts a file or a folder in the person's Trash. Answers where it is there.
    fn trash(&self, path: &Path) -> Result<PathBuf>;
    /// The browser beside the chat.
    fn browser(&self) -> Arc<dyn Browser>;
}

pub struct Core {
    pub store: Store,
    /// Chats with an assistant working or a terminal open.
    pub running: Mutex<HashSet<String>>,
    pub projects: Projects,
    pub mcp: McpServers,
    pub http: reqwest::Client,
    pub paths: Paths,
    pub host: Arc<dyn Host>,
    /// Results that the person moved or deleted, not the assistant.
    pub own_removals: Mutex<Vec<OwnRemoval>>,
}

/// Longer than any answer.
const OWN_REMOVAL_MS: i64 = 24 * 60 * 60 * 1000;

/// A file or a folder of the results that the person took from where it was.
#[derive(Debug)]
pub struct OwnRemoval {
    pub workspace_id: String,
    pub path: String,
    pub at: i64,
}

impl std::fmt::Debug for Core {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Core")
            .field("paths", &self.paths)
            .finish_non_exhaustive()
    }
}

impl Core {
    pub fn is_running(&self, chat_id: &str) -> bool {
        self.running().contains(chat_id)
    }

    /// Whether no chat has an assistant working.
    pub fn is_idle(&self) -> bool {
        self.running().is_empty()
    }

    /// Marks a chat as running, or not, and shows it.
    pub fn set_running(&self, chat_id: &str, is_running: bool) {
        if is_running {
            self.running().insert(chat_id.to_string());
        } else {
            self.running().remove(chat_id);
        }
        self.announce_chat(chat_id);
    }

    /// Remembers that the person took these from where they were.
    pub fn note_own_removal(&self, workspace_id: &str, paths: &[String]) {
        let mut known = self.own_removals();
        // Only an answer that is still going on can ask for them.
        known.retain(|removal| now_ms() - removal.at < OWN_REMOVAL_MS);
        known.extend(paths.iter().map(|path| OwnRemoval {
            workspace_id: workspace_id.to_string(),
            path: path.trim_end_matches('/').to_string(),
            at: now_ms(),
        }));
    }

    /// Whether the person took `path` from where it was, since a `moment`.
    pub fn is_own_removal(&self, workspace_id: &str, path: &str, moment: i64) -> bool {
        self.own_removals().iter().any(|removal| {
            let rest = path.strip_prefix(removal.path.as_str());
            removal.workspace_id == workspace_id
                && removal.at >= moment
                && rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
    }

    fn own_removals(&self) -> MutexGuard<'_, Vec<OwnRemoval>> {
        self.own_removals
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn running(&self) -> MutexGuard<'_, HashSet<String>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Shows the current state of a chat. It may have been deleted.
    pub fn announce_chat(&self, chat_id: &str) {
        if let Ok(chat) = self.store.chat(chat_id) {
            let chat = chat.view(self.is_running(chat_id));
            self.host.emit(AppEvent::ChatChanged { chat });
        }
    }

    /// Tells the person something of a chat. It may have been deleted.
    pub fn notify(&self, chat_id: &str, kind: NoticeKind) {
        if let Ok(chat) = self.store.chat(chat_id) {
            self.host.notify(Notice {
                chat_id: chat.id,
                title: chat.title,
                kind,
            });
        }
    }

    /// What the results of a workspace were before.
    pub fn versions(&self, workspace_id: &str) -> Result<Versions> {
        let folder = self.store.workspace(workspace_id)?.folder;
        let kept = self.paths.project_dir(workspace_id)?.versions();
        Ok(Versions::new(Path::new(&folder), kept))
    }

    /// A workspace as the interface sees it.
    pub fn workspace(&self, id: &str) -> Result<Workspace> {
        let mut workspace = self.store.workspace(id)?;
        if let Some(project) = &mut workspace.project {
            project.setup = self.projects.setup(id);
        }
        workspace.mcp_servers = mcp::list(self, id)?;
        Ok(workspace)
    }

    /// Shows the current state of a workspace. It may have been removed.
    pub fn announce_workspace(&self, id: &str) {
        if let Ok(workspace) = self.workspace(id) {
            self.host.emit(AppEvent::WorkspaceChanged { workspace });
        }
    }

    /// Adds an item to a chat and shows it.
    pub fn add_item(&self, chat_id: &str, content: ItemContent) -> Result<ChatItem> {
        let item = ChatItem {
            id: new_id(),
            chat_id: chat_id.to_string(),
            created_at: now_ms(),
            content,
        };
        self.save_item(&item)?;
        Ok(item)
    }

    /// Saves a new version of an item and shows it.
    pub fn save_item(&self, item: &ChatItem) -> Result<()> {
        self.store.save_item(item)?;
        self.host.emit(AppEvent::Item { item: item.clone() });
        Ok(())
    }
}
