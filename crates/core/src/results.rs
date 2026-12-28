//! What the person does with the results of a workspace: the same as in Finder, only in `out`.

use std::ffi::CString;
use std::io::{Error, ErrorKind, Write as _};
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::core::Host;
use crate::error::{AppError, ErrorCode, Result};
use crate::files::{self, ATTACHMENTS_FOLDER, DOWNLOADS_FOLDER, RESULTS_FOLDER};
use crate::store::{new_id, now_ms};

/// The deletions that can be undone. The last ones: the interface only offers the last.
const MAX_KEPT_DELETIONS: usize = 20;

/// Something in the Trash, and the path it had in its workspace.
#[derive(Debug, Clone)]
struct Deleted {
    place: PathBuf,
    path: String,
}

#[derive(Debug)]
struct Deletion {
    id: String,
    folder: PathBuf,
    files: Vec<Deleted>,
}

/// What was deleted since the app started.
#[derive(Debug, Default)]
pub struct Deletions(Mutex<Vec<Deletion>>);

impl Deletions {
    /// Puts files and folders of `folder` in the Trash. Answers how to undo it.
    pub fn delete(&self, host: &dyn Host, folder: &Path, paths: &[String]) -> Result<String> {
        let mut files = Vec::new();
        for path in paths {
            check(path)?;
            let place = host.trash(&files::resolve_inside(folder, path)?)?;
            files.push(Deleted {
                place,
                path: path.trim_end_matches('/').to_string(),
            });
        }
        let deletion = Deletion {
            id: new_id(),
            folder: folder.to_path_buf(),
            files,
        };
        let id = deletion.id.clone();
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.push(deletion);
        let old = kept.len().saturating_sub(MAX_KEPT_DELETIONS);
        kept.drain(..old);
        Ok(id)
    }

    /// Brings back what a deletion put in the Trash.
    pub fn undo(&self, id: &str) -> Result<()> {
        let deletion = {
            let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let position = kept.iter().position(|deletion| deletion.id == id);
            let position = position.ok_or_else(|| AppError::new(ErrorCode::NotFound, id))?;
            kept.remove(position)
        };
        let Deletion { folder, files, .. } = deletion;
        for Deleted { place, path } in files {
            let (inside, name) = path.rsplit_once('/').unwrap_or((RESULTS_FOLDER, &path));
            // The assistant can have deleted its folder meanwhile.
            let inside = match files::resolve_inside(&folder, inside) {
                Ok(_) => inside,
                Err(_) => RESULTS_FOLDER,
            };
            put(&folder, &place, inside, name)?;
        }
        Ok(())
    }
}

/// Creates a folder in `inside`. Answers its path.
pub fn create_folder(folder: &Path, inside: &str, name: &str) -> Result<String> {
    check_folder(inside)?;
    let name = files::visible_name(name).ok_or_else(|| not_a_name(name))?;
    let create = |relative: &str| files::create_folder_inside(folder, relative);
    Ok(files::create_numbered(inside, &name, create)?.0)
}

/// Moves files and folders to `inside`, another folder of the results. One that has the name of
/// something there gets a number.
pub fn move_to(folder: &Path, paths: &[String], inside: &str) -> Result<Vec<String>> {
    check_folder(inside)?;
    paths
        .iter()
        .map(|path| {
            check(path)?;
            let source = files::resolve_inside(folder, path)?;
            let name = path.trim_end_matches('/').rsplit('/').next();
            let name = name.unwrap_or_default();
            if files::resolve_inside(folder, inside)?.starts_with(&source) {
                return Err(AppError::new(ErrorCode::NotFound, "a folder inside itself"));
            }
            put(folder, &source, inside, name)
        })
        .collect()
}

/// Copies files the person sent to `inside`, a folder of the results. The message that names them
/// still has its own.
pub fn keep(folder: &Path, paths: &[String], inside: &str) -> Result<Vec<String>> {
    check_folder(inside)?;
    paths
        .iter()
        .map(|path| {
            if !Path::new(path).starts_with(ATTACHMENTS_FOLDER) {
                return Err(AppError::new(ErrorCode::NotFound, path));
            }
            let source = files::resolve_inside(folder, path)?;
            let mut source = files::without_links().read(true).open(source)?;
            if !source.metadata()?.is_file() {
                return Err(AppError::new(ErrorCode::NotFound, path));
            }
            let name = path.rsplit('/').next().unwrap_or_default();
            let create = |relative: &str| files::create_inside(folder, relative);
            let (kept, mut file) = files::create_numbered(inside, name, create)?;
            std::io::copy(&mut source, &mut file)?;
            Ok(kept)
        })
        .collect()
}

/// Writes a new file in the first folder of the results. Answers its path.
pub fn write(folder: &Path, name: &str, bytes: &[u8]) -> Result<String> {
    files::prepare_workspace(folder)?;
    let name = files::visible_name(name).ok_or_else(|| not_a_name(name))?;
    let create = |relative: &str| files::create_inside(folder, relative);
    let (path, mut file) = files::create_numbered(RESULTS_FOLDER, &name, create)?;
    file.write_all(bytes)?;
    Ok(path)
}

/// Moves a file that the app made to the first folder of the results. Answers its path.
pub fn bring_made(folder: &Path, file: &Path, name: &str) -> Result<String> {
    files::prepare_workspace(folder)?;
    let name = files::visible_name(name).ok_or_else(|| not_a_name(name))?;
    put(folder, file, RESULTS_FOLDER, &name)
}

/// Moves a file that was downloaded to the results. Answers its path.
pub fn bring_download(folder: &Path, file: &Path, name: &str) -> Result<String> {
    quarantine(file)?;
    files::prepare_workspace(folder)?;
    files::create_folder_inside(folder, DOWNLOADS_FOLDER)?;
    let name = files::visible_name(name).unwrap_or_else(|| "archivo".to_string());
    put(folder, file, DOWNLOADS_FOLDER, &name)
}

/// Marks a file as something of the internet, as browsers do: the Mac asks before running it.
fn quarantine(file: &Path) -> Result<()> {
    const BROWSER_DOWNLOAD: &str = "0083";
    let seconds = now_ms() / 1000;
    let mark = format!("{BROWSER_DOWNLOAD};{seconds:x};Dupla;");
    let file = CString::new(file.as_os_str().as_bytes()).map_err(AppError::internal)?;
    // SAFETY: both names end in zero, and the length is the one of the mark.
    let answer = unsafe {
        libc::setxattr(
            file.as_ptr(),
            c"com.apple.quarantine".as_ptr(),
            mark.as_ptr().cast(),
            mark.len(),
            0,
            libc::XATTR_NOFOLLOW,
        )
    };
    if answer == 0 {
        Ok(())
    } else {
        Err(Error::last_os_error().into())
    }
}

/// Gives another name to a file or a folder, where it is. Answers its new path.
pub fn rename(folder: &Path, path: &str, name: &str) -> Result<String> {
    check(path)?;
    let path = path.trim_end_matches('/');
    let name = files::visible_name(name).ok_or_else(|| not_a_name(name))?;
    let (inside, _) = path.rsplit_once('/').ok_or_else(|| not_a_name(path))?;
    let renamed = format!("{inside}/{name}");
    let source = files::resolve_inside(folder, path)?;
    let target = files::place_inside(folder, &renamed)?;
    let id_of = |path: &Path| {
        path.symlink_metadata()
            .ok()
            .map(|known| (known.dev(), known.ino()))
    };
    // Only the capitals change: for the disk it is the same name.
    if id_of(&target).is_some() && id_of(&target) == id_of(&source) {
        std::fs::rename(source, target)?;
        return Ok(renamed);
    }
    match rename_new(&source, &target) {
        Ok(()) => Ok(renamed),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            Err(AppError::new(ErrorCode::NameTaken, name))
        }
        Err(error) => Err(error.into()),
    }
}

/// Moves `source` to `inside`, with a number if there is something with its `name`.
fn put(folder: &Path, source: &Path, inside: &str, name: &str) -> Result<String> {
    let place = |relative: &str| match rename_new(source, &files::place_inside(folder, relative)?) {
        Ok(()) => Ok(Some(())),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(None),
        Err(error) => Err(error.into()),
    };
    Ok(files::create_numbered(inside, name, place)?.0)
}

/// Fails if `target` exists. The one of the standard library would replace it, and the
/// assistant can have just written it.
fn rename_new(source: &Path, target: &Path) -> std::io::Result<()> {
    let [source, target] = [source, target].map(|path| CString::new(path.as_os_str().as_bytes()));
    let (source, target) = (source?, target?);
    // SAFETY: both are texts that end in zero and live until it answers.
    let answer = unsafe { libc::renamex_np(source.as_ptr(), target.as_ptr(), libc::RENAME_EXCL) };
    if answer == 0 {
        Ok(())
    } else {
        Err(Error::last_os_error())
    }
}

/// The person can only change what the app shows them: here `relative` is one of the results.
fn check(relative: &str) -> Result<()> {
    check_folder(relative)?;
    if Path::new(relative).components().count() > 1 {
        Ok(())
    } else {
        Err(AppError::new(ErrorCode::NotFound, relative))
    }
}

/// The folder of all of them is also a place for things.
fn check_folder(relative: &str) -> Result<()> {
    if Path::new(relative).starts_with(RESULTS_FOLDER) {
        Ok(())
    } else {
        Err(AppError::new(ErrorCode::NotFound, relative))
    }
}

fn not_a_name(name: &str) -> AppError {
    AppError::new(ErrorCode::NotFound, format!("not a name: {name}"))
}
