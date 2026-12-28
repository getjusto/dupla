//! Workspaces, projects and chats in SQLite. No credentials.

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection as Db, OptionalExtension as _, Params, ToSql, params};
use uuid::Uuid;

use crate::error::{AppError, ErrorCode, Result};
use crate::model::{
    AgentKind, Chat, ChatItem, ChatMatch, ModelChoice, Project, WaitingFor, Workspace,
};
use crate::project_file::{McpAuthKind, ProjectFile};
use crate::search;

const MAX_FOUND_CHATS: usize = 20;

const SCHEMA: &str = "
CREATE TABLE workspace (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    folder TEXT NOT NULL UNIQUE,
    opened_at INTEGER NOT NULL,
    logo TEXT,
    admin_url TEXT,
    site_url TEXT
);
-- The file a platform publishes for a workspace, and how its program is.
CREATE TABLE project (
    workspace_id TEXT PRIMARY KEY REFERENCES workspace(id) ON DELETE CASCADE,
    url TEXT NOT NULL UNIQUE,
    file TEXT NOT NULL,
    etag TEXT,
    logo TEXT,
    account TEXT,
    connected INTEGER NOT NULL
);
-- Remote HTTP MCP servers added by hand for a workspace. Credentials stay on disk.
CREATE TABLE mcp_server (
    workspace_id TEXT NOT NULL REFERENCES workspace(id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    name TEXT NOT NULL,
    url TEXT NOT NULL,
    auth TEXT NOT NULL,
    client_id TEXT,
    scopes TEXT NOT NULL DEFAULT '[]',
    PRIMARY KEY (workspace_id, id)
);
CREATE TABLE chat (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspace(id) ON DELETE CASCADE,
    agent TEXT NOT NULL,
    model TEXT,
    effort TEXT,
    title TEXT NOT NULL,
    -- The conversation's id at the agent, once it has one.
    native_id TEXT,
    -- How the agent connected when that conversation started, if it can only go on that way.
    native_connection TEXT,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER
);
CREATE INDEX chat_workspace ON chat(workspace_id, updated_at);
CREATE TABLE item (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,
    chat_id TEXT NOT NULL REFERENCES chat(id) ON DELETE CASCADE,
    content TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX item_chat ON item(chat_id, seq);
CREATE INDEX item_waiting ON item(chat_id, seq)
    WHERE json_extract(content, '$.status') = 'waiting';
-- Conversations no chat uses that are still in the history of their assistant.
CREATE TABLE conversation_to_forget (
    native_id TEXT PRIMARY KEY,
    agent TEXT NOT NULL,
    workspace_id TEXT NOT NULL,
    native_connection TEXT
);
CREATE TABLE setting (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
";

/// Before version 3, workspaces had connections to MCP servers. Their chats stay, without them.
const FROM_CONNECTIONS: &str = "
DROP TABLE connection;
ALTER TABLE workspace DROP COLUMN managed;
CREATE TABLE project (
    workspace_id TEXT PRIMARY KEY REFERENCES workspace(id) ON DELETE CASCADE,
    url TEXT NOT NULL UNIQUE,
    file TEXT NOT NULL,
    etag TEXT,
    logo TEXT,
    account TEXT,
    connected INTEGER NOT NULL
);
DROP TABLE conversation_to_forget;
CREATE TABLE conversation_to_forget (
    native_id TEXT PRIMARY KEY,
    agent TEXT NOT NULL,
    workspace_id TEXT NOT NULL
);
-- Codex has a history for each project now: the chats go on with what was said.
UPDATE chat SET native_id = NULL WHERE agent = 'codex';
UPDATE item SET content = json_object(
    'type', 'activity',
    'activity', json_object('kind', 'command', 'command', json_extract(content, '$.title')),
    'status', CASE json_extract(content, '$.status')
        WHEN 'unknown' THEN 'failed' ELSE json_extract(content, '$.status') END,
    'output', json_extract(content, '$.reason')
) WHERE json_extract(content, '$.type') = 'toolCall';
UPDATE item SET content = json_set(content, '$.activity.kind',
    CASE json_extract(content, '$.activity.kind')
        WHEN 'uploadFile' THEN 'readFile' ELSE 'writeFile' END
) WHERE json_extract(content, '$.activity.kind') IN ('uploadFile', 'downloadFile');
";

/// Before version 4, Claude Code always had its history in its default folder.
const FROM_ONE_FOLDER: &str = "
ALTER TABLE conversation_to_forget ADD COLUMN native_connection TEXT;
";

/// Before version 5, a deleted chat was gone.
const FROM_NO_RETURN: &str = "
ALTER TABLE chat ADD COLUMN deleted_at INTEGER;
-- The end of the app cut the moment in which it could still come back.
UPDATE chat SET deleted_at = unixepoch() * 1000
    WHERE id = (SELECT value FROM setting WHERE key = 'ui.chatToDelete');
DELETE FROM setting WHERE key = 'ui.chatToDelete';
CREATE INDEX item_waiting ON item(chat_id, seq)
    WHERE json_extract(content, '$.status') = 'waiting';
";

/// Before version 6, every project came from a remote platform and there were no per-project MCP servers.
const FROM_PLATFORM_ONLY: &str = "
ALTER TABLE workspace ADD COLUMN logo TEXT;
ALTER TABLE workspace ADD COLUMN admin_url TEXT;
ALTER TABLE workspace ADD COLUMN site_url TEXT;
CREATE TABLE mcp_server (
    workspace_id TEXT NOT NULL REFERENCES workspace(id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    name TEXT NOT NULL,
    url TEXT NOT NULL,
    auth TEXT NOT NULL,
    client_id TEXT,
    scopes TEXT NOT NULL DEFAULT '[]',
    PRIMARY KEY (workspace_id, id)
);
";

#[derive(Debug)]
pub struct Store {
    db: Mutex<Db>,
}

/// A remote HTTP MCP server added by hand for a workspace. Credentials stay on disk.
#[derive(Debug, Clone)]
pub struct ManualMcpRecord {
    pub workspace_id: String,
    pub id: String,
    pub name: String,
    pub url: String,
    pub auth: McpAuthKind,
    pub client_id: Option<String>,
    pub scopes: Vec<String>,
}

/// The project of a workspace.
#[derive(Debug, Clone)]
pub struct ProjectRecord {
    pub workspace_id: String,
    /// Where its file is.
    pub url: String,
    /// As it was the last time it could be read.
    pub file: ProjectFile,
    pub etag: Option<String>,
    /// As a `data:` address.
    pub logo: Option<String>,
    /// Who signed in, when the program says it.
    pub account: Option<String>,
    /// The program said that it is signed in.
    pub is_connected: bool,
}

/// A conversation in the history of an agent, which no chat uses anymore.
#[derive(Debug, Clone)]
pub struct ConversationRecord {
    pub agent: AgentKind,
    pub native_id: String,
    pub native_connection: Option<String>,
    pub workspace_id: String,
}

/// A chat with the id the agent gave to the conversation.
#[derive(Debug, Clone)]
pub struct ChatRecord {
    pub id: String,
    pub workspace_id: String,
    pub choice: ModelChoice,
    pub title: String,
    pub native_id: Option<String>,
    pub native_connection: Option<String>,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub waiting_for: Option<WaitingFor>,
}

impl ChatRecord {
    pub fn view(&self, running: bool) -> Chat {
        Chat {
            id: self.id.clone(),
            workspace_id: self.workspace_id.clone(),
            choice: self.choice.clone(),
            title: self.title.clone(),
            updated_at: self.updated_at,
            running,
            deleted_at: self.deleted_at,
            waiting_for: self.waiting_for,
        }
    }
}

pub fn new_id() -> String {
    Uuid::now_v7().to_string()
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        })
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Db::open(path)?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "foreign_keys", "ON")?;
        let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        match version {
            0 => db.execute_batch(&format!("BEGIN; {SCHEMA} PRAGMA user_version = 6; COMMIT;"))?,
            2 => db.execute_batch(&format!(
                "BEGIN; {FROM_CONNECTIONS} {FROM_ONE_FOLDER} {FROM_NO_RETURN} {FROM_PLATFORM_ONLY}
                 PRAGMA user_version = 6; COMMIT;"
            ))?,
            3 => db.execute_batch(&format!(
                "BEGIN; {FROM_ONE_FOLDER} {FROM_NO_RETURN} {FROM_PLATFORM_ONLY}
                 PRAGMA user_version = 6; COMMIT;"
            ))?,
            4 => db.execute_batch(&format!(
                "BEGIN; {FROM_NO_RETURN} {FROM_PLATFORM_ONLY} PRAGMA user_version = 6; COMMIT;"
            ))?,
            5 => db.execute_batch(&format!(
                "BEGIN; {FROM_PLATFORM_ONLY} PRAGMA user_version = 6; COMMIT;"
            ))?,
            6 => {}
            1 => {
                return Err(AppError::internal(
                    "the database is from before the first version",
                ));
            }
            newer => {
                return Err(AppError::new(
                    ErrorCode::DatabaseTooNew,
                    format!("the database is version {newer}"),
                ));
            }
        }
        let store = Self { db: Mutex::new(db) };
        store.close_interrupted_items()?;
        Ok(store)
    }

    fn db(&self) -> MutexGuard<'_, Db> {
        self.db.lock().unwrap_or_else(PoisonError::into_inner)
    }

    // Workspaces.

    pub fn create_workspace(&self, id: &str, name: &str, folder: &str) -> Result<()> {
        self.db().execute(
            "INSERT INTO workspace (id, name, folder, opened_at) VALUES (?, ?, ?, ?)",
            params![id, name, folder, now_ms()],
        )?;
        Ok(())
    }

    pub fn update_workspace_details(
        &self,
        id: &str,
        name: &str,
        admin_url: Option<&str>,
        site_url: Option<&str>,
    ) -> Result<()> {
        self.db().execute(
            "UPDATE workspace SET name = ?, admin_url = ?, site_url = ? WHERE id = ?",
            params![name, admin_url, site_url, id],
        )?;
        Ok(())
    }

    /// Keeps where the folder of a workspace is now. The assistants know their conversations by
    /// the folder: the chats go on in new ones, with what was said.
    pub fn move_workspace(&self, id: &str, folder: &str) -> Result<()> {
        let mut db = self.db();
        let transaction = db.transaction()?;
        transaction.execute(
            "INSERT OR IGNORE INTO conversation_to_forget
                (native_id, agent, workspace_id, native_connection)
             SELECT native_id, agent, workspace_id, native_connection FROM chat
             WHERE workspace_id = ? AND native_id IS NOT NULL",
            [id],
        )?;
        transaction.execute(
            "UPDATE chat SET native_id = NULL WHERE workspace_id = ?",
            [id],
        )?;
        transaction.execute("UPDATE workspace SET folder = ? WHERE id = ?", [folder, id])?;
        transaction.commit()?;
        Ok(())
    }

    /// Most recently opened first.
    pub fn workspaces(&self) -> Result<Vec<Workspace>> {
        let ids: Vec<String> = self
            .db()
            .prepare("SELECT id FROM workspace ORDER BY opened_at DESC")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        ids.iter().map(|id| self.workspace(id)).collect()
    }

    /// A workspace without live setup or MCP status: see `Core::workspace`.
    pub fn workspace(&self, id: &str) -> Result<Workspace> {
        let (mut workspace, local_logo, local_admin, local_site): (
            Workspace,
            Option<String>,
            Option<String>,
            Option<String>,
        ) = self.db().query_row(
            "SELECT id, name, folder, logo, admin_url, site_url FROM workspace WHERE id = ?",
            [id],
            |row| {
                Ok((
                    Workspace {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        folder: row.get(2)?,
                        logo: None,
                        admin_url: None,
                        site_url: None,
                        project: None,
                        mcp_servers: Vec::new(),
                    },
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            },
        )?;
        let project = self.find_project(id)?;
        workspace.logo = project.as_ref().and_then(|p| p.logo.clone()).or(local_logo);
        workspace.admin_url = project
            .as_ref()
            .and_then(|p| p.file.admin.as_ref().map(ToString::to_string))
            .or(local_admin);
        workspace.site_url = project
            .as_ref()
            .and_then(|p| p.file.site.as_ref().map(ToString::to_string))
            .or(local_site);
        workspace.project = project.map(Project::from);
        Ok(workspace)
    }

    pub fn rename_workspace(&self, id: &str, name: &str) -> Result<()> {
        self.db()
            .execute("UPDATE workspace SET name = ? WHERE id = ?", [name, id])?;
        Ok(())
    }

    pub fn touch_workspace(&self, id: &str) -> Result<()> {
        self.db().execute(
            "UPDATE workspace SET opened_at = ? WHERE id = ?",
            params![now_ms(), id],
        )?;
        Ok(())
    }

    /// Removes the workspace with its chats and its project, not its folder.
    pub fn delete_workspace(&self, id: &str) -> Result<()> {
        self.db()
            .execute("DELETE FROM workspace WHERE id = ?", [id])?;
        Ok(())
    }

    // Projects.

    pub fn save_project(&self, project: &ProjectRecord) -> Result<()> {
        self.db().execute(
            "INSERT INTO project (workspace_id, url, file, etag, logo, account, connected)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(workspace_id) DO UPDATE SET file = excluded.file,
                etag = excluded.etag, logo = excluded.logo",
            params![
                project.workspace_id,
                project.url,
                serde_json::to_string(&project.file)?,
                project.etag,
                project.logo,
                project.account,
                project.is_connected,
            ],
        )?;
        Ok(())
    }

    pub fn projects(&self) -> Result<Vec<ProjectRecord>> {
        self.query_projects("", [])
    }

    pub fn find_project(&self, workspace_id: &str) -> Result<Option<ProjectRecord>> {
        Ok(self
            .query_projects("WHERE workspace_id = ?", [workspace_id])?
            .pop())
    }

    pub fn project(&self, workspace_id: &str) -> Result<ProjectRecord> {
        self.find_project(workspace_id)?
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "project"))
    }

    pub fn project_by_url(&self, url: &str) -> Result<Option<ProjectRecord>> {
        Ok(self.query_projects("WHERE url = ?", [url])?.pop())
    }

    fn query_projects(&self, filter: &str, values: impl Params) -> Result<Vec<ProjectRecord>> {
        let rows: Vec<(ProjectRow, String)> = self
            .db()
            .prepare(&format!(
                "SELECT workspace_id, url, etag, logo, account, connected, file
                 FROM project {filter}"
            ))?
            .query_map(values, |row| {
                let project = ProjectRow(
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                );
                Ok((project, row.get(6)?))
            })?
            .collect::<Result<_, _>>()?;
        rows.into_iter()
            .map(|(row, file)| {
                let ProjectRow(workspace_id, url, etag, logo, account, is_connected) = row;
                Ok(ProjectRecord {
                    workspace_id,
                    url,
                    file: serde_json::from_str(&file)?,
                    etag,
                    logo,
                    account,
                    is_connected,
                })
            })
            .collect()
    }

    pub fn set_project_status(
        &self,
        workspace_id: &str,
        is_connected: bool,
        account: Option<&str>,
    ) -> Result<()> {
        self.db().execute(
            "UPDATE project SET connected = ?, account = ? WHERE workspace_id = ?",
            params![is_connected, account, workspace_id],
        )?;
        Ok(())
    }

    // Manual MCP servers.

    pub fn mcp_servers(&self, workspace_id: &str) -> Result<Vec<ManualMcpRecord>> {
        let rows: Vec<(String, String, String, String, Option<String>, String)> = self
            .db()
            .prepare(
                "SELECT id, name, url, auth, client_id, scopes
                 FROM mcp_server WHERE workspace_id = ? ORDER BY name COLLATE NOCASE",
            )?
            .query_map([workspace_id], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            })?
            .collect::<Result<_, _>>()?;
        rows.into_iter()
            .map(|(id, name, url, auth, client_id, scopes)| {
                Ok(ManualMcpRecord {
                    workspace_id: workspace_id.to_string(),
                    id,
                    name,
                    url,
                    auth: serde_json::from_value(auth.into())?,
                    client_id,
                    scopes: serde_json::from_str(&scopes).unwrap_or_default(),
                })
            })
            .collect()
    }

    pub fn save_mcp_server(&self, server: &ManualMcpRecord) -> Result<()> {
        self.db().execute(
            "INSERT INTO mcp_server (workspace_id, id, name, url, auth, client_id, scopes)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(workspace_id, id) DO UPDATE SET
                name = excluded.name,
                url = excluded.url,
                auth = excluded.auth,
                client_id = excluded.client_id,
                scopes = excluded.scopes",
            params![
                server.workspace_id,
                server.id,
                server.name,
                server.url,
                text_of(server.auth)?,
                server.client_id,
                serde_json::to_string(&server.scopes)?,
            ],
        )?;
        Ok(())
    }

    pub fn delete_mcp_server(&self, workspace_id: &str, id: &str) -> Result<()> {
        self.db().execute(
            "DELETE FROM mcp_server WHERE workspace_id = ? AND id = ?",
            params![workspace_id, id],
        )?;
        Ok(())
    }

    // Chats.

    pub fn create_chat(
        &self,
        workspace_id: &str,
        choice: &ModelChoice,
        title: &str,
    ) -> Result<ChatRecord> {
        let id = new_id();
        self.db().execute(
            "INSERT INTO chat (id, workspace_id, agent, model, effort, title, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
            params![
                id,
                workspace_id,
                text_of(choice.agent)?,
                choice.model,
                choice.effort,
                title,
                now_ms()
            ],
        )?;
        self.chat(&id)
    }

    /// Changes who answers in a chat. Another assistant starts a conversation of its own: the
    /// one it replaces is forgotten.
    pub fn set_chat_choice(&self, id: &str, choice: &ModelChoice) -> Result<()> {
        let agent = text_of(choice.agent)?;
        let mut db = self.db();
        let transaction = db.transaction()?;
        transaction.execute(
            "INSERT OR IGNORE INTO conversation_to_forget
                (native_id, agent, workspace_id, native_connection)
             SELECT native_id, agent, workspace_id, native_connection FROM chat
             WHERE id = ? AND agent <> ? AND native_id IS NOT NULL",
            params![id, agent],
        )?;
        transaction.execute(
            "UPDATE chat SET native_id = IIF(agent = ?1, native_id, NULL), agent = ?1,
                model = ?2, effort = ?3 WHERE id = ?4",
            params![agent, choice.model, choice.effort, id],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub fn chats(&self, workspace_id: &str) -> Result<Vec<ChatRecord>> {
        self.query_chats(
            "WHERE workspace_id = ? AND deleted_at IS NULL ORDER BY updated_at DESC",
            workspace_id,
        )
    }

    /// The ones that can come back, the last one deleted first.
    pub fn deleted_chats(&self, workspace_id: &str) -> Result<Vec<ChatRecord>> {
        self.query_chats(
            "WHERE workspace_id = ? AND deleted_at IS NOT NULL ORDER BY deleted_at DESC",
            workspace_id,
        )
    }

    /// The ones deleted before `moment`, of every workspace.
    pub fn chats_deleted_before(&self, moment: i64) -> Result<Vec<ChatRecord>> {
        self.query_chats("WHERE deleted_at < ?", moment)
    }

    /// Deletes a chat that can come back, or brings it back with `None`.
    pub fn set_chat_deleted(&self, id: &str, deleted_at: Option<i64>) -> Result<()> {
        self.db().execute(
            "UPDATE chat SET deleted_at = ? WHERE id = ?",
            params![deleted_at, id],
        )?;
        Ok(())
    }

    pub fn chat(&self, id: &str) -> Result<ChatRecord> {
        self.query_chats("WHERE id = ?", id)?
            .pop()
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "chat"))
    }

    fn query_chats(&self, filter: &str, value: impl ToSql) -> Result<Vec<ChatRecord>> {
        let rows: Vec<(ChatRecord, String, Option<String>)> = {
            let db = self.db();
            let mut statement = db.prepare(&format!(
                "SELECT id, workspace_id, model, title, native_id, updated_at, effort, agent,
                    (SELECT json_extract(item.content, '$.type') FROM item
                     WHERE item.chat_id = chat.id
                        AND json_extract(item.content, '$.status') = 'waiting'
                     ORDER BY seq LIMIT 1),
                    native_connection, deleted_at
                 FROM chat {filter}"
            ))?;
            statement
                .query_map([value], |row| {
                    let chat = ChatRecord {
                        id: row.get(0)?,
                        workspace_id: row.get(1)?,
                        choice: ModelChoice {
                            agent: AgentKind::Codex,
                            model: row.get(2)?,
                            effort: row.get(6)?,
                        },
                        title: row.get(3)?,
                        native_id: row.get(4)?,
                        native_connection: row.get(9)?,
                        updated_at: row.get(5)?,
                        deleted_at: row.get(10)?,
                        waiting_for: None,
                    };
                    Ok((chat, row.get(7)?, row.get(8)?))
                })?
                .collect::<Result<_, _>>()?
        };
        rows.into_iter()
            .map(|(mut chat, agent, waiting_for)| {
                chat.choice.agent = serde_json::from_value(agent.into())?;
                chat.waiting_for = waiting_for
                    .map(|kind| serde_json::from_value(kind.into()))
                    .transpose()?;
                Ok(chat)
            })
            .collect()
    }

    /// Chats of the workspace where the words were written, the most recent first.
    pub fn search_chats(&self, workspace_id: &str, search: &str) -> Result<Vec<ChatMatch>> {
        let words = search::words(search);
        let mut found: Vec<ChatMatch> = Vec::new();
        let db = self.db();
        let mut statement = db.prepare(
            "SELECT item.chat_id, item.id, json_extract(item.content, '$.text')
             FROM item JOIN chat ON chat.id = item.chat_id
             WHERE chat.workspace_id = ? AND chat.deleted_at IS NULL
                AND json_extract(item.content, '$.type') IN ('user', 'assistant')
             ORDER BY item.seq DESC",
        )?;
        let mut rows = statement.query([workspace_id])?;
        while let Some(row) = rows.next()? {
            let (chat_id, item_id, text): (String, String, String) =
                (row.get(0)?, row.get(1)?, row.get(2)?);
            if found.iter().any(|known| known.chat_id == chat_id) {
                continue;
            }
            if let Some(excerpt) = search::excerpt(&text, &words) {
                found.push(ChatMatch {
                    chat_id,
                    item_id,
                    excerpt,
                });
                if found.len() == MAX_FOUND_CHATS {
                    break;
                }
            }
        }
        Ok(found)
    }

    /// Whether a chat of the workspace has `text` in one of its messages, as JSON writes it.
    pub fn is_said(&self, workspace_id: &str, text: &str) -> Result<bool> {
        Ok(self.db().query_row(
            "SELECT EXISTS (SELECT 1 FROM item JOIN chat ON chat.id = item.chat_id
             WHERE chat.workspace_id = ? AND instr(item.content, ?) > 0)",
            [workspace_id, text],
            |row| row.get(0),
        )?)
    }

    pub fn rename_chat(&self, id: &str, title: &str) -> Result<()> {
        self.db()
            .execute("UPDATE chat SET title = ? WHERE id = ?", [title, id])?;
        Ok(())
    }

    /// Keeps the conversation an assistant started for a chat. The one it replaces is
    /// forgotten.
    pub fn set_chat_conversation(&self, id: &str, native_id: &str, connection: &str) -> Result<()> {
        let mut db = self.db();
        let transaction = db.transaction()?;
        transaction.execute(
            "INSERT OR IGNORE INTO conversation_to_forget
                (native_id, agent, workspace_id, native_connection)
             SELECT native_id, agent, workspace_id, native_connection FROM chat WHERE id = ? AND native_id <> ?",
            [id, native_id],
        )?;
        transaction.execute(
            "UPDATE chat SET native_id = ?, native_connection = ? WHERE id = ?",
            params![native_id, connection, id],
        )?;
        transaction.commit()?;
        Ok(())
    }

    pub fn touch_chat(&self, id: &str) -> Result<()> {
        self.db().execute(
            "UPDATE chat SET updated_at = ? WHERE id = ?",
            params![now_ms(), id],
        )?;
        Ok(())
    }

    /// Deletes a chat for good.
    pub fn delete_chat(&self, id: &str) -> Result<()> {
        let mut db = self.db();
        let transaction = db.transaction()?;
        transaction.execute(
            "INSERT OR IGNORE INTO conversation_to_forget
                (native_id, agent, workspace_id, native_connection)
             SELECT native_id, agent, workspace_id, native_connection FROM chat WHERE id = ? AND native_id IS NOT NULL",
            [id],
        )?;
        transaction.execute("DELETE FROM chat WHERE id = ?", [id])?;
        transaction.commit()?;
        Ok(())
    }

    pub fn conversations_to_forget(&self) -> Result<Vec<ConversationRecord>> {
        let rows: Vec<(String, String, Option<String>, String)> = self
            .db()
            .prepare(
                "SELECT agent, native_id, native_connection, workspace_id
                 FROM conversation_to_forget",
            )?
            .query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })?
            .collect::<Result<_, _>>()?;
        rows.into_iter()
            .map(|(agent, native_id, native_connection, workspace_id)| {
                Ok(ConversationRecord {
                    agent: serde_json::from_value(agent.into())?,
                    native_id,
                    native_connection,
                    workspace_id,
                })
            })
            .collect()
    }

    pub fn conversation_forgotten(&self, native_id: &str) -> Result<()> {
        self.db().execute(
            "DELETE FROM conversation_to_forget WHERE native_id = ?",
            [native_id],
        )?;
        Ok(())
    }

    // Items.

    /// Inserts the item, or replaces the content of the one with the same id.
    pub fn save_item(&self, item: &ChatItem) -> Result<()> {
        self.db().execute(
            "INSERT INTO item (id, chat_id, content, created_at) VALUES (?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET content = excluded.content",
            params![
                item.id,
                item.chat_id,
                serde_json::to_string(&item.content)?,
                item.created_at
            ],
        )?;
        Ok(())
    }

    pub fn items(&self, chat_id: &str) -> Result<Vec<ChatItem>> {
        let rows: Vec<(String, String, i64)> = self
            .db()
            .prepare("SELECT id, content, created_at FROM item WHERE chat_id = ? ORDER BY seq")?
            .query_map([chat_id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<Result<_, _>>()?;
        let items = rows.into_iter();
        // One that can't be read doesn't take the rest of its chat with it.
        let items = items.filter_map(|(id, content, created_at)| {
            let content = serde_json::from_str(&content)
                .inspect_err(|error| tracing::warn!(%error, id, "Could not read an item"))
                .ok()?;
            Some(ChatItem {
                id,
                chat_id: chat_id.to_string(),
                created_at,
                content,
            })
        });
        Ok(items.collect())
    }

    pub fn item(&self, id: &str) -> Result<ChatItem> {
        let (chat_id, content, created_at): (String, String, i64) = self.db().query_row(
            "SELECT chat_id, content, created_at FROM item WHERE id = ?",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
        Ok(ChatItem {
            id: id.to_string(),
            chat_id,
            created_at,
            content: serde_json::from_str(&content)?,
        })
    }

    pub fn delete_item(&self, id: &str) -> Result<()> {
        self.db().execute("DELETE FROM item WHERE id = ?", [id])?;
        Ok(())
    }

    /// Chats whose last answer didn't end.
    pub fn interrupted_chats(&self) -> Result<Vec<ChatRecord>> {
        let ids: Vec<String> = self
            .db()
            .prepare(
                "SELECT chat_id FROM item WHERE seq IN (SELECT MAX(seq) FROM item GROUP BY chat_id)
                    AND json_extract(content, '$.type') <> 'turnDone'",
            )?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        ids.iter().map(|id| self.chat(id)).collect()
    }

    /// Work left in the middle when the app closed: nobody is behind it anymore.
    fn close_interrupted_items(&self) -> Result<()> {
        for (kind, old, new) in [
            ("activity", "running", "failed"),
            ("approval", "waiting", "expired"),
            ("question", "waiting", "expired"),
        ] {
            self.db().execute(
                "UPDATE item SET content = json_set(content, '$.status', ?3)
                 WHERE json_extract(content, '$.type') = ?1
                    AND json_extract(content, '$.status') = ?2",
                [kind, old, new],
            )?;
        }
        Ok(())
    }

    // Settings.

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .db()
            .query_row("SELECT value FROM setting WHERE key = ?", [key], |row| {
                row.get(0)
            })
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.db().execute(
            "INSERT INTO setting (key, value) VALUES (?, ?)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }
}

/// `workspace_id`, `url`, `etag`, `logo`, `account` and whether it is connected.
struct ProjectRow(
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    bool,
);

/// How an enum is written in the database, as in JSON.
fn text_of(value: impl serde::Serialize) -> Result<String> {
    serde_json::to_value(value)?
        .as_str()
        .map(String::from)
        .ok_or_else(|| AppError::internal("not a text value"))
}
