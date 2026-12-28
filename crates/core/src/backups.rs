//! A copy of the database for each day. If it can't be read anymore, the last one that works takes
//! its place: the person loses a day of chats, not all of them.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rusqlite::{Connection as Db, OpenFlags};

use crate::core::Core;
use crate::error::{AppError, ErrorCode, Result};
use crate::files::{self, Paths};
use crate::store::{Store, now_ms};

const MAX_COPIES: usize = 5;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// The app can stay open for days.
const CHECK_INTERVAL: Duration = Duration::from_secs(60 * 60);
/// Not while the app starts.
const FIRST_CHECK: Duration = Duration::from_secs(20);
const EXTENSION: &str = "sqlite";
/// Before the moment, in the name of the folder of one that couldn't be read.
const DAMAGED: &str = "damaged-";
const DAMAGED_MS: i64 = 30 * DAY_MS;

/// Makes the copy of each day while the app is open.
pub async fn keep_daily(core: Arc<Core>) {
    tokio::time::sleep(FIRST_CHECK).await;
    loop {
        let paths = core.paths.clone();
        let copied = tokio::task::spawn_blocking(move || copy_today(&paths)).await;
        match copied {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!(%error, "Could not copy the database"),
            Err(error) => tracing::warn!(%error, "Could not copy the database"),
        }
        tokio::time::sleep(CHECK_INTERVAL).await;
    }
}

fn copy_today(paths: &Paths) -> Result<()> {
    let folder = paths.backups()?;
    forget_damaged(&folder);
    if today(&folder).exists() {
        return Ok(());
    }
    copy(paths, &folder, MAX_COPIES)
}

/// Makes the copy of today again, and deletes the ones of before: they still have what the person
/// deleted for good.
pub fn renew(paths: &Paths) -> Result<()> {
    copy(paths, &paths.backups()?, 1)
}

/// Copies the database and leaves the last `kept` copies.
fn copy(paths: &Paths, folder: &Path, kept: usize) -> Result<()> {
    static COPYING: Mutex<()> = Mutex::new(());
    let _copying = COPYING.lock().unwrap_or_else(PoisonError::into_inner);
    // First with another name: half of a copy isn't one.
    let part = folder.join("part");
    let _ = std::fs::remove_file(&part);
    // A connection of its own, so nobody waits for it.
    let db = Db::open_with_flags(paths.database(), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.execute("VACUUM INTO ?", [part.to_string_lossy()])?;
    std::fs::rename(&part, today(folder))?;
    for (_, old) in copies(folder).into_iter().skip(kept) {
        std::fs::remove_file(old)?;
    }
    Ok(())
}

fn today(folder: &Path) -> PathBuf {
    folder.join(format!("{}.{EXTENSION}", now_ms() / DAY_MS))
}

/// Deletes the databases that couldn't be read, a month later.
fn forget_damaged(folder: &Path) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let moment = name.to_str().and_then(|name| name.strip_prefix(DAMAGED));
        let moment = moment.and_then(|moment| moment.parse::<i64>().ok());
        if moment.is_some_and(|moment| now_ms() - moment > DAMAGED_MS)
            && let Err(error) = std::fs::remove_dir_all(entry.path())
        {
            tracing::warn!(%error, "Could not delete an old damaged database");
        }
    }
}

/// Whether there is no database, or only an empty file, where there was one before.
pub fn is_lost(paths: &Paths) -> Result<bool> {
    let size = paths.database().metadata().map_or(0, |file| file.len());
    Ok(size == 0 && !copies(&paths.backups()?).is_empty())
}

/// The copies and the day of each one, the last one first.
fn copies(folder: &Path) -> Vec<(i64, PathBuf)> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut copies: Vec<_> = entries
        .filter_map(|entry| {
            let path = entry.path();
            let is_copy = path.extension().is_some_and(|name| name == EXTENSION);
            let day = path.file_stem()?.to_str()?.parse().ok()?;
            is_copy.then_some((day, path))
        })
        .collect();
    copies.sort_by_key(|(day, _)| std::cmp::Reverse(*day));
    copies
}

/// Puts the last copy that works in the place of a database that can't be read, which is kept
/// apart. Answers it with the moment of the copy.
pub fn recover(paths: &Paths) -> Result<(Store, i64)> {
    let database = paths.database();
    let folder = paths.backups()?;
    let damaged = folder.join(format!("{DAMAGED}{}", now_ms()));
    let parts = ["", "-wal", "-shm"].map(|end| {
        let mut path = database.clone().into_os_string();
        path.push(end);
        PathBuf::from(path)
    });
    let carry = |to: &dyn Fn(&Path) -> (PathBuf, PathBuf)| {
        for part in &parts {
            let (from, to) = to(part);
            if from.exists() {
                std::fs::rename(from, to)?;
            }
        }
        Ok::<_, AppError>(())
    };
    let apart = |part: &Path| damaged.join(part.file_name().unwrap_or_default());
    files::create_private_dir(&damaged)?;
    carry(&|part| (part.to_path_buf(), apart(part)))?;
    for (_, copy) in copies(&folder) {
        let made_at = files::milliseconds(copy.metadata().and_then(|copy| copy.modified()));
        let opened = std::fs::copy(&copy, &database)
            .map_err(AppError::from)
            .and_then(|_| Store::open(&database));
        match opened {
            Ok(store) => return Ok((store, made_at)),
            Err(error) => {
                tracing::warn!(%error, "A copy of the database doesn't work either");
                for part in &parts {
                    let _ = std::fs::remove_file(part);
                }
            }
        }
    }
    // An empty one in its place would look as if everything was lost.
    carry(&|part| (apart(part), part.to_path_buf()))?;
    let _ = std::fs::remove_dir(&damaged);
    Err(AppError::new(ErrorCode::DatabaseDamaged, "no copy works"))
}
