//! The folder where the program of an assistant keeps its settings and its session. It is the
//! one the program uses by default, unless the person chose another in the advanced settings:
//! someone can have one for each account, or one that connects through a proxy.

use std::path::{Path, PathBuf};

use super::{claude, codex_account};
use crate::core::Core;
use crate::error::{AppError, ErrorCode, Result};
use crate::model::{AgentFolder, AgentKind};

/// The person's home, as people write it.
const HOME: &str = "~";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub path: PathBuf,
    /// The one the program uses when nobody tells it another.
    pub is_default: bool,
}

/// The name of the default folder in the person's home. The others that the app finds start
/// with it.
fn name(agent: AgentKind) -> &'static str {
    match agent {
        AgentKind::Codex => ".codex",
        AgentKind::Claude | AgentKind::ClaudeTerminal => ".claude",
    }
}

fn setting(agent: AgentKind) -> String {
    format!("agentFolder{}", name(agent))
}

pub fn default(core: &Core, agent: AgentKind) -> Folder {
    at(core, agent, core.paths.person().join(name(agent)))
}

fn at(core: &Core, agent: AgentKind, path: PathBuf) -> Folder {
    Folder {
        is_default: path == core.paths.person().join(name(agent)),
        path,
    }
}

/// The one the app uses.
pub fn current(core: &Core, agent: AgentKind) -> Result<Folder> {
    let chosen = core.store.setting(&setting(agent))?;
    Ok(chosen.map_or_else(|| default(core, agent), |path| at(core, agent, path.into())))
}

/// The one of a conversation that started in `path`. Before the app kept it, it was the
/// default one.
pub fn of_conversation(core: &Core, agent: AgentKind, path: Option<&str>) -> Folder {
    path.map_or_else(|| default(core, agent), |path| at(core, agent, path.into()))
}

/// Uses the folder the person wrote from now on.
pub fn choose(core: &Core, agent: AgentKind, written: &str) -> Result<()> {
    let written = written.trim();
    let path = match Path::new(written).strip_prefix(HOME) {
        Ok(inside) => core.paths.person().join(inside),
        Err(_) => PathBuf::from(written),
    };
    // Without what doesn't change it, such as a final slash: it is compared with others.
    let path: PathBuf = path.components().collect();
    // The default one is created when it is needed.
    let is_usable =
        path.is_absolute() && (path.is_dir() || at(core, agent, path.clone()).is_default);
    if !is_usable {
        return Err(AppError::new(ErrorCode::AgentFolderNotFound, written));
    }
    core.store
        .set_setting(&setting(agent), &path.to_string_lossy())
}

/// The ones there are in the person's home, the default first, and the current one.
pub fn list(core: &Core, agent: AgentKind) -> Result<Vec<AgentFolder>> {
    let mut found: Vec<Folder> = std::fs::read_dir(core.paths.person())?
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(name(agent)))
        .map(|entry| entry.path())
        .filter(|path| has_configuration(agent, path))
        .map(|path| at(core, agent, path))
        .chain([default(core, agent), current(core, agent)?])
        .collect();
    found.sort_by(|a, b| (!a.is_default, &a.path).cmp(&(!b.is_default, &b.path)));
    found.dedup();
    Ok(found
        .iter()
        .map(|folder| AgentFolder {
            path: text(core, &folder.path),
            is_default: folder.is_default,
            provider: match agent {
                AgentKind::Codex => codex_account::provider_name(&folder.path),
                AgentKind::Claude | AgentKind::ClaudeTerminal => claude::provider(&folder.path),
            },
        })
        .collect())
}

/// Other programs also keep folders that start with the same name.
fn has_configuration(agent: AgentKind, folder: &Path) -> bool {
    let files = match agent {
        AgentKind::Codex => ["config.toml", "auth.json"],
        AgentKind::Claude | AgentKind::ClaudeTerminal => ["settings.json", ".claude.json"],
    };
    files.iter().any(|file| folder.join(file).is_file())
}

/// `path` as people write it, with `~`.
pub fn text(core: &Core, path: &Path) -> String {
    match path.strip_prefix(core.paths.person()) {
        Ok(inside) => format!("{HOME}/{}", inside.display()),
        Err(_) => path.display().to_string(),
    }
}
