//! One session for two Codex. A link, as in the other systems, when Windows lets the person make
//! one: it asks for an administrator or for its mode for developers.
//!
//! Without a link there are two files, and this keeps them the same. Each renewal of a session
//! works once, so a Codex with the old one would end it for both. What makes it safe is Codex's own
//! lock: it takes it before looking at the session, and lets it go once the new one is saved. The
//! two have the same lock, which is one file with two names, and this copies the session while it
//! has it.

use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Result as IoResult};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use crate::error::Result;
use crate::files;
use crate::system;

/// Windows asks for more rights than the person has to make a link.
const NOT_ALLOWED: i32 = 1314;
/// Codex only renews a session near its end, days or hours after the last time. This looks at the
/// dates of two files.
const LOOK_EVERY: Duration = Duration::from_millis(250);

/// Two files with the same session.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Pair {
    theirs: PathBuf,
    ours: PathBuf,
    lock: PathBuf,
}

/// The ones to look after, since the first time they were used.
static PAIRS: LazyLock<Mutex<HashSet<Pair>>> = LazyLock::new(|| {
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(LOOK_EVERY);
            for pair in pairs().iter() {
                if let Err(error) = pair.make_equal() {
                    tracing::warn!(%error, "Could not bring a session of Codex");
                }
            }
        }
    });
    Mutex::default()
});

fn pairs() -> MutexGuard<'static, HashSet<Pair>> {
    PAIRS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Makes `ours` the same session as `theirs`, with the same lock.
pub fn share_session(theirs: &Path, ours: &Path, locks: (&Path, &Path)) -> Result<()> {
    match system::link_file(theirs, ours).and_then(|()| system::link_file(locks.0, locks.1)) {
        Err(error) if error.raw_os_error() == Some(NOT_ALLOWED) => {}
        linked => return Ok(linked?),
    }
    let pair = Pair {
        theirs: theirs.to_path_buf(),
        ours: ours.to_path_buf(),
        lock: locks.0.to_path_buf(),
    };
    let mut pairs = pairs();
    if !pairs.contains(&pair) {
        if let Some(folder) = theirs.parent() {
            files::create_private_dir(folder)?;
        }
        share_lock(locks.0, locks.1)?;
        pairs.insert(pair.clone());
    }
    Ok(pair.make_equal()?)
}

/// Makes the two locks the same file. Codex only opens it: it never puts another in its place.
fn share_lock(theirs: &Path, ours: &Path) -> IoResult<()> {
    OpenOptions::new().append(true).create(true).open(theirs)?;
    if ours.exists() {
        // The last time, or of another folder of Codex.
        std::fs::remove_file(ours)?;
    }
    std::fs::hard_link(theirs, ours)
}

fn written(path: &Path) -> IoResult<Option<SystemTime>> {
    match path.metadata() {
        Ok(metadata) => Ok(Some(metadata.modified()?)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

impl Pair {
    /// A copy keeps the date: with the same one they are the same.
    fn is_equal(&self) -> IoResult<bool> {
        Ok(written(&self.theirs)? == written(&self.ours)?)
    }

    /// Gives the session that was written last to the other one.
    fn make_equal(&self) -> IoResult<()> {
        if self.is_equal()? {
            return Ok(());
        }
        let lock = File::options().read(true).write(true).open(&self.lock)?;
        // Until the Codex that has it saves its session. It ends with the file.
        lock.lock()?;
        match (written(&self.theirs)?, written(&self.ours)?) {
            // They signed out, and signing in is always in their folder.
            (None, Some(_)) => std::fs::remove_file(&self.ours),
            (Some(theirs), Some(ours)) if theirs < ours => copy(&self.ours, &self.theirs),
            (theirs, ours) if theirs != ours => copy(&self.theirs, &self.ours),
            _ => Ok(()),
        }
    }
}

/// In one step: a Codex can be reading it.
fn copy(from: &Path, to: &Path) -> IoResult<()> {
    let temporary = to.with_extension(format!("{}.new", std::process::id()));
    std::fs::copy(from, &temporary)?;
    std::fs::rename(temporary, to)
}
