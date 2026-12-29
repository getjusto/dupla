//! Where Windows has the assistants' programs. See `install.rs`.

use std::env::{split_paths, var_os};
use std::path::{Path, PathBuf};

use tokio::process::Command;

use crate::agents::process;
use crate::system;

/// Runs the installer of a maker.
pub fn installer(script: &str) -> Command {
    let mut command = process::clean_command("powershell.exe", &system::system_path());
    // Without the first part, a download that fails is an installer that went well. The bar of
    // the downloads makes them many times slower.
    let script = format!(
        "$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; {script}"
    );
    command.args(["-NoProfile", "-NonInteractive"]).args([
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        &script,
    ]);
    command
}

/// Besides the ones of the system.
pub fn usual_folders() -> Vec<PathBuf> {
    let inside = |variable: &str, folders: &[&str]| -> Vec<PathBuf> {
        let start = var_os(variable).map(PathBuf::from);
        let folders = folders.iter();
        folders
            .filter_map(|folder| Some(start.as_ref()?.join(folder)))
            .collect()
    };
    [
        inside("USERPROFILE", &[r".local\bin", r".bun\bin"]),
        inside(
            "LOCALAPPDATA",
            &[
                r"Programs\OpenAI\Codex\bin",
                r"Microsoft\WinGet\Links",
                r"Volta\bin",
                "pnpm",
            ],
        ),
        inside("APPDATA", &["npm"]),
    ]
    .concat()
}

/// The program that `command` runs, if this folder has it. npm leaves a script instead.
pub fn program_in(folder: &Path, command: &str) -> Option<PathBuf> {
    ["exe", "cmd"]
        .iter()
        .map(|kind| folder.join(format!("{command}.{kind}")))
        .find(|path| path.is_file())
}

/// Where the person's own terminal finds `command`: an app gets the same search path.
pub async fn look_elsewhere(command: &str) -> Option<PathBuf> {
    let path = var_os("PATH")?;
    split_paths(&path)
        // An alias of the store isn't a program: it opens the store.
        .filter(|folder| !folder.ends_with(r"Microsoft\WindowsApps"))
        .find_map(|folder| program_in(&folder, command))
}

/// The packages that can have the real program, when `path` is only the script that starts it.
pub fn packages_of(path: &Path) -> Option<Vec<PathBuf>> {
    if path.extension()? != "cmd" {
        return None;
    }
    let packages = path.parent()?.join("node_modules");
    Some(
        ["@openai", "@anthropic-ai"]
            .map(|scope| packages.join(scope))
            .to_vec(),
    )
}

/// Whether it is a program of the system, and not a script.
pub fn is_native(path: &Path) -> bool {
    std::fs::File::open(path).is_ok_and(|mut file| {
        let mut start = [0_u8; 2];
        std::io::Read::read_exact(&mut file, &mut start).is_ok() && &start == b"MZ"
    })
}
