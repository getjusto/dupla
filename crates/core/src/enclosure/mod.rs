//! Closes the program of a project in it: it reads and writes in the folder of the project and in
//! its own private one, and reaches the internet. Nothing else of the person.
//!
//! The assistants run it by its name, as any other command. What has that name is a small launcher
//! of the app, which starts the real one closed.

#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod here;
#[cfg(windows)]
#[path = "windows.rs"]
mod here;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub use here::write_launcher;
#[cfg(windows)]
pub use here::{forget, inherit_access};

/// What configures other assistants and editors, at the top of the folder of a project. They run
/// what these say when they open it, so its program can't write them.
const CONFIGURATION: [(&str, &str); 6] = [
    ("FOLDER_AGENTS", ".agents"),
    ("FOLDER_CLAUDE", ".claude"),
    ("FOLDER_CODEX", ".codex"),
    ("FOLDER_GIT", ".git"),
    ("FOLDER_MCP", ".mcp.json"),
    ("FOLDER_VSCODE", ".vscode"),
];

/// A program and the places it can reach. The paths are real ones, without links.
#[derive(Debug)]
pub struct Enclosure<'a> {
    pub command: &'a str,
    /// The folder of the `PATH` where the launcher goes.
    pub launchers: &'a Path,
    pub node: PathBuf,
    pub program: PathBuf,
    /// Its `PATH`.
    pub path: OsString,
    pub env: &'a [(String, String)],
    /// The only variable it takes from who runs it, if it is there.
    pub login_code: Option<&'a str>,
    /// The person's home: it knows where it is and can't look inside.
    pub person: PathBuf,
    /// The app's own data, which has the folders below. Where everything starts closed, nobody
    /// has to name it.
    #[cfg_attr(windows, expect(dead_code))]
    pub data: PathBuf,
    /// It only reads these two.
    pub runtime: PathBuf,
    pub package: PathBuf,
    /// It reads and writes in these two.
    pub private: PathBuf,
    pub folder: PathBuf,
    /// Where the rules go, in the systems that read them from a file.
    #[cfg_attr(windows, expect(dead_code))]
    pub rules: PathBuf,
}

/// The launcher of `command` in the folder that has it.
pub fn launcher(launchers: &Path, command: &str) -> PathBuf {
    launchers.join(format!("{command}{}", std::env::consts::EXE_SUFFIX))
}
