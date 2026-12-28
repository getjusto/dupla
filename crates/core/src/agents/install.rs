//! The assistants' programs on this computer: finding them, and installing the version their
//! makers publish.

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime};

use reqwest::header::LAST_MODIFIED;
use tokio::process::Command;

use super::process;
use crate::error::{AppError, ErrorCode, Result};
use crate::http;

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
    installer: "curl -fsSL https://chatgpt.com/codex/install.sh | CODEX_NON_INTERACTIVE=1 sh",
    installed_in: "/packages/standalone/releases/",
    release: "https://releases.openai.com/codex/channels/latest",
};

pub const CLAUDE: Published = Published {
    command: "claude",
    oldest: (2, 1, 357),
    installer: "curl -fsSL https://claude.ai/install.sh | bash",
    installed_in: "/claude/versions/",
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
        std::env::join_paths(folders).unwrap_or_else(|_| "/usr/bin:/bin".into())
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
    // The person's own search path: the installer adds its folder to it when it is missing.
    let mut command = process::clean_command("/bin/zsh", "/usr/bin:/bin:/usr/sbin:/sbin".as_ref());
    // Without `pipefail`, a download that fails is an installer that did nothing and went well.
    let script = format!("set -o pipefail; {}", published.installer);
    command.args(["-lc", &script]);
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
        .map(|folder| folder.join(published.command))
        .find(|path| is_executable(path));
    if found.is_none() {
        found = ask_shell(published.command).await;
    }
    let path = native_program(&found?.canonicalize().ok()?, published.command);
    let mut program = Program {
        path,
        version: None,
    };
    let mut command = Command::new(&program.path);
    command.arg("--version").env("PATH", program.search_path());
    program.version = parse_version(&output(command).await?);
    Some(program)
}

fn usual_folders() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let in_home = [
        ".local/bin",
        ".claude/local",
        ".codex/bin",
        ".bun/bin",
        ".npm-global/bin",
        ".volta/bin",
    ];
    in_home
        .iter()
        .map(|folder| home.join(folder))
        .chain(
            [
                "/opt/homebrew/bin",
                "/usr/local/bin",
                "/usr/bin",
                "/bin",
                "/usr/sbin",
                "/sbin",
            ]
            .map(PathBuf::from),
        )
        .collect()
}

/// Where the person's own shell finds `command`: covers version managers such as nvm.
async fn ask_shell(command: &str) -> Option<PathBuf> {
    let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/zsh".into());
    let mut ask = Command::new(shell);
    ask.args(["-lic", &format!("command -v {command}")]);
    let answer = output(ask).await?;
    // The shell's own start-up messages may come first.
    let path = PathBuf::from(answer.lines().last()?.trim());
    (path.is_absolute() && is_executable(&path)).then_some(path)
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

fn is_executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

/// npm installs a script that starts the real program, kept in a neighbouring package.
fn native_program(path: &Path, command: &str) -> PathBuf {
    let is_script = std::fs::File::open(path).is_ok_and(|mut file| {
        let mut start = [0_u8; 2];
        std::io::Read::read_exact(&mut file, &mut start).is_ok() && &start == b"#!"
    });
    if !is_script {
        return path.to_path_buf();
    }
    // …/node_modules/@openai/codex/bin/codex.js → …/node_modules/@openai
    let package = path.parent().and_then(Path::parent);
    let scope = package.and_then(Path::parent);
    [package, scope]
        .into_iter()
        .flatten()
        .find_map(|root| find_binary(root, command, 7))
        .unwrap_or_else(|| path.to_path_buf())
}

fn find_binary(folder: &Path, command: &str, depth: usize) -> Option<PathBuf> {
    /// First bytes of a 64-bit program, and of one for several processors.
    const MACH_O: [[u8; 4]; 2] = [[0xcf, 0xfa, 0xed, 0xfe], [0xca, 0xfe, 0xba, 0xbe]];
    let entries: Vec<PathBuf> = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    let is_program = |path: &&PathBuf| {
        path.file_name().is_some_and(|name| name == command)
            && is_executable(path)
            && std::fs::File::open(path).is_ok_and(|mut file| {
                let mut start = [0_u8; 4];
                std::io::Read::read_exact(&mut file, &mut start).is_ok() && MACH_O.contains(&start)
            })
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
