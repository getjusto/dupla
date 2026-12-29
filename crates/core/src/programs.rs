//! The programs of the projects. The app installs them with a Node of its own, because people
//! don't have one, and always runs them closed in their project (`enclosure`): whoever writes a
//! project file chooses this program, so it can't reach anything else of the person.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest as _, Sha256};

use crate::agents::process;
use crate::core::Core;
use crate::enclosure::{self, Enclosure};
use crate::error::{AppError, ErrorCode, Result};
use crate::files::{self, ProjectDir};
use crate::http;
use crate::project_file::{Cli, HOME_PLACEHOLDER};
use crate::system::{self, LIST_SEPARATOR};

const NODE_VERSION: &str = "26.15.1";
/// The name of the build for this computer, and its hash.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const NODE: (&str, &str) = (
    "darwin-arm64",
    "6c0bb15defe2f5ce840456c1fbb47a9e53a5783ae6a6da0014b73bb81f0d2d20",
);
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
const NODE: (&str, &str) = (
    "darwin-x64",
    "ebe87985d5839d0a8e44eadaab59b7beb8c06e5f76edd492c3f00c4859311fc9",
);
#[cfg(all(windows, target_arch = "aarch64"))]
const NODE: (&str, &str) = (
    "win-arm64",
    "41319cc1ed09ff2ec785fcc23343867d03e9479c5ebed3546a7fa50fb220729a",
);
#[cfg(all(windows, target_arch = "x86_64"))]
const NODE: (&str, &str) = (
    "win-x64",
    "d2547f11d5f9b9d227c73ae32ce7c47ea9acfdf1fe77421268909c5e0c37de1e",
);
/// How each system packs it, and where it has what the app runs.
const NODE_ARCHIVE: &str = if cfg!(windows) { "zip" } else { "tar.xz" };
const NODE_PROGRAM: &str = if cfg!(windows) {
    "node.exe"
} else {
    "bin/node"
};
const NPM: &str = if cfg!(windows) {
    "node_modules/npm/bin/npm-cli.js"
} else {
    "lib/node_modules/npm/bin/npm-cli.js"
};
const MAX_NODE_BYTES: usize = 80 * 1024 * 1024;
const NODE_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const REGISTRY: &str = "https://registry.npmjs.org";
/// Two projects can ask for the same thing at once.
static INSTALLING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn failed(detail: impl std::fmt::Display) -> AppError {
    AppError::new(ErrorCode::ProgramInstallFailed, detail.to_string())
}

/// Whether the Node of the app is here already.
pub fn has_runtime(core: &Core) -> bool {
    node(core).exists()
}

/// Whether the program of `cli` is installed.
pub fn is_installed(core: &Core, cli: &Cli) -> bool {
    has_runtime(core) && entry(&package_dir(core, cli), &cli.command).is_ok()
}

fn runtime_dir(core: &Core) -> PathBuf {
    let (platform, _) = NODE;
    let name = format!("node-v{NODE_VERSION}-{platform}");
    core.paths.runtimes().join(name)
}

fn node(core: &Core) -> PathBuf {
    runtime_dir(core).join(NODE_PROGRAM)
}

/// Downloads the app's Node, if it isn't here.
pub async fn install_runtime(core: &Core) -> Result<()> {
    let _installing = INSTALLING.lock().await;
    let folder = runtime_dir(core);
    if node(core).exists() {
        return Ok(());
    }
    let (_, expected) = NODE;
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    let url = format!("https://nodejs.org/dist/v{NODE_VERSION}/{name}.{NODE_ARCHIVE}");
    let response = core.http.get(url).timeout(NODE_TIMEOUT).send().await;
    let response = response.map_err(http::unreachable)?;
    let bytes = http::read_success(response, MAX_NODE_BYTES).await?;
    if hex(&Sha256::digest(&bytes)) != expected {
        return Err(failed("the Node that arrived isn't the expected one"));
    }
    let new = Unfinished::new(&core.paths.runtimes())?;
    let archive = new.0.join(format!("node.{NODE_ARCHIVE}"));
    tokio::fs::write(&archive, &bytes).await?;
    // The one of the system knows how each archive is packed.
    let tar = system::system_folders()[0].join("tar");
    let mut command = process::clean_command(tar, &system::system_path());
    command.arg("-xf").arg(&archive).arg("-C").arg(&new.0);
    process::run(command).await.map_err(failed)?;
    std::fs::rename(new.0.join(&*name), &folder)?;
    Ok(())
}

/// Where a package is installed. Each version has its own folder, so one in use never changes.
fn package_dir(core: &Core, cli: &Cli) -> PathBuf {
    let digest = hex(&Sha256::digest(&cli.package));
    let name = format!("{}-{}", cli.command, &digest[..16]);
    core.paths.packages().join(name)
}

/// Installs the program of `cli`, if it isn't here.
pub async fn install(core: &Core, cli: &Cli) -> Result<()> {
    install_runtime(core).await?;
    let _installing = INSTALLING.lock().await;
    let folder = package_dir(core, cli);
    if entry(&folder, &cli.command).is_ok() {
        return Ok(());
    }
    let new = Unfinished::new(&core.paths.packages())?;
    let node = node(core);
    let npm = runtime_dir(core).join(NPM);
    let mut command = process::clean_command(&node, &search_path(&node));
    command
        .arg(npm)
        .args(["install", "--omit=dev", "--no-audit", "--no-fund"])
        // Nothing of the package runs outside its sandbox.
        .arg("--ignore-scripts")
        .args(["--registry", REGISTRY])
        .arg("--prefix")
        .arg(&new.0)
        .arg(&cli.package)
        .current_dir(&new.0)
        // The person's own settings can point to another registry.
        .env("npm_config_userconfig", system::NO_FILE)
        .env("npm_config_update_notifier", "false")
        .env("npm_config_cache", core.paths.packages().join(".cache"));
    process::run(command)
        .await
        .map_err(|error| failed(error.detail))?;
    entry(&new.0, &cli.command)?;
    if folder.exists() {
        std::fs::remove_dir_all(&folder)?;
    }
    std::fs::rename(&new.0, &folder)?;
    Ok(())
}

/// The file that `command` runs, in the only package that was asked for in `folder`.
fn entry(folder: &Path, command: &str) -> Result<PathBuf> {
    let read = |path: PathBuf| -> Result<Value> {
        Ok(serde_json::from_slice(
            &std::fs::read(path).map_err(failed)?,
        )?)
    };
    let installed = read(folder.join("package.json"))?;
    let name = installed["dependencies"]
        .as_object()
        .and_then(|packages| packages.keys().next())
        .ok_or_else(|| failed("nothing was installed"))?;
    let package = folder.join("node_modules").join(name);
    let bin = &read(package.join("package.json"))?["bin"];
    // A single program has the name of its package.
    let is_named = || name.rsplit('/').next() == Some(command);
    let program = bin[command]
        .as_str()
        .or_else(|| bin.as_str().filter(|_| is_named()))
        .ok_or_else(|| failed(format!("the package has no program {command}")))?;
    let program = system::real_path(package.join(program)).map_err(failed)?;
    if !program.starts_with(system::real_path(&package).map_err(failed)?) {
        return Err(failed("the program is outside its package"));
    }
    Ok(program)
}

/// The program of a project, ready to run.
#[derive(Debug, Clone)]
pub struct ProjectProgram {
    pub command: String,
    /// The folder of the `PATH` that has it.
    pub folder: PathBuf,
    /// What every command of the project's terminal gets.
    pub env: Vec<(String, String)>,
    /// Beginnings of commands that run without a review.
    pub unreviewed: Vec<Vec<String>>,
}

/// Leaves the program of `cli` ready for the terminal of a project: a small one with its name
/// that runs it closed in `folder`, the project's.
pub fn prepare(
    core: &Core,
    cli: &Cli,
    directory: &ProjectDir,
    folder: &Path,
) -> Result<ProjectProgram> {
    let package = package_dir(core, cli);
    let program = entry(&package, &cli.command)?;
    let private = system::real_path(directory.private()?)?;
    let home = private.to_string_lossy().into_owned();
    let env: Vec<(String, String)> = cli
        .env
        .iter()
        .map(|(name, value)| (name.clone(), value.replace(HOME_PLACEHOLDER, &home)))
        .collect();
    let runtime = system::real_path(runtime_dir(core))?;
    let node = runtime.join(NODE_PROGRAM);
    let programs = directory.programs()?;
    let written = enclosure::write_launcher(&Enclosure {
        command: &cli.command,
        launchers: &programs,
        path: search_path(&node),
        node,
        program,
        env: &env,
        login_code: cli.login_code.as_deref(),
        person: system::real_path(core.paths.person())?,
        data: system::real_path(core.paths.data())?,
        runtime,
        package: system::real_path(package)?,
        private,
        folder: system::real_path(folder)?,
        rules: directory.rules(),
    })?;
    // The previous one may have had another name.
    for old in std::fs::read_dir(&programs)?.flatten() {
        // One that is still running can't be deleted in every system: the next time.
        if !written.contains(&old.path())
            && let Err(error) = std::fs::remove_file(old.path())
        {
            tracing::info!(%error, "Could not delete the launcher of a program");
        }
    }
    Ok(ProjectProgram {
        command: cli.command.clone(),
        folder: programs,
        env,
        unreviewed: cli.unreviewed.clone(),
    })
}

impl ProjectProgram {
    /// A command of the app itself, in the folder of the project.
    pub fn run(&self, arguments: &[String], folder: &Path) -> tokio::process::Command {
        let launcher = enclosure::launcher(&self.folder, &self.command);
        let mut command = process::clean_command(launcher, &system::system_path());
        command.args(arguments).current_dir(folder);
        command
    }

    /// `path` with this program before any other.
    pub fn search_path(&self, path: &std::ffi::OsStr) -> OsString {
        let mut found = self.folder.clone().into_os_string();
        found.push(LIST_SEPARATOR);
        found.push(path);
        found
    }

    /// Whether a command of the terminal is this program, and only looks at things. `None` for
    /// any other command.
    pub fn recognize(&self, script: &str) -> Option<bool> {
        let words = shlex::split(script)?;
        let (program, arguments) = words.split_first()?;
        (*program == self.command).then(|| {
            self.unreviewed
                .iter()
                .any(|rule| arguments.starts_with(rule))
        })
    }
}

/// Deletes the packages no project uses, once the app starts.
pub fn forget_unused(core: &Core, used: &[Cli]) {
    let used: Vec<PathBuf> = used.iter().map(|cli| package_dir(core, cli)).collect();
    let found = [
        (core.paths.packages(), used),
        (core.paths.runtimes(), vec![runtime_dir(core)]),
    ];
    for (folder, used) in found {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let is_cache = entry.file_name() == ".cache";
            if !is_cache
                && !used.contains(&path)
                && let Err(error) = std::fs::remove_dir_all(&path)
            {
                tracing::warn!(%error, "Could not delete an old program");
            }
        }
    }
}

fn search_path(node: &Path) -> OsString {
    let mut path = node.parent().unwrap_or(node).as_os_str().to_owned();
    path.push(LIST_SEPARATOR);
    path.push(system::system_path());
    path
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A folder for something half done. It is deleted when this is dropped.
struct Unfinished(PathBuf);

impl Unfinished {
    fn new(inside: &Path) -> Result<Self> {
        let folder = inside.join(format!(".new-{}", uuid::Uuid::new_v4()));
        files::create_private_dir(&folder)?;
        Ok(Self(folder))
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        // It isn't here when it was finished.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
