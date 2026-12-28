//! How Codex connects: like the person's own Codex, in the folder of `folder.rs`.
//!
//! Codex runs with a home of its own, so the instructions, tools and rules the person has for
//! other work stay out. Only the connection is shared: a link to the session, which Codex
//! follows when it renews it, and the provider of their configuration. The app never reads the
//! session, and a copy of it would end the person's own: each renewal works once.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use toml::Table;

use super::codex::Codex;
use super::folder;
use super::install::Program;
use crate::core::Core;
use crate::error::{AppError, ErrorCode, Result};
use crate::files;
use crate::model::{AgentAccount, AgentKind};

const SESSION_FILE: &str = "auth.json";
/// Codex takes it before changing the session.
const SESSION_LOCK: &str = "auth.lock";
/// What Codex's configuration says about where it connects.
const CONNECTION_SETTINGS: [&str; 4] = [
    "model_provider",
    "model_providers",
    "openai_base_url",
    "chatgpt_base_url",
];
/// The provider of Codex when its configuration doesn't choose one.
const DEFAULT_PROVIDER: &str = "openai";

/// Who answers the person's Codex, by the names of its configuration.
#[derive(Debug, Clone)]
pub struct Connection {
    provider: String,
    name: Option<String>,
}

impl Connection {
    /// The one of Codex's configuration.
    fn of(settings: &Table) -> Self {
        let provider = settings
            .get("model_provider")
            .and_then(toml::Value::as_str)
            .unwrap_or(DEFAULT_PROVIDER);
        let name = settings
            .get("model_providers")
            .and_then(|providers| providers.get(provider)?.get("name")?.as_str());
        Self {
            provider: provider.to_string(),
            name: name.map(String::from),
        }
    }

    /// For the person.
    fn name(self) -> String {
        self.name.unwrap_or(self.provider)
    }

    /// Enough for what needs no account.
    pub fn none() -> Self {
        Self {
            provider: DEFAULT_PROVIDER.to_string(),
            name: None,
        }
    }

    /// Tells one connection from another: Codex can't go on with a conversation of another
    /// provider.
    pub fn provider(&self) -> &str {
        &self.provider
    }
}

/// Makes the Codex of `home`, one of the app's, connect like the person's.
pub fn connection(core: &Core, home: &Path) -> Result<Connection> {
    let person = folder::current(core, AgentKind::Codex)?.path;
    let connection = share(&person, home)?;
    // Another provider may need no session.
    if connection.provider == DEFAULT_PROVIDER && !person.join(SESSION_FILE).exists() {
        return Err(AppError::new(ErrorCode::AgentNotSignedIn, "codex"));
    }
    Ok(connection)
}

/// Who the person's Codex is signed in as.
pub async fn account(core: &Core, program: &Program) -> Result<AgentAccount> {
    let home = core.paths.codex_home()?;
    let connection = match connection(core, &home) {
        Err(error) if error.code == ErrorCode::AgentNotSignedIn => return Ok(AgentAccount::None),
        connection => connection?,
    };
    let has_session = home.join(SESSION_FILE).exists();
    let codex = Codex {
        program,
        home: &home,
        connection: &connection,
    };
    Ok(match codex.account().await? {
        AgentAccount::None if has_session => AgentAccount::Expired,
        AgentAccount::None => AgentAccount::None,
        _ if connection.provider != DEFAULT_PROVIDER => AgentAccount::Provider {
            name: connection.name(),
        },
        account => account,
    })
}

/// Codex's own sign-in, for the person's Codex and not only for this app. `on_page` gets the
/// page they have to open.
pub async fn sign_in(
    core: &Core,
    program: &Program,
    on_page: impl FnOnce(&str) + Send,
) -> Result<()> {
    let home = folder::current(core, AgentKind::Codex)?.path;
    files::create_private_dir(&home)?;
    let codex = Codex {
        program,
        home: &home,
        connection: &Connection::none(),
    };
    codex.sign_in(on_page).await
}

/// Makes the Codex of `home` connect like the one of `person`.
fn share(person: &Path, home: &Path) -> Result<Connection> {
    /// Two chats can start at once.
    static SHARING: Mutex<()> = Mutex::new(());
    let _sharing = SHARING.lock().unwrap_or_else(PoisonError::into_inner);

    for name in [SESSION_FILE, SESSION_LOCK] {
        link(&person.join(name), &home.join(name))?;
    }
    let settings = connection_settings(&person.join("config.toml"))?;
    let text = toml::to_string(&settings).map_err(AppError::internal)?;
    let configuration = home.join("config.toml");
    if std::fs::read_to_string(&configuration).ok().as_ref() != Some(&text) {
        // A provider can have a key among its settings.
        files::write_private(&configuration, text.as_bytes())?;
    }

    Ok(Connection::of(&settings))
}

/// The service of the Codex of `folder`, when it isn't OpenAI's own.
pub fn provider_name(folder: &Path) -> Option<String> {
    let connection = Connection::of(&settings(&folder.join("config.toml")).ok()?);
    (connection.provider != DEFAULT_PROVIDER).then(|| connection.name())
}

/// Whether the person wants the Codex of `folder` to look for updates.
pub fn allows_updates(folder: &Path) -> bool {
    let settings = settings(&folder.join("config.toml"));
    let checks = settings.map(|settings| settings.get("check_for_update_on_startup").cloned());
    !matches!(checks, Ok(Some(toml::Value::Boolean(false))))
}

fn connection_settings(configuration: &Path) -> Result<Table> {
    let mut settings = settings(configuration)?;
    settings.retain(|name, _| CONNECTION_SETTINGS.contains(&name));
    Ok(settings)
}

fn settings(configuration: &Path) -> Result<Table> {
    let text = match std::fs::read_to_string(configuration) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Table::new()),
        Err(error) => return Err(error.into()),
    };
    // The text of the error would show a piece of the file.
    toml::from_str(&text).map_err(|_| {
        let path = configuration.display();
        AppError::new(ErrorCode::AgentFailed, format!("{path} isn't valid TOML"))
    })
}

fn link(target: &Path, link: &Path) -> Result<()> {
    if std::fs::read_link(link).is_ok_and(|current| current == target) {
        return Ok(());
    }
    // In one step: a Codex that is running may be about to read it.
    let temporary: PathBuf = link.with_extension("link");
    match std::fs::remove_file(&temporary) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    std::os::unix::fs::symlink(target, &temporary)?;
    std::fs::rename(&temporary, link)?;
    Ok(())
}
