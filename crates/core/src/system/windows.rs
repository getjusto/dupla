//! See `mod.rs`.

use std::fs::{File, Metadata, OpenOptions};
use std::io::{Error, ErrorKind, Result as IoResult};
use std::os::windows::ffi::OsStrExt as _;
use std::os::windows::fs::{FileTypeExt as _, OpenOptionsExt as _};
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::Duration;

use tokio::process::{Child, Command};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    FILE_BASIC_INFO, FILE_FLAG_OPEN_REPARSE_POINT, FILE_NAME_NORMALIZED, FileBasicInfo,
    GetFileInformationByHandleEx, GetFinalPathNameByHandleW, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject,
};
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, OpenThread, ResumeThread, THREAD_SUSPEND_RESUME,
};
use windows::core::PCWSTR;

use super::NewPicture;
use crate::error::{AppError, ErrorCode, Result};

#[path = "windows_pictures.rs"]
mod pictures;
#[path = "windows_word.rs"]
mod word;

/// Between the folders of a `PATH`.
pub const LIST_SEPARATOR: &str = ";";
/// What every program needs of the environment. Without some of them Windows itself fails: it
/// can't find its own libraries, or open a connection.
pub const BASIC_VARIABLES: &[&str] = &[
    "SystemRoot",
    "SystemDrive",
    "windir",
    "ComSpec",
    "PATHEXT",
    "OS",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "USERPROFILE",
    "USERNAME",
    "USERDOMAIN",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "ProgramData",
    "ALLUSERSPROFILE",
    "PUBLIC",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "ProgramW6432",
    "CommonProgramFiles",
    "CommonProgramFiles(x86)",
    "PSModulePath",
    "TEMP",
    "TMP",
];
/// Where programs read which folder is for what only lasts a moment.
pub const TEMPORARY_VARIABLES: &[&str] = &["TEMP", "TMP"];
/// A file with nothing.
pub const NO_FILE: &str = "NUL";

/// Where Windows is.
fn system_root() -> PathBuf {
    std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
}

/// Where the system keeps its own programs. The first one has most of them.
pub fn system_folders() -> Vec<PathBuf> {
    let root = system_root();
    vec![
        root.join("System32"),
        root.clone(),
        root.join(r"System32\Wbem"),
        root.join(r"System32\WindowsPowerShell\v1.0"),
        root.join(r"System32\OpenSSH"),
    ]
}

/// Whether a command of the terminal is one of the system. PowerShell also has its own names for
/// the most common ones, before looking for a program.
pub fn is_own_program(command: &str) -> bool {
    const OF_THE_SHELL: [&str; 24] = [
        "cat", "cd", "clear", "copy", "cp", "curl", "del", "dir", "echo", "exit", "kill", "ls",
        "man", "md", "mkdir", "move", "mv", "ps", "pwd", "rm", "set", "sort", "start", "type",
    ];
    let command = command.to_ascii_lowercase();
    OF_THE_SHELL.contains(&command.as_str())
        || system_folders().iter().any(|folder| {
            ["exe", "com", "cmd", "bat"]
                .iter()
                .any(|kind| folder.join(format!("{command}.{kind}")).exists())
        })
}

/// A program of the app that comes beside it.
pub fn helper(name: &str) -> IoResult<PathBuf> {
    let app = std::env::current_exe()?;
    let helper = app.with_file_name(name);
    if helper.is_file() {
        Ok(helper)
    } else {
        Err(Error::new(
            ErrorKind::NotFound,
            format!("{name} isn't beside the app"),
        ))
    }
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// The person's own folder is already closed to others, and everything of the app is inside.
pub fn create_private_dir(path: &Path) -> IoResult<()> {
    std::fs::create_dir_all(path)
}

/// An empty file to write, readable only by the person.
pub fn open_private(path: &Path) -> IoResult<File> {
    File::create(path)
}

/// Where `path` really is, without its links, and written as people do: `C:\…` and not `\\?\C:\…`,
/// which many programs don't take.
pub fn real_path(path: impl AsRef<Path>) -> IoResult<PathBuf> {
    path.as_ref().canonicalize().map(plain)
}

fn plain(path: PathBuf) -> PathBuf {
    let mut parts = path.components();
    let start = match parts.next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::VerbatimDisk(letter) => format!(r"{}:\", char::from(letter)),
            Prefix::VerbatimUNC(server, share) => format!(
                r"\\{}\{}\",
                server.to_string_lossy(),
                share.to_string_lossy()
            ),
            _ => return path,
        },
        _ => return path,
    };
    // The root is in what was written.
    parts.next();
    Path::new(&start).join(parts.as_path())
}

/// Names that Windows keeps for its devices, with any extension.
const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];

fn is_device(name: &str) -> bool {
    let name = name.split('.').next().unwrap_or_default().trim_end();
    let name = name.to_ascii_lowercase();
    let is_numbered = ["com", "lpt"].iter().any(|device| {
        name.strip_prefix(device)
            .is_some_and(|number| number.chars().count() == 1 && !number.starts_with('0'))
    });
    is_numbered || DEVICES.contains(&name.as_str())
}

/// `text`, which isn't empty, as the name of a file.
pub fn as_name(text: &str) -> String {
    let is_refused = |c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c);
    let name: String = text
        .chars()
        .map(|c| if is_refused(c) { '-' } else { c })
        .collect();
    // Windows forgets them, and it would be another name.
    let name = name.trim_end_matches([' ', '.']);
    if name.is_empty() || is_device(name) {
        format!("_{name}")
    } else {
        name.to_string()
    }
}

/// Whether a file with this name is only that file: with `:` it could be something hidden in
/// another one, or a disk.
pub fn can_be_name(name: &str) -> bool {
    as_name(name) == name
}

/// Opens only a path without links. The assistant can change the folder at any moment: once a
/// path is checked, opening it can't lead anywhere else.
#[derive(Debug, Default)]
pub struct WithoutLinks {
    read: bool,
    write: bool,
    append: bool,
    create: bool,
    create_new: bool,
    truncate: bool,
}

pub fn without_links() -> WithoutLinks {
    WithoutLinks::default()
}

impl WithoutLinks {
    pub fn read(&mut self, is_wanted: bool) -> &mut Self {
        self.read = is_wanted;
        self
    }

    pub fn write(&mut self, is_wanted: bool) -> &mut Self {
        self.write = is_wanted;
        self
    }

    pub fn append(&mut self, is_wanted: bool) -> &mut Self {
        self.append = is_wanted;
        self
    }

    pub fn create(&mut self, is_wanted: bool) -> &mut Self {
        self.create = is_wanted;
        self
    }

    pub fn create_new(&mut self, is_wanted: bool) -> &mut Self {
        self.create_new = is_wanted;
        self
    }

    pub fn truncate(&mut self, is_wanted: bool) -> &mut Self {
        self.truncate = is_wanted;
        self
    }

    /// Windows only refuses a link in the last part of a path. The rest is compared with where
    /// the file that was opened really is, before anything of it is touched.
    pub fn open(&self, path: impl AsRef<Path>) -> IoResult<File> {
        let path = path.as_ref();
        let file = OpenOptions::new()
            .read(self.read)
            .write(self.write)
            .append(self.append)
            .create(self.create)
            .create_new(self.create_new)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(path)?;
        let kind = file.metadata()?.file_type();
        let is_link = kind.is_symlink() || kind.is_symlink_file() || kind.is_symlink_dir();
        let asked = path.to_string_lossy().replace('/', r"\").to_lowercase();
        let is_there = |real: PathBuf| real.to_string_lossy().to_lowercase() == asked;
        if is_link || !is_there(path_of(&file)?) {
            let detail = "the path has a link";
            return Err(Error::new(ErrorKind::PermissionDenied, detail));
        }
        if self.truncate && !self.create_new {
            file.set_len(0)?;
        }
        Ok(file)
    }
}

/// Where an open file is.
fn path_of(file: &File) -> IoResult<PathBuf> {
    let mut path = vec![0_u16; 1024];
    loop {
        let handle = HANDLE(file.as_raw_handle());
        // SAFETY: the file is open, and the function writes up to the length of the slice.
        let length = unsafe { GetFinalPathNameByHandleW(handle, &mut path, FILE_NAME_NORMALIZED) };
        let length = length as usize;
        if length == 0 {
            return Err(Error::last_os_error());
        }
        if length < path.len() {
            let path = String::from_utf16_lossy(&path[..length]);
            return Ok(plain(PathBuf::from(path)));
        }
        path.resize(length + 1, 0);
    }
}

/// Of a file: what tells where it came from.
fn mark_of(path: &Path) -> PathBuf {
    let mut mark = path.as_os_str().to_owned();
    mark.push(":Zone.Identifier");
    PathBuf::from(mark)
}

/// Copies what an open file has to another one. With its mark: the one of what came from the
/// internet makes Windows ask before running it.
pub fn copy_with_marks(source: &File, target: &File) -> IoResult<()> {
    std::io::copy(&mut &*source, &mut &*target)?;
    match std::fs::read(mark_of(&path_of(source)?)) {
        Ok(mark) => std::fs::write(mark_of(&path_of(target)?), mark),
        // It has none, or it is on a disk without them.
        Err(_) => Ok(()),
    }
}

/// Copies an open file without taking space. The disks of Windows can't, except a few.
pub fn clone_file(_: &File, _: &Path) -> IoResult<()> {
    Err(ErrorKind::Unsupported.into())
}

/// Fails if `target` exists. The one of the standard library would replace it, and the
/// assistant can have just written it.
pub fn move_new(source: &Path, target: &Path) -> IoResult<()> {
    let (from, to) = (wide(source), wide(target));
    // SAFETY: both are texts that end in zero and live until it answers.
    let moved = unsafe {
        MoveFileExW(
            PCWSTR(from.as_ptr()),
            PCWSTR(to.as_ptr()),
            MOVEFILE_WRITE_THROUGH,
        )
    };
    moved.map_err(Error::from)?;
    // What is moved keeps who can read it: in its new place, it is who can read the rest.
    if let Err(error) = crate::enclosure::inherit_access(target) {
        tracing::warn!(%error, "The program of a project can't read a file that was moved");
    }
    Ok(())
}

/// When a file got where it is, in milliseconds: one that is moved keeps its date.
pub fn arrived_at(path: &Path, _: &Metadata) -> i64 {
    /// From 1601, where Windows starts to count, to 1970, in units of 100 nanoseconds.
    const TO_1970: i64 = 116_444_736_000_000_000;
    let changed = || -> IoResult<i64> {
        let file = without_links().read(true).open(path)?;
        let mut information = FILE_BASIC_INFO::default();
        // SAFETY: the file is open, and the size is the one of the structure.
        unsafe {
            GetFileInformationByHandleEx(
                HANDLE(file.as_raw_handle()),
                FileBasicInfo,
                (&raw mut information).cast(),
                size_of::<FILE_BASIC_INFO>() as u32,
            )
        }?;
        Ok((information.ChangeTime - TO_1970) / 10_000)
    };
    changed().unwrap_or(0)
}

/// Whether two paths are the same thing for the disk. Not if one of them doesn't exist.
pub fn is_same_file(one: &Path, other: &Path) -> bool {
    // It answers the name as it is on the disk, with its capitals.
    matches!((real_path(one), real_path(other)), (Ok(one), Ok(other)) if one == other)
}

/// Marks a file as something of the internet, as browsers do: Windows asks before running it,
/// and Office opens it only to read.
pub fn mark_as_downloaded(file: &Path) -> IoResult<()> {
    match std::fs::write(mark_of(file), "[ZoneTransfer]\r\nZoneId=3\r\n") {
        // A disk of another kind, such as a USB one, can't keep it.
        Err(error) if error.kind() == ErrorKind::InvalidFilename => Ok(()),
        written => written,
    }
}

/// Makes `link` lead to `target`, which may not exist yet.
///
/// Windows only lets an administrator make one, or a person who turned on its mode for
/// developers.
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
    std::os::windows::fs::symlink_file(target, &temporary)?;
    std::fs::rename(&temporary, link)
}

/// Writes in `folder` a program that stands in for the browser: it only leaves the address it is
/// given in `page`.
pub fn write_browser(folder: &Path, page: &str) -> IoResult<PathBuf> {
    let program = folder.join("browser.exe");
    std::fs::copy(helper(LAUNCHER)?, &program)?;
    let settings = serde_json::json!({"savesAddressIn": folder.join(page)});
    std::fs::write(folder.join("browser.json"), settings.to_string())?;
    Ok(program)
}

/// The launcher of the programs of the projects (`crates/launcher`).
pub const LAUNCHER: &str = "dupla-launcher.exe";

/// Without this, a black window appears for each program that writes text.
pub fn without_window(command: &mut Command) -> &mut Command {
    command.creation_flags(CREATE_NO_WINDOW.0)
}

/// A program with everything it starts, which ends with it when this is dropped.
#[derive(Debug)]
pub struct ProcessGroup(Option<OwnedHandle>);

impl ProcessGroup {
    /// Makes what `command` starts wait, until it is in its group.
    pub fn prepare(command: &mut Command) {
        command.creation_flags(CREATE_NO_WINDOW.0 | CREATE_SUSPENDED.0);
    }

    /// The group of a child that [`ProcessGroup::prepare`] prepared, which starts now.
    pub fn of(child: &Child) -> Self {
        let group = child.raw_handle().and_then(|process| {
            new_group(HANDLE(process))
                .inspect_err(|error| tracing::warn!(%error, "A program has no group"))
                .ok()
        });
        if let Some(id) = child.id()
            && let Err(error) = resume(id)
        {
            tracing::error!(%error, "A program could not start");
        }
        Self(group)
    }

    /// Windows has no way to ask it. Who runs a program that can stop well asks it in its own
    /// way first.
    pub fn interrupt(&self) {}

    pub fn kill(&mut self) {
        if let Some(group) = self.0.take() {
            // SAFETY: the group is open.
            if let Err(error) = unsafe { TerminateJobObject(HANDLE(group.as_raw_handle()), 1) } {
                tracing::warn!(%error, "A program could not be ended");
            }
        }
    }

    /// Leaves alone what the program left running when it ended.
    pub fn release(&mut self) {
        if let Some(group) = self.0.take()
            && let Err(error) = limit(&group, false)
        {
            tracing::warn!(%error, "What a program left running ends with it");
        }
    }
}

impl Drop for ProcessGroup {
    fn drop(&mut self) {
        self.kill();
    }
}

fn new_group(process: HANDLE) -> windows::core::Result<OwnedHandle> {
    // SAFETY: a group without a name, which only this owns. The process is alive while its
    // child is.
    unsafe {
        let group = OwnedHandle::from_raw_handle(CreateJobObjectW(None, None)?.0);
        limit(&group, true)?;
        AssignProcessToJobObject(HANDLE(group.as_raw_handle()), process)?;
        Ok(group)
    }
}

/// Whether what is in the group ends when nobody has it: also if the app fails.
fn limit(group: &OwnedHandle, ends_with_app: bool) -> windows::core::Result<()> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    if ends_with_app {
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    }
    // SAFETY: the group is open, and the size is the one of the structure.
    unsafe {
        SetInformationJobObject(
            HANDLE(group.as_raw_handle()),
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        )
    }
}

/// Lets go the only thread of a program that just started.
fn resume(process: u32) -> windows::core::Result<()> {
    // SAFETY: the list is closed at the end, and each entry says its size before it is written.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)?;
        let mut entry = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        let mut next = Thread32First(list, &mut entry);
        while next.is_ok() {
            if entry.th32OwnerProcessID == process {
                let thread = OpenThread(THREAD_SUSPEND_RESUME, false, entry.th32ThreadID)?;
                ResumeThread(thread);
                CloseHandle(thread)?;
            }
            next = Thread32Next(list, &mut entry);
        }
        CloseHandle(list)
    }
}

/// How long a picture can take. A broken one could make the system's own code go on without end.
const PICTURE_TIMEOUT: Duration = Duration::from_secs(60);

async fn apart<T: Send + 'static>(
    work: impl FnOnce() -> windows::core::Result<T> + Send + 'static,
) -> Result<T> {
    let unreadable = |error: String| AppError::new(ErrorCode::NotFound, error);
    tokio::time::timeout(PICTURE_TIMEOUT, tokio::task::spawn_blocking(work))
        .await
        .map_err(|_| unreadable("the picture took too long".to_string()))?
        .map_err(AppError::internal)?
        .map_err(|error| unreadable(error.message()))
}

/// Writes the picture of `source` in `target`.
pub async fn make_picture(source: &Path, target: &Path, new: NewPicture) -> Result<()> {
    let (source, target) = (source.to_path_buf(), target.to_path_buf());
    apart(move || pictures::write(&source, &target, new)).await
}

/// The longest side of a picture, in pixels.
pub async fn longest_side(picture: &Path) -> Option<u32> {
    let picture = picture.to_path_buf();
    apart(move || pictures::longest_side(&picture)).await.ok()
}

/// A text document as a page. Windows has nothing that reads them without Office: this one is of
/// the app, and only knows the ones of Word since 2007.
pub async fn text_document_page(document: &Path) -> Result<String> {
    let bytes = crate::files::read_whole(document)?;
    tokio::task::spawn_blocking(move || word::page(bytes))
        .await
        .map_err(AppError::internal)?
}
