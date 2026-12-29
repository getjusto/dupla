//! Where a Mac has the assistants' programs. See `install.rs`.

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use tokio::process::Command;

use super::output;
use crate::agents::process;

/// First bytes of a 64-bit program, and of one for several processors.
const MACH_O: [[u8; 4]; 2] = [[0xcf, 0xfa, 0xed, 0xfe], [0xca, 0xfe, 0xba, 0xbe]];

/// Runs the installer of a maker.
pub fn installer(script: &str) -> Command {
    // The person's own search path: the installer adds its folder to it when it is missing.
    let mut command = process::clean_command("/bin/zsh", "/usr/bin:/bin:/usr/sbin:/sbin".as_ref());
    // Without `pipefail`, a download that fails is an installer that did nothing and went well.
    command.args(["-lc", &format!("set -o pipefail; {script}")]);
    command
}

/// Besides the ones of the system.
pub fn usual_folders() -> Vec<PathBuf> {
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
        .chain(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from))
        .collect()
}

/// The program that `command` runs, if this folder has it.
pub fn program_in(folder: &Path, command: &str) -> Option<PathBuf> {
    let path = folder.join(command);
    is_executable(&path).then_some(path)
}

/// Where the person's own shell finds `command`: covers version managers such as nvm.
pub async fn look_elsewhere(command: &str) -> Option<PathBuf> {
    let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/zsh".into());
    let mut ask = Command::new(shell);
    ask.args(["-lic", &format!("command -v {command}")]);
    let answer = output(ask).await?;
    // The shell's own start-up messages may come first.
    let path = PathBuf::from(answer.lines().last()?.trim());
    (path.is_absolute() && is_executable(&path)).then_some(path)
}

fn is_executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

/// The packages that can have the real program, when `path` is only the script that starts it.
pub fn packages_of(path: &Path) -> Option<Vec<PathBuf>> {
    let is_script = std::fs::File::open(path).is_ok_and(|mut file| {
        let mut start = [0_u8; 2];
        std::io::Read::read_exact(&mut file, &mut start).is_ok() && &start == b"#!"
    });
    // …/node_modules/@openai/codex/bin/codex.js → …/node_modules/@openai
    let package = path.parent().and_then(Path::parent);
    let scope = package.and_then(Path::parent);
    is_script.then(|| {
        [package, scope]
            .into_iter()
            .flatten()
            .map(Path::to_path_buf)
            .collect()
    })
}

/// Whether it is a program of the system, and not a script.
pub fn is_native(path: &Path) -> bool {
    is_executable(path)
        && std::fs::File::open(path).is_ok_and(|mut file| {
            let mut start = [0_u8; 4];
            std::io::Read::read_exact(&mut file, &mut start).is_ok() && MACH_O.contains(&start)
        })
}
