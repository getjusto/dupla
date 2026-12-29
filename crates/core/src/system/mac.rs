//! See `mod.rs`.

use std::ffi::{CString, OsStr};
use std::fs::{File, Metadata, OpenOptions};
use std::io::{Error, ErrorKind, Result as IoResult};
use std::os::fd::AsRawFd as _;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::{
    DirBuilderExt as _, MetadataExt as _, OpenOptionsExt as _, PermissionsExt as _,
};
use std::path::{Path, PathBuf};

use tokio::process::{Child, Command};

use super::{NewPicture, PictureFormat};
use crate::agents::process;
use crate::error::{AppError, ErrorCode, Result};
use crate::store::now_ms;

/// Between the folders of a `PATH`.
pub const LIST_SEPARATOR: &str = ":";
/// What every program needs of the environment.
pub const BASIC_VARIABLES: &[&str] = &["HOME", "USER", "LOGNAME", "SHELL", "LANG", "TZ"];
/// Where programs read which folder is for what only lasts a moment.
pub const TEMPORARY_VARIABLES: &[&str] = &["TMPDIR"];
/// A file with nothing.
pub const NO_FILE: &str = "/dev/null";

const PICTURE_TOOL: &str = "/usr/bin/sips";
/// It comes with the Mac, and reads Word, RTF and OpenDocument.
const TEXT_TOOL: &str = "/usr/bin/textutil";

/// Where the system keeps its own programs.
pub fn system_folders() -> Vec<PathBuf> {
    ["/usr/bin", "/bin", "/usr/sbin", "/sbin"]
        .map(PathBuf::from)
        .to_vec()
}

/// Whether a command of the terminal is one of the system.
pub fn is_own_program(command: &str) -> bool {
    system_folders()
        .iter()
        .any(|folder| folder.join(command).exists())
}

pub fn create_private_dir(path: &Path) -> IoResult<()> {
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
}

pub fn make_executable(path: &Path) -> IoResult<()> {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
}

/// An empty file to write, readable only by the person.
pub fn open_private(path: &Path) -> IoResult<File> {
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
}

/// Where `path` really is, without its links.
pub fn real_path(path: impl AsRef<Path>) -> IoResult<PathBuf> {
    path.as_ref().canonicalize()
}

/// `text`, which isn't empty, as the name of a file. Here any one is.
pub fn as_name(text: &str) -> String {
    text.to_string()
}

/// Whether a file with this name is only that file.
pub fn can_be_name(_: &str) -> bool {
    true
}

/// Opens only a path without links. The assistant can change the folder at any moment: once a
/// path is checked, opening it can't lead anywhere else.
pub fn without_links() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.custom_flags(libc::O_NOFOLLOW_ANY | libc::O_NONBLOCK);
    options
}

/// Copies what an open file has to another one. With its marks: the one of what came from the
/// internet makes the Mac ask before running it.
pub fn copy_with_marks(source: &File, target: &File) -> IoResult<()> {
    let what = libc::COPYFILE_DATA | libc::COPYFILE_XATTR;
    // SAFETY: both files are open until it answers.
    let answer = unsafe {
        libc::fcopyfile(
            source.as_raw_fd(),
            target.as_raw_fd(),
            std::ptr::null_mut(),
            what,
        )
    };
    done(answer)
}

/// Copies an open file to `target`, which can't exist, without taking space until one of the two
/// changes. Fails on a disk that can't.
pub fn clone_file(source: &File, target: &Path) -> IoResult<()> {
    let name = CString::new(target.as_os_str().as_bytes())?;
    // SAFETY: the file is open and the name ends in zero, both until it answers.
    done(unsafe { libc::fclonefileat(source.as_raw_fd(), libc::AT_FDCWD, name.as_ptr(), 0) })
}

/// Fails if `target` exists. The one of the standard library would replace it, and the
/// assistant can have just written it.
pub fn move_new(source: &Path, target: &Path) -> IoResult<()> {
    let [source, target] = [source, target].map(|path| CString::new(path.as_os_str().as_bytes()));
    let (source, target) = (source?, target?);
    // SAFETY: both are texts that end in zero and live until it answers.
    done(unsafe { libc::renamex_np(source.as_ptr(), target.as_ptr(), libc::RENAME_EXCL) })
}

/// When a file got where it is, in milliseconds: one that is moved keeps its date.
pub fn arrived_at(_: &Path, metadata: &Metadata) -> i64 {
    metadata.ctime() * 1000 + metadata.ctime_nsec() / 1_000_000
}

/// Whether two paths are the same thing for the disk. Not if one of them doesn't exist.
pub fn is_same_file(one: &Path, other: &Path) -> bool {
    let id_of = |path: &Path| {
        path.symlink_metadata()
            .ok()
            .map(|known| (known.dev(), known.ino()))
    };
    id_of(one).is_some() && id_of(one) == id_of(other)
}

/// Marks a file as something of the internet, as browsers do: the Mac asks before running it.
pub fn mark_as_downloaded(file: &Path) -> IoResult<()> {
    const BROWSER_DOWNLOAD: &str = "0083";
    let seconds = now_ms() / 1000;
    let mark = format!("{BROWSER_DOWNLOAD};{seconds:x};Dupla;");
    let file = CString::new(file.as_os_str().as_bytes())?;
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
    done(answer)
}

fn done(answer: libc::c_int) -> IoResult<()> {
    if answer == 0 {
        Ok(())
    } else {
        Err(Error::last_os_error())
    }
}

/// Makes `link` lead to `target`, which may not exist yet.
pub fn link_file(target: &Path, link: &Path) -> IoResult<()> {
    if std::fs::read_link(link).is_ok_and(|current| current == target) {
        return Ok(());
    }
    // In one step: a program that is running may be about to read it.
    let temporary = link.with_extension("link");
    match std::fs::remove_file(&temporary) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    std::os::unix::fs::symlink(target, &temporary)?;
    std::fs::rename(&temporary, link)
}

/// Writes in `folder` a program that stands in for the browser: it only leaves the address it is
/// given in `page`.
pub fn write_browser(folder: &Path, page: &str) -> IoResult<PathBuf> {
    let program = folder.join("browser");
    let script = format!(
        "#!/bin/sh\ncd \"$(dirname \"$0\")\" && printf '%s' \"$1\" > {page}.new && mv {page}.new {page}\n"
    );
    std::fs::write(&program, script)?;
    make_executable(&program)?;
    Ok(program)
}

/// Only another system opens a window for a program that writes text.
pub fn without_window(command: &mut Command) -> &mut Command {
    command
}

/// The process group of a program, which ends with it when this is dropped.
#[derive(Debug)]
pub struct ProcessGroup(Option<i32>);

impl ProcessGroup {
    /// Makes what `command` starts a group of its own.
    pub fn prepare(command: &mut Command) {
        command.process_group(0);
    }

    /// The group of a child that [`ProcessGroup::prepare`] prepared.
    pub fn of(child: &Child) -> Self {
        Self(child.id().and_then(|id| i32::try_from(id).ok()))
    }

    fn signal(&self, signal: libc::c_int) {
        if let Some(group) = self.0 {
            // SAFETY: `killpg` only takes integers. The group is the one of `prepare`.
            unsafe { libc::killpg(group, signal) };
        }
    }

    /// Asks it to stop, as Ctrl+C does.
    pub fn interrupt(&self) {
        self.signal(libc::SIGINT);
    }

    pub fn kill(&mut self) {
        self.signal(libc::SIGKILL);
        self.0 = None;
    }

    /// Leaves alone what the program left running when it ended.
    pub fn release(&mut self) {
        self.0 = None;
    }
}

impl Drop for ProcessGroup {
    fn drop(&mut self) {
        self.kill();
    }
}

fn picture_command() -> Command {
    process::clean_command(PICTURE_TOOL, OsStr::new("/usr/bin:/bin"))
}

/// Writes the picture of `source` in `target`.
pub async fn make_picture(source: &Path, target: &Path, new: NewPicture) -> Result<()> {
    let mut command = picture_command();
    match new.format {
        PictureFormat::Jpeg(quality) => command
            .args(["-s", "format", "jpeg", "-s", "formatOptions"])
            .arg(quality.to_string()),
        PictureFormat::Png => command.args(["-s", "format", "png"]),
    };
    if let Some(side) = new.longest_side {
        command.arg("-Z").arg(side.to_string());
    }
    command.arg(source).arg("--out").arg(target);
    process::run(command).await.map(drop)
}

/// The longest side of a picture, in pixels.
pub async fn longest_side(picture: &Path) -> Option<u32> {
    let mut command = picture_command();
    command
        .args(["-g", "pixelWidth", "-g", "pixelHeight"])
        .arg(picture);
    let printed = process::run(command).await.ok()?;
    let sides = printed
        .lines()
        .filter_map(|line| line.rsplit_once(": ")?.1.trim().parse().ok());
    sides.max()
}

/// A text document as a page.
pub async fn text_document_page(document: &Path) -> Result<String> {
    let mut command = process::clean_command(TEXT_TOOL, OsStr::new("/usr/bin:/bin"));
    // Without what it names on the internet.
    command
        .args(["-convert", "html", "-noload", "-stdout"])
        .arg(document);
    let output = command.kill_on_drop(true).output().await?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err(AppError::new(ErrorCode::NotFound, "not a text document"));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
