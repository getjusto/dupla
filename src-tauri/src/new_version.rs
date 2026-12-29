//! Changing the app for its next version, on a Mac: a folder that takes the place of another.

use std::path::{Path, PathBuf};
use std::process::Command;

use rustix::fs::{Access, access};
use rustix::io::Errno;
use tauri_plugin_updater::{Error, Update};

/// Waits for the process `$0` to end and opens the app in `$1`. Opened earlier, the new one would
/// find this one running and leave.
const OPEN_AFTER: &str =
    r#"while kill -0 "$0" 2>/dev/null; do sleep 0.1; done; exec /usr/bin/open "$1""#;

/// Puts the new version in the place of this one.
pub fn install(update: &Update, package: Vec<u8>, _: bool) -> Result<(), Error> {
    update.install(package)
}

/// The app that has `program` in `Contents/MacOS`. In development there is none.
pub fn place_of(program: &Path) -> Option<PathBuf> {
    let bundle = program.ancestors().nth(3)?;
    (bundle.extension()? == "app").then(|| bundle.to_path_buf())
}

/// Its installer, or the copy that the Mac runs of an app that is still where it was downloaded.
pub fn is_read_only(bundle: &Path) -> bool {
    access(bundle, Access::WRITE_OK) == Err(Errno::ROFS)
}

/// Whether the app can be changed without the password of the Mac.
pub fn is_replaceable(bundle: &Path) -> bool {
    [Some(bundle), bundle.parent()]
        .into_iter()
        .flatten()
        .all(|folder| access(folder, Access::WRITE_OK).is_ok())
}

pub fn open_after_exit(bundle: &Path) {
    let opening = Command::new("/bin/sh")
        .args(["-c", OPEN_AFTER, &std::process::id().to_string()])
        .arg(bundle)
        .spawn();
    if let Err(error) = opening {
        tracing::error!(%error, "Could not open the new version");
    }
}
