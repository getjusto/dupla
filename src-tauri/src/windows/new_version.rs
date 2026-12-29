//! Changing the app for its next version, on Windows: the installer does it, once this one ends.

use std::path::{Path, PathBuf};
use std::process::Command;

use tauri_plugin_updater::{Error, Update};

/// The installer leaves it beside the app.
const UNINSTALLER: &str = "uninstall.exe";
/// Where the installer runs from, among the temporary files. It can't be deleted while it runs: the
/// one of the next version takes its place.
const INSTALLER_FOLDER: &str = "dupla-update";

/// The folder of the app, when an installer put it there.
pub fn place_of(program: &Path) -> Option<PathBuf> {
    let folder = program.parent()?;
    folder
        .join(UNINSTALLER)
        .is_file()
        .then(|| folder.to_path_buf())
}

/// It is always in a folder of the person.
pub fn is_read_only(_: &Path) -> bool {
    false
}

pub fn is_replaceable(_: &Path) -> bool {
    true
}

/// Starts the installer, which waits for this one to end. The package was already checked with
/// the key of the app.
pub fn install(update: &Update, package: Vec<u8>, opens: bool) -> Result<(), Error> {
    let folder = std::env::temp_dir().join(INSTALLER_FOLDER);
    if folder.exists() {
        std::fs::remove_dir_all(&folder)?;
    }
    std::fs::create_dir(&folder)?;
    let installer = folder.join(format!("Dupla {}.exe", update.version));
    std::fs::write(&installer, package)?;
    let mut command = Command::new(installer);
    // Without asking anything, and as a change of version.
    command.args(["/S", "/UPDATE"]);
    if opens {
        command.arg("/R");
    }
    command.spawn()?;
    Ok(())
}

/// The installer does it.
pub fn open_after_exit(_: &Path) {}
