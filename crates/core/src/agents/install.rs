//! The assistants' programs on this computer: finding them, and installing the version their
//! makers publish.

use std::env::consts::EXE_SUFFIX;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime};

use reqwest::header::LAST_MODIFIED;
use tokio::process::Command;

use super::process;
use crate::error::{AppError, ErrorCode, Result};
use crate::http;
use crate::system;

#[cfg(target_os = "macos")]
#[path = "install_mac.rs"]
mod here;
#[cfg(windows)]
#[path = "install_windows.rs"]
mod here;

type Version = (u32, u32, u32);

/// How long a version is out before the app installs it by itself: a maker withdraws one with a
/// serious fault in its first hours. T3 Code waits the same.
const TRIAL: Duration = Duration::from_secs(24 * 60 * 60);
const RELEASE_TIMEOUT: Duration = Duration::from_secs(10);
/// Codex's lists the files of the version.
const MAX_RELEASE_BYTES: usize = 1024 * 1024;

/// A program published by its maker.
#[derive(Debug, Clone, Copy)]
pub struct Published {
    command: &'static str,
    /// Oldest version with the protections the app relies on (a closed working folder).
    oldest: Version,
    /// The maker's own installer, which also updates. It asks nothing.
    installer: &'static str,
    /// In the path of a program that the installer put there. Each version has its own folder,
    /// so a new one doesn't touch the one a chat is using.
    installed_in: &'static str,
    /// Where the maker says which version is the last one.
    release: &'static str,
}

pub const CODEX: Published = Published {
    command: "codex",
    oldest: (0, 179, 0),
    installer: if cfg!(windows) {
        "$env:CODEX_NON_INTERACTIVE = 1; irm https://chatgpt.com/codex/install.ps1 | iex"
    } else {
        "curl -fsSL https://chatgpt.com/codex/install.sh | CODEX_NON_INTERACTIVE=1 sh"
    },
    installed_in: if cfg!(windows) {
        r"\packages\standalone\releases\"
    } else {
        "/packages/standalone/releases/"
    },
    release: "https://releases.openai.com/codex/channels/latest",
};

pub const CLAUDE: Published = Published {
    command: "claude",
    oldest: (2, 1, 357),
    installer: if cfg!(windows) {
        "irm https://claude.ai/install.ps1 | iex"
    } else {
        "curl -fsSL https://claude.ai/install.sh | bash"
    },
    installed_in: if cfg!(windows) {
        // There it leaves a copy instead of a link to the version.
        r"\.local\bin\claude.exe"
    } else {
        "/claude/versions/"
    },
    release: "https://downloads.claude.ai/claude-code-releases/latest",
};

/// For a person who chose the slower channel in Claude Code. The installer reads their choice.
pub const CLAUDE_STABLE: Published = Published {
    release: "https://downloads.claude.ai/claude-code-releases/stable",
    ..CLAUDE
};

/// The last version of a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Release {
    version: Version,
    /// `None` when the maker doesn't tell.
    since: Option<SystemTime>,
}

impl Release {
    pub fn version_text(&self) -> String {
        text(self.version)
    }

    pub fn is_past_trial(&self) -> bool {
        let age = self.since.map(|since| since.elapsed().unwrap_or_default());
        age.is_none_or(|age| age >= TRIAL)
    }
}

fn text((major, minor, patch): Version) -> String {
    format!("{major}.{minor}.{patch}")
}

#[derive(Debug, Clone)]
pub struct Program {
    /// Real path: Codex starts itself again inside its sandbox, which doesn't follow links.
    pub path: PathBuf,
    version: Option<Version>,
}

impl Program {
    pub fn version_text(&self) -> String {
        self.version.map_or_else(String::new, text)
    }

    pub fn is_too_old(&self, published: Published) -> bool {
        self.version < Some(published.oldest)
    }

    pub fn is_behind(&self, release: &Release) -> bool {
        self.version < Some(release.version)
    }

    /// Whether the maker's installer put it there, and not a package manager.
    pub fn is_from_installer(&self, published: Published) -> bool {
        self.path.to_string_lossy().contains(published.installed_in)
    }

    pub fn folder(&self) -> &Path {
        self.path.parent().unwrap_or(Path::new("/"))
    }

    /// `PATH` for the program: its own folder and the usual ones. An app opened from Finder
    /// only gets the system's.
    pub fn search_path(&self) -> OsString {
        let folders = std::iter::once(self.folder().to_path_buf()).chain(usual_folders());
        std::env::join_paths(folders).unwrap_or_else(|_| system::system_path())
    }
}

/// The program, if it is installed and recent enough.
pub async fn require(published: Published) -> Result<Program> {
    let program = find(published)
        .await
        .ok_or_else(|| AppError::new(ErrorCode::AgentNotInstalled, published.command))?;
    if program.is_too_old(published) {
        let version = program.version_text();
        return Err(AppError::new(ErrorCode::AgentOutdated, version));
    }
    Ok(program)
}

/// Asks the maker for the last version of its program.
pub async fn release(client: &reqwest::Client, published: Published) -> Result<Release> {
    let request = client.get(published.release).timeout(RELEASE_TIMEOUT);
    let response = request.send().await.and_then(|r| r.error_for_status());
    let response = response.map_err(http::unreachable)?;
    let since = response.headers().get(LAST_MODIFIED);
    let since = since.and_then(|date| httpdate::parse_http_date(date.to_str().ok()?).ok());
    let body = http::read_limited(response, MAX_RELEASE_BYTES).await?;
    // Claude Code's is the version alone. Codex's is a JSON object.
    let name = match serde_json::from_slice::<serde_json::Value>(&body) {
        Ok(release) => release["tag_name"].as_str().map(String::from),
        Err(_) => String::from_utf8(body).ok(),
    };
    let version = name.as_deref().and_then(parse_version);
    let version = version.ok_or_else(|| AppError::internal("the release has no version"))?;
    Ok(Release { version, since })
}

/// Runs the maker's installer, and checks that the program is there and starts.
pub async fn install(published: Published) -> Result<Program> {
    let command = here::installer(published.installer);
    let installed = async {
        process::run(command).await?;
        require(published).await
    };
    installed
        .await
        .map_err(|error| AppError::new(ErrorCode::AgentInstallFailed, error.detail))
}

pub async fn find(published: Published) -> Option<Program> {
    let mut found = usual_folders()
        .into_iter()
        .find_map(|folder| here::program_in(&folder, published.command));
    if found.is_none() {
        found = here::look_elsewhere(published.command).await;
    }
    let path = native_program(&system::real_path(found?).ok()?, published.command);
    let mut program = Program {
        path,
        version: None,
    };
    let mut command = Command::new(&program.path);
    system::without_window(&mut command);
    command.arg("--version").env("PATH", program.search_path());
    program.version = parse_version(&output(command).await?);
    Some(program)
}

fn usual_folders() -> Vec<PathBuf> {
    here::usual_folders()
        .into_iter()
        .chain(system::system_folders())
        .collect()
}

async fn output(mut command: Command) -> Option<String> {
    let run = command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(Duration::from_secs(10), run)
        .await
        .ok()?
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// npm installs a script that starts the real program, kept in a neighbouring package.
fn native_program(path: &Path, command: &str) -> PathBuf {
    let Some(roots) = here::packages_of(path) else {
        return path.to_path_buf();
    };
    roots
        .iter()
        .find_map(|root| find_binary(root, command, 7))
        .unwrap_or_else(|| path.to_path_buf())
}

fn find_binary(folder: &Path, command: &str, depth: usize) -> Option<PathBuf> {
    let entries: Vec<PathBuf> = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    let is_program = |path: &&PathBuf| {
        path.file_name()
            .is_some_and(|name| *name == *format!("{command}{EXE_SUFFIX}"))
            && here::is_native(path)
    };
    entries.iter().find(is_program).cloned().or_else(|| {
        let folders = entries
            .iter()
            .filter(|path| depth > 0 && path.is_dir() && !path.is_symlink());
        folders
            .into_iter()
            .find_map(|path| find_binary(path, command, depth - 1))
    })
}

/// The first `1.2.3` in the text.
fn parse_version(text: &str) -> Option<Version> {
    text.split(|c: char| !c.is_ascii_digit() && c != '.')
        .find_map(|word| {
            let mut numbers = word.split('.').map(str::parse);
            match (numbers.next()?, numbers.next()?, numbers.next()?) {
                (Ok(major), Ok(minor), Ok(patch)) => Some((major, minor, patch)),
                _ => None,
            }
        })
}
