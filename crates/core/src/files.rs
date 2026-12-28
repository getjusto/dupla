//! The folders of the workspaces and the app's own data.

use std::fs::{File, Metadata, OpenOptions};
use std::io::{ErrorKind, Read as _, Seek as _, SeekFrom, Write as _};
use std::os::fd::AsRawFd as _;
use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::dev;
use crate::error::{AppError, ErrorCode, Result};
use crate::model::WorkspaceFile;
use crate::project_file::Guide;

/// What the assistant makes for the person: the only files of a workspace the app shows. The
/// rest of its folder is the assistant's own.
pub const RESULTS_FOLDER: &str = "out";
/// What the pages of the browser download, in the results.
pub const DOWNLOADS_FOLDER: &str = "out/Descargas";
/// What the person sends with their messages, which name it with a Markdown link.
pub const ATTACHMENTS_FOLDER: &str = "attachments";
/// Notes the person writes for the assistant.
pub const INSTRUCTIONS_FILE: &str = "instructions.md";
/// The interface accepts 20,000 characters, of up to 4 bytes.
const MAX_INSTRUCTIONS_BYTES: u64 = 80_000;
pub const MAX_VIEWED_FILE_BYTES: u64 = 20 * 1024 * 1024;
const MAX_LISTED_FILES: usize = 2000;
const MAX_LISTED_DEPTH: usize = 8;

/// Where the app keeps its own data.
#[derive(Debug, Clone)]
pub struct Paths {
    data: PathBuf,
    person: PathBuf,
}

impl Paths {
    /// `data` is the app's data folder and `home` the person's.
    pub fn new(data: &Path, home: &Path) -> Result<Self> {
        let paths = Self {
            data: dev::setting(dev::DATA_DIR).map_or_else(|| data.to_path_buf(), PathBuf::from),
            person: home.to_path_buf(),
        };
        create_private_dir(&paths.data)?;
        Ok(paths)
    }

    /// The app's own folder.
    pub fn data(&self) -> &Path {
        &self.data
    }

    pub fn database(&self) -> PathBuf {
        self.data.join("dupla.sqlite")
    }

    /// The copies of the database (`backups.rs`).
    pub fn backups(&self) -> Result<PathBuf> {
        private_dir(self.data.join("backups"))
    }

    /// The person's home, where the assistants' programs keep their own folders:
    /// `agents/folder.rs` knows which.
    pub fn person(&self) -> &Path {
        &self.person
    }

    /// `CODEX_HOME` for what isn't in a project, such as asking who is signed in.
    /// `agents/codex_account.rs` shares the person's connection with it, and nothing else of
    /// their own Codex.
    pub fn codex_home(&self) -> Result<PathBuf> {
        private_dir(self.data.join("codex"))
    }

    /// The app's own copies of Node.
    pub fn runtimes(&self) -> PathBuf {
        self.data.join("runtimes")
    }

    /// The programs of the projects.
    pub fn packages(&self) -> PathBuf {
        self.data.join("packages")
    }

    /// What the app keeps of a project, outside its folder.
    pub fn project_dir(&self, workspace_id: &str) -> Result<ProjectDir> {
        Ok(ProjectDir(private_dir(
            self.data.join("projects").join(workspace_id),
        )?))
    }

    /// Deletes what the app keeps of a project, its session included.
    pub fn remove_project_dir(&self, workspace_id: &str) {
        remove_dir(&self.data.join("projects").join(workspace_id));
    }

    /// Creates the folder of a chat, if it isn't there.
    pub fn chat_dir(&self, chat_id: &str) -> Result<ChatDir> {
        let directory = ChatDir(private_dir(self.data.join("chats").join(chat_id))?);
        create_private_dir(&directory.temporary())?;
        Ok(directory)
    }

    /// Deletes the folder of a chat, if it has one.
    pub fn remove_chat_dir(&self, chat_id: &str) {
        remove_dir(&self.data.join("chats").join(chat_id));
    }

    /// Where the assistants of a workspace work. In the app's own data: the person sees in the
    /// app what they make.
    pub fn workspace_folder(&self, id: &str) -> PathBuf {
        self.data.join("projects").join(id).join("work")
    }
}

/// What the assistant of a chat needs besides the workspace. Each chat has its own, so two
/// working at once don't touch each other's.
#[derive(Debug, Clone)]
pub struct ChatDir(PathBuf);

impl ChatDir {
    /// Guides of the project. The assistant only reads them.
    pub fn guides(&self) -> PathBuf {
        self.0.join("guides")
    }

    /// `TMPDIR` of the assistant.
    pub fn temporary(&self) -> PathBuf {
        self.0.join("tmp")
    }

    /// The files of the feedback that the person hasn't answered.
    pub fn feedback(&self) -> Result<PathBuf> {
        private_dir(self.0.join("feedback"))
    }

    /// The MCP servers, for Claude Code.
    pub fn servers_file(&self) -> PathBuf {
        self.0.join("mcp.json")
    }
}

/// What the app keeps of a project, outside the folder where the assistant works.
#[derive(Debug, Clone)]
pub struct ProjectDir(PathBuf);

impl ProjectDir {
    /// The only folder of the project's program, besides the project's: its session is here.
    pub fn private(&self) -> Result<PathBuf> {
        private_dir(self.0.join("home"))
    }

    /// Credentials of remote MCP servers for this project, readable only by the person.
    pub fn mcp_credentials(&self) -> Result<PathBuf> {
        private_dir(self.private()?.join("mcp"))
    }

    /// The program, by its name.
    pub fn programs(&self) -> Result<PathBuf> {
        private_dir(self.0.join("bin"))
    }

    /// What the program can do.
    pub fn rules(&self) -> PathBuf {
        self.0.join("program.sb")
    }

    /// What the results were before (`versions.rs`). The assistants can't touch it.
    pub fn versions(&self) -> PathBuf {
        self.0.join("versions")
    }

    /// Where the downloads of the browser are while they last.
    pub fn downloads(&self) -> Result<PathBuf> {
        private_dir(self.0.join("downloads"))
    }

    /// Where what the assistant made waits to go to the Trash.
    pub fn removed(&self) -> Result<PathBuf> {
        private_dir(self.0.join("removed"))
    }

    /// `CODEX_HOME` of the chats: the commands that run without a review are the project's.
    pub fn codex_home(&self) -> Result<PathBuf> {
        private_dir(self.0.join("codex"))
    }
}

fn remove_dir(path: &Path) {
    if let Err(error) = std::fs::remove_dir_all(path)
        && error.kind() != ErrorKind::NotFound
    {
        tracing::warn!(%error, "Could not delete a folder of the app");
    }
}

/// `name` as a folder people recognize in Finder.
pub fn folder_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "/:\\".contains(c) {
                ' '
            } else {
                c
            }
        })
        .take(80)
        .collect();
    match cleaned.trim().trim_start_matches('.').trim() {
        "" => "Dupla".to_string(),
        name => name.to_string(),
    }
}

fn private_dir(path: PathBuf) -> Result<PathBuf> {
    create_private_dir(&path)?;
    Ok(path)
}

pub fn create_private_dir(path: &Path) -> Result<()> {
    use std::os::unix::fs::DirBuilderExt as _;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    Ok(())
}

pub fn make_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    Ok(())
}

/// Replaces `path` in one step, readable only by the person.
pub fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temporary)?;
    file.write_all(bytes)?;
    std::fs::rename(&temporary, path)?;
    Ok(())
}

/// Resolves a path inside `folder`. Links that leave the folder are refused.
pub fn resolve_inside(folder: &Path, relative: &str) -> Result<PathBuf> {
    let refused = || AppError::new(ErrorCode::NotFound, relative);
    let relative_path = Path::new(relative);
    let only_names = relative_path
        .components()
        .all(|component| matches!(component, Component::Normal(_) | Component::CurDir));
    if relative.is_empty() || !only_names {
        return Err(refused());
    }
    let folder = folder.canonicalize()?;
    let path = folder
        .join(relative_path)
        .canonicalize()
        .map_err(|_| refused())?;
    if !path.starts_with(&folder) {
        return Err(refused());
    }
    Ok(path)
}

/// `path` relative to `folder`, accepting an absolute path inside it.
pub fn relative_to(folder: &Path, path: &str) -> Option<String> {
    let folder = folder.canonicalize().ok()?;
    let path = folder.join(path).canonicalize().ok()?;
    let relative = path.strip_prefix(&folder).ok()?;
    Some(relative.to_string_lossy().into_owned())
}

/// Creates the file `relative` in `folder`, in a folder that exists. `None` when the file exists.
pub fn create_inside(folder: &Path, relative: &str) -> Result<Option<File>> {
    let target = place_inside(folder, relative)?;
    if target.symlink_metadata().is_ok() {
        return Ok(None);
    }
    match without_links().write(true).create_new(true).open(target) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// The same with a folder.
pub fn create_folder_inside(folder: &Path, relative: &str) -> Result<Option<()>> {
    match std::fs::create_dir(place_inside(folder, relative)?) {
        Ok(()) => Ok(Some(())),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Where the new `relative` of `folder` goes, in a folder that exists.
///
/// Refuses hidden files, which configure programs and the person can't see here, and links that
/// lead to one or out of the folder.
pub fn place_inside(folder: &Path, relative: &str) -> Result<PathBuf> {
    let refused = || AppError::new(ErrorCode::NotFound, relative);
    let folder = folder.canonicalize()?;
    let is_visible = |path: &Path| {
        path.components().all(|component| match component {
            Component::Normal(name) => !name.to_string_lossy().starts_with('.'),
            Component::CurDir => true,
            _ => false,
        })
    };
    let target = folder.join(relative);
    let (Some(parent), Some(name)) = (target.parent(), target.file_name()) else {
        return Err(refused());
    };
    // Where it really is, without its links.
    let parent = parent.canonicalize().map_err(|_| refused())?;
    let is_inside = parent.strip_prefix(&folder).is_ok_and(is_visible);
    if !is_visible(Path::new(relative)) || !is_inside {
        return Err(refused());
    }
    Ok(parent.join(name))
}

/// Opens only a path without links. The assistant can change the folder at any moment: once a
/// path is checked, opening it can't lead anywhere else.
pub fn without_links() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.custom_flags(libc::O_NOFOLLOW_ANY | libc::O_NONBLOCK);
    options
}

/// Reads a file of `folder` that has up to `max_bytes`.
pub fn read(folder: &Path, relative: &str, max_bytes: u64) -> Result<Vec<u8>> {
    let (bytes, is_cut) = read_start(folder, relative, max_bytes)?;
    if is_cut {
        return Err(AppError::new(ErrorCode::FileTooLarge, relative));
    }
    Ok(bytes)
}

/// Reads a file the app can show, by its real path.
pub fn read_whole(path: &Path) -> Result<Vec<u8>> {
    let file = without_links().read(true).open(path)?;
    if file.metadata()?.len() > MAX_VIEWED_FILE_BYTES {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        return Err(AppError::new(ErrorCode::FileTooLarge, name));
    }
    let mut bytes = Vec::new();
    file.take(MAX_VIEWED_FILE_BYTES).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Reads up to `length` bytes of a file from `start`, by its real path. Empty when it ended.
pub fn read_part(path: &Path, start: u64, length: u64) -> Result<Vec<u8>> {
    let mut file = without_links().read(true).open(path)?;
    if !file.metadata()?.is_file() {
        return Err(AppError::new(ErrorCode::NotFound, "not a file"));
    }
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(length.min(MAX_VIEWED_FILE_BYTES))
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The first `max_bytes` of a file of `folder`, and whether it has more.
fn read_start(folder: &Path, relative: &str, max_bytes: u64) -> Result<(Vec<u8>, bool)> {
    let path = resolve_inside(folder, relative)?;
    let file = without_links().read(true).open(path)?;
    if !file.metadata()?.is_file() {
        return Err(AppError::new(ErrorCode::NotFound, relative));
    }
    let mut bytes = Vec::new();
    // One more tells whether there is more.
    file.take(max_bytes + 1).read_to_end(&mut bytes)?;
    let is_cut = bytes.len() as u64 > max_bytes;
    bytes.truncate(max_bytes as usize);
    Ok((bytes, is_cut))
}

/// Copies a file of `folder` to `target`, replacing what is there.
pub fn copy_out(folder: &Path, relative: &str, target: &Path) -> Result<()> {
    let source = resolve_inside(folder, relative)?;
    let source = without_links().read(true).open(source)?;
    let target = File::create(target)?;
    // With its marks: the one of what came from the internet makes the Mac ask before running it.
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
    if answer == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error().into())
    }
}

/// Whether opening the file only shows it. An assistant can write any file, and the system runs
/// some of them (`.command`, `.app`) when opened.
pub fn is_document(path: &Path) -> bool {
    const DOCUMENTS: [&str; 30] = [
        "pdf", "txt", "md", "csv", "tsv", "json", "png", "jpg", "jpeg", "webp", "gif", "heic",
        "svg", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "pages", "numbers", "key", "rtf",
        "avif", "mp4", "mov", "webm", "mp3", "m4a", "wav",
    ];
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| DOCUMENTS.contains(&extension.to_ascii_lowercase().as_str()))
}

/// Creates the folders a workspace has, if they aren't there. The assistant can delete them.
pub fn prepare_workspace(folder: &Path) -> Result<()> {
    create_private_dir(folder)?;
    for child in [RESULTS_FOLDER, ATTACHMENTS_FOLDER] {
        match std::fs::create_dir(folder.join(child)) {
            Err(error) if error.kind() != ErrorKind::AlreadyExists => return Err(error.into()),
            _ => {}
        }
    }
    Ok(())
}

/// Moves the folder of a workspace to `target`. The first ones were in the person's home, with
/// what the assistant made next to the rest.
pub fn bring_workspace(old: &Path, target: &Path) -> Result<()> {
    if is_folder(old) {
        if let Some(parent) = target.parent() {
            create_private_dir(parent)?;
        }
        std::fs::rename(old, target)?;
    }
    prepare_workspace(target)?;
    for entry in std::fs::read_dir(target)?.flatten() {
        let name = entry.file_name();
        let is_own = [RESULTS_FOLDER, ATTACHMENTS_FOLDER, INSTRUCTIONS_FILE]
            .iter()
            .any(|own| name == *own);
        // Empty folders are deleted, and the rest is what the person saw.
        let is_hidden = name.to_string_lossy().starts_with('.');
        if !is_own && !is_hidden && std::fs::remove_dir(entry.path()).is_err() {
            std::fs::rename(entry.path(), target.join(RESULTS_FOLDER).join(name))?;
        }
    }
    // The folder of all of them, once it is empty.
    if let Some(parent) = old.parent() {
        let _ = std::fs::remove_dir(parent);
    }
    Ok(())
}

/// What is in the results of the workspace, newest first and with paths relative to `folder`.
/// Hidden files are left out.
pub fn results(folder: &Path) -> Result<Vec<WorkspaceFile>> {
    let mut files: Vec<_> = walk_results(folder)
        .map(|(path, metadata)| WorkspaceFile {
            size: if metadata.is_dir() { 0 } else { metadata.len() },
            path,
            modified_at: milliseconds(metadata.modified()),
        })
        .collect();
    files.sort_by_key(|file| std::cmp::Reverse(file.modified_at));
    files.truncate(MAX_LISTED_FILES);
    Ok(files)
}

/// The results that appeared or changed between two moments, in milliseconds, the last one first.
pub fn results_between(folder: &Path, from: i64, to: i64) -> Vec<String> {
    let mut changed: Vec<_> = walk_results(folder)
        .filter(|(_, metadata)| metadata.is_file())
        .filter_map(|(path, metadata)| {
            // One that was moved here keeps its date: the second tells when it arrived.
            let arrived = metadata.ctime() * 1000 + metadata.ctime_nsec() / 1_000_000;
            let changed_at = arrived.max(milliseconds(metadata.modified()));
            (from..=to)
                .contains(&changed_at)
                .then_some((changed_at, path))
        })
        .collect();
    changed.sort_by_key(|(changed_at, _)| std::cmp::Reverse(*changed_at));
    changed.truncate(MAX_LISTED_FILES);
    changed.into_iter().map(|(_, path)| path).collect()
}

pub fn milliseconds(time: std::io::Result<SystemTime>) -> i64 {
    time.ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |time| i64::try_from(time.as_millis()).unwrap_or(0))
}

/// Whether it is a folder and not a link to one, which the assistant could have put in its place.
pub fn is_folder(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|metadata| metadata.is_dir())
}

/// The files of the results and the folders without any, which end in `/`, with their paths
/// relative to `folder`.
pub fn walk_results(folder: &Path) -> impl Iterator<Item = (String, Metadata)> {
    let root = folder.join(RESULTS_FOLDER);
    let mut folders = Vec::from_iter(is_folder(&root).then_some((root, 0)));
    let mut files = Vec::new();
    while let Some((directory, depth)) = folders.pop() {
        let mut is_empty = true;
        // A folder can disappear, or be closed to the app, while listing.
        for entry in std::fs::read_dir(&directory)
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            // Doesn't follow links, so they are skipped.
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if name.starts_with('.') || name == "node_modules" {
                continue;
            }
            if metadata.is_dir() && depth < MAX_LISTED_DEPTH {
                folders.push((entry.path(), depth + 1));
                is_empty = false;
            } else if metadata.is_file()
                && let Ok(relative) = entry.path().strip_prefix(folder)
            {
                files.push((relative.to_string_lossy().into_owned(), metadata));
                is_empty = false;
            }
        }
        if is_empty
            && depth > 0
            && let Ok(relative) = directory.strip_prefix(folder)
            && let Ok(metadata) = directory.symlink_metadata()
        {
            files.push((format!("{}/", relative.to_string_lossy()), metadata));
        }
    }
    files.into_iter()
}

/// Writes a new file in the results of the workspace. Answers its path relative to `folder`.
pub fn save_result(folder: &Path, name: &str, bytes: &[u8]) -> Result<String> {
    prepare_workspace(folder)?;
    let (relative, mut file) = create_numbered(RESULTS_FOLDER, name, |relative| {
        create_inside(folder, relative)
    })?;
    file.write_all(bytes)?;
    Ok(relative)
}

/// `name` without what would change the path or the link that names it. `None` if nothing is left.
pub fn visible_name(name: &str) -> Option<String> {
    let is_special = |c: char| c.is_control() || "/:\\<>[]\"".contains(c);
    let cleaned: String = name
        .chars()
        .map(|c| if is_special(c) { '-' } else { c })
        .collect();
    // Hidden files configure programs.
    let cleaned = cleaned.trim().trim_start_matches('.').trim();
    (!cleaned.is_empty()).then(|| cleaned.to_string())
}

/// Creates `name` in the folder `inside`, or `name 2` and so on when it exists. `create` answers
/// `None` when it does.
pub fn create_numbered<T>(
    inside: &str,
    name: &str,
    create: impl Fn(&str) -> Result<Option<T>>,
) -> Result<(String, T)> {
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    for n in 1..10_000 {
        let relative = match n {
            1 => format!("{inside}/{name}"),
            n => format!("{inside}/{stem} {n}{extension}"),
        };
        if let Some(created) = create(&relative)? {
            return Ok((relative, created));
        }
    }
    Err(AppError::new(ErrorCode::InvalidFolder, name))
}

/// The person's notes for the assistant, up to what it can take.
pub fn instructions(folder: &Path) -> Result<Notes> {
    let path = resolve_inside(folder, INSTRUCTIONS_FILE);
    if !path.is_ok_and(|path| path.is_file()) {
        return Ok(Notes::default());
    }
    let (bytes, is_cut) = read_start(folder, INSTRUCTIONS_FILE, MAX_INSTRUCTIONS_BYTES)?;
    Ok(Notes {
        text: String::from_utf8_lossy(&bytes).into_owned(),
        is_cut,
    })
}

#[derive(Debug, Default)]
pub struct Notes {
    pub text: String,
    /// The file has more.
    pub is_cut: bool,
}

pub fn write_instructions(folder: &Path, text: &str) -> Result<()> {
    let mut file = without_links()
        .write(true)
        .create(true)
        .truncate(true)
        .open(folder.canonicalize()?.join(INSTRUCTIONS_FILE))
        // The assistant could have replaced it with a link to another file.
        .map_err(|_| AppError::new(ErrorCode::InvalidFolder, INSTRUCTIONS_FILE))?;
    file.write_all(text.as_bytes())?;
    Ok(())
}

/// Writes guides in `directory`, replacing the previous ones.
pub fn write_guides(directory: &Path, guides: &[Guide]) -> Result<()> {
    if directory.exists() {
        std::fs::remove_dir_all(directory)?;
    }
    create_private_dir(directory)?;
    for guide in guides {
        std::fs::write(directory.join(format!("{}.md", guide.id)), &guide.markdown)?;
    }
    Ok(())
}
