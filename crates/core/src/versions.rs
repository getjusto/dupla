//! What each result was before it changed. A copy of every file is kept when an answer starts and
//! when it ends, out of the reach of the assistants. On the disks of Macs it is a clone: it takes
//! no space until one of the two changes.

use std::collections::HashMap;
use std::fs::{File, Metadata};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sha2::{Digest as _, Sha256};

use crate::error::{AppError, ErrorCode, Result};
use crate::files::{self, MAX_LISTED_FILES};
use crate::model::FileVersion;
use crate::store::now_ms;
use crate::system;

/// The last ones of each file.
const MAX_VERSIONS: usize = 30;
/// A disk that can't clone keeps a real copy: only of the ones that are cheap.
const MAX_COPIED_BYTES: u64 = 20 * 1024 * 1024;
/// In the folder of the versions of a file: the path it has.
const PATH_FILE: &str = "path";
/// The same, once the file isn't there: since when.
const GONE_FILE: &str = "gone";
/// How long the ones of a file that isn't there stay.
const GONE_MS: i64 = 30 * 24 * 60 * 60 * 1000;

/// The results of a moment, by their path, with the version of each one.
pub type Snapshot = HashMap<String, String>;

/// The results of `after` that are new or changed since `before`, the last one first. By what is in
/// them: Windows also dates a file when only its permissions change, as Codex does.
pub fn changed(before: &Snapshot, after: &Snapshot) -> Vec<String> {
    let mut changed: Vec<_> = after
        .iter()
        .filter(|(path, id)| before.get(*path) != Some(id))
        .map(|(path, id)| (parts_of(id).map(|(saved_at, _)| saved_at), path))
        .collect();
    changed.sort_by_key(|(saved_at, path)| (std::cmp::Reverse(*saved_at), *path));
    changed.truncate(MAX_LISTED_FILES);
    changed.into_iter().map(|(_, path)| path.clone()).collect()
}

/// The versions of the results of a workspace.
#[derive(Debug, Clone)]
pub struct Versions {
    /// The folder of the workspace.
    work: PathBuf,
    kept: PathBuf,
}

impl Versions {
    pub fn new(work: &Path, kept: PathBuf) -> Self {
        Self {
            work: work.to_path_buf(),
            kept,
        }
    }

    /// Keeps every result as it is now, and answers which ones there are. The ones that are
    /// already kept cost nothing.
    pub fn keep_all(&self) -> Snapshot {
        let mut now = Snapshot::new();
        for (path, metadata) in files::walk_results(&self.work) {
            if metadata.is_file() {
                if let Err(error) = self.keep(&path, &metadata) {
                    tracing::warn!(%error, "Could not keep a version of a file");
                }
                now.insert(path, id_of(&metadata));
            }
        }
        now
    }

    /// The results of `before` that aren't in `after`, and can come back. The versions of one that
    /// only has another name or place go with it.
    pub fn removed(&self, before: &Snapshot, after: &Snapshot) -> Vec<String> {
        let gone = before.keys().filter(|path| !after.contains_key(*path));
        let mut gone: Vec<&String> = gone.collect();
        gone.sort();
        let mut new: Vec<&String> = after
            .keys()
            .filter(|path| !before.contains_key(*path))
            .collect();
        let mut removed = Vec::new();
        for path in gone {
            let Some(id) = before.get(path) else { continue };
            let place = new
                .iter()
                .position(|other| self.is_same(path, id, other, after));
            match place {
                Some(place) => self.follow(path, new.swap_remove(place)),
                None if self.place(path, id).is_ok() => removed.push(path.clone()),
                // A disk that can't clone, and a file too long to copy.
                None => {}
            }
        }
        removed
    }

    /// Whether the result `other` is what `path` was in the version `id`.
    fn is_same(&self, path: &str, id: &str, other: &str, now: &Snapshot) -> bool {
        let Some(other_id) = now.get(other) else {
            return false;
        };
        if other_id == id {
            return true;
        }
        // Copied and then deleted: the date is another one.
        let size_of = |id: &str| parts_of(id).map(|(_, size)| size);
        if size_of(id) != size_of(other_id) || size_of(id) > Some(MAX_COPIED_BYTES) {
            return false;
        }
        let read = |path: &str, id: &str| std::fs::read(self.place(path, id).ok()?).ok();
        let bytes = read(path, id);
        bytes.is_some() && bytes == read(other, other_id)
    }

    /// Brings back a result that isn't there, as it was the last time. Answers its path: another
    /// one may have taken its name.
    pub fn recover(&self, path: &str) -> Result<String> {
        let ids = self.ids_of(path);
        let id = ids
            .first()
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, path))?;
        let version = File::open(self.place(path, id)?)?;
        let (inside, name) = path
            .rsplit_once('/')
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, path))?;
        // Its folder can be gone too.
        let mut folder = String::new();
        for step in inside.split('/') {
            folder = if folder.is_empty() {
                step.to_string()
            } else {
                format!("{folder}/{step}")
            };
            files::create_folder_inside(&self.work, &folder)?;
        }
        let create = |relative: &str| {
            let target = files::place_inside(&self.work, relative)?;
            if target.symlink_metadata().is_ok() {
                return Ok(None);
            }
            clone(&version, &target)?;
            // It is a change of now.
            let file = File::options().write(true).open(&target)?;
            file.set_modified(SystemTime::now())?;
            Ok(Some(()))
        };
        Ok(files::create_numbered(inside, name, create)?.0)
    }

    fn keep(&self, path: &str, metadata: &Metadata) -> Result<()> {
        let folder = self.folder_of(path);
        let target = folder.join(id_of(metadata));
        if target.symlink_metadata().is_ok() {
            return Ok(());
        }
        files::create_private_dir(&folder)?;
        std::fs::write(folder.join(PATH_FILE), path)?;
        let source = files::resolve_inside(&self.work, path)?;
        clone(&files::without_links().read(true).open(source)?, &target)?;
        for old in self.ids_of(path).into_iter().skip(MAX_VERSIONS) {
            std::fs::remove_file(folder.join(old))?;
        }
        Ok(())
    }

    /// The ones a result had before, the last one first. Without the one it has now.
    pub fn of(&self, path: &str) -> Vec<FileVersion> {
        let now = files::resolve_inside(&self.work, path)
            .ok()
            .and_then(|path| path.metadata().ok())
            .map(|metadata| id_of(&metadata));
        let ids = self.ids_of(path).into_iter();
        ids.filter(|id| Some(id) != now.as_ref())
            .filter_map(|id| {
                let (saved_at, size) = parts_of(&id)?;
                Some(FileVersion { id, saved_at, size })
            })
            .collect()
    }

    /// Where a version is.
    pub fn place(&self, path: &str, id: &str) -> Result<PathBuf> {
        let place = self.folder_of(path).join(id);
        // Only a name of its own: not a path to somewhere else.
        if parts_of(id).is_some() && place.is_file() {
            Ok(place)
        } else {
            Err(AppError::new(ErrorCode::NotFound, id))
        }
    }

    /// Leaves a result as it was in a version. How it is now is kept, to go back to it: answers
    /// its version.
    pub fn restore(&self, path: &str, id: &str) -> Result<String> {
        let version = File::open(self.place(path, id)?)?;
        let current = files::resolve_inside(&self.work, path)?;
        let metadata = current.metadata()?;
        self.keep(path, &metadata)?;
        // First to a file of its own: nobody sees half of it.
        let part = format!("{path}.version");
        let part = files::place_inside(&self.work, &part)?;
        clone(&version, &part)?;
        let replaced = File::options()
            .write(true)
            .open(&part)
            // It is a change of now.
            .and_then(|file| file.set_modified(SystemTime::now()))
            .and_then(|()| std::fs::rename(&part, &current));
        if let Err(error) = replaced {
            let _ = std::fs::remove_file(&part);
            return Err(error.into());
        }
        Ok(id_of(&metadata))
    }

    /// The results `from` and what is in it are called `to` now, and their versions follow them.
    pub fn follow(&self, from: &str, to: &str) {
        let from = from.trim_end_matches('/');
        for (folder, path) in self.all() {
            let rest = path.strip_prefix(from);
            let Some(rest) = rest.filter(|rest| rest.is_empty() || rest.starts_with('/')) else {
                continue;
            };
            let renamed = format!("{to}{rest}");
            let target = self.folder_of(&renamed);
            // The ones of a file that was there before aren't of this one.
            let _ = std::fs::remove_dir_all(&target);
            let moved = std::fs::rename(folder, &target)
                .and_then(|()| std::fs::write(target.join(PATH_FILE), renamed));
            if let Err(error) = moved {
                tracing::warn!(%error, "Could not take the versions of a file with it");
            }
        }
    }

    /// Deletes the ones of the results that went away long ago.
    pub fn tidy(&self) {
        for (folder, path) in self.all() {
            let mark = folder.join(GONE_FILE);
            let result = if files::resolve_inside(&self.work, &path).is_ok() {
                // It came back.
                match std::fs::remove_file(mark) {
                    Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
                    _ => Ok(()),
                }
            } else {
                let gone_at = std::fs::read_to_string(&mark).ok();
                match gone_at.and_then(|moment| moment.parse::<i64>().ok()) {
                    Some(gone_at) if now_ms() - gone_at < GONE_MS => Ok(()),
                    Some(_) => std::fs::remove_dir_all(folder),
                    None => std::fs::write(mark, now_ms().to_string()),
                }
            };
            if let Err(error) = result {
                tracing::warn!(%error, "Could not tidy old versions");
            }
        }
    }

    /// Every file with versions: their folder and its path.
    fn all(&self) -> Vec<(PathBuf, String)> {
        let folders = std::fs::read_dir(&self.kept)
            .into_iter()
            .flatten()
            .flatten();
        folders
            .filter_map(|folder| {
                let path = std::fs::read_to_string(folder.path().join(PATH_FILE)).ok()?;
                Some((folder.path(), path))
            })
            .collect()
    }

    /// A path can be longer than what a name can be.
    fn folder_of(&self, path: &str) -> PathBuf {
        let hash = Sha256::digest(path.as_bytes());
        let name: String = hash
            .iter()
            .take(16)
            .map(|byte| format!("{byte:02x}"))
            .collect();
        self.kept.join(name)
    }

    /// The last one first.
    fn ids_of(&self, path: &str) -> Vec<String> {
        let entries = std::fs::read_dir(self.folder_of(path))
            .into_iter()
            .flatten()
            .flatten();
        let mut ids: Vec<_> = entries
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|id| parts_of(id).is_some())
            .collect();
        ids.sort_by_key(|id| std::cmp::Reverse(parts_of(id)));
        ids
    }
}

/// When it was written and its size: another content has another id.
fn id_of(metadata: &Metadata) -> String {
    let saved_at = files::milliseconds(metadata.modified());
    format!("{saved_at}-{}", metadata.len())
}

fn parts_of(id: &str) -> Option<(i64, u64)> {
    let (saved_at, size) = id.split_once('-')?;
    Some((saved_at.parse().ok()?, size.parse().ok()?))
}

/// Copies an open file to `target`, which can't exist.
fn clone(source: &File, target: &Path) -> Result<()> {
    let Err(error) = system::clone_file(source, target) else {
        return Ok(());
    };
    let metadata = source.metadata()?;
    if error.kind() == ErrorKind::AlreadyExists || metadata.len() > MAX_COPIED_BYTES {
        return Err(error.into());
    }
    let mut copy = files::without_links()
        .write(true)
        .create_new(true)
        .open(target)?;
    std::io::copy(&mut &*source, &mut copy)?;
    copy.set_modified(metadata.modified()?)?;
    Ok(())
}
