//! What the person drops, pastes or chooses for a message. It is copied to the workspace at once,
//! and the message names it with a Markdown link: `[menu.pdf](attachments/menu.pdf)`. What they
//! leave in «Archivos» comes the same way, to a folder of the results.

use std::fs::File;
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::Path;
use std::time::Duration;

use crate::agents::process;
use crate::error::{AppError, ErrorCode, Result};
use crate::files::{self, ATTACHMENTS_FOLDER, RESULTS_FOLDER};

/// One that no message names yet can be in a message that is still being written.
const UNUSED_AGE: Duration = Duration::from_secs(24 * 60 * 60);
/// How iPhones save photos. The assistants and most platforms can't open them.
const PHONE_PHOTOS: [&str; 2] = ["heic", "heif"];
/// Files with the same name that are looked at for the one that is attached again.
const MAX_COMPARED: usize = 20;

/// Creates an empty file or folder in the attachments, or in the folder `inside`. Answers its
/// path relative to `folder`.
pub fn create(folder: &Path, inside: Option<&str>, name: &str, is_folder: bool) -> Result<String> {
    files::prepare_workspace(folder)?;
    let inside = inside.unwrap_or(ATTACHMENTS_FOLDER);
    check(inside)?;
    let name = files::visible_name(name).unwrap_or_else(|| "archivo".to_string());
    if is_folder {
        let create = |relative: &str| files::create_folder_inside(folder, relative);
        return Ok(files::create_numbered(inside, &name, create)?.0);
    }
    let create = |relative: &str| files::create_inside(folder, relative);
    Ok(files::create_numbered(inside, &name, create)?.0)
}

/// Adds `bytes` at the end of an attachment.
pub fn write(folder: &Path, relative: &str, bytes: &[u8]) -> Result<()> {
    check(relative)?;
    let path = files::resolve_inside(folder, relative)?;
    let mut file = files::without_links().append(true).open(path)?;
    file.write_all(bytes)?;
    Ok(())
}

/// Leaves an attachment that is complete as the assistants can open it. Answers its path, which
/// can be another one: the same file attached again is still one.
pub async fn finish(folder: &Path, relative: &str) -> Result<String> {
    check(relative)?;
    let relative = convert(folder, relative).await?;
    let Some(known) = earlier_copy(folder, &relative) else {
        return Ok(relative);
    };
    std::fs::remove_file(files::resolve_inside(folder, &relative)?)?;
    Ok(known)
}

/// The attachment that made `create` put a number in the name of this one, if it is the same.
fn earlier_copy(folder: &Path, relative: &str) -> Option<String> {
    let (stem, extension) = match relative.rsplit_once('.') {
        Some((stem, extension)) => (stem, format!(".{extension}")),
        None => (relative, String::new()),
    };
    let (name, number) = stem.rsplit_once(' ')?;
    let earlier = (1..number.parse::<u32>().ok()?).map(|n| match n {
        1 => format!("{name}{extension}"),
        n => format!("{name} {n}{extension}"),
    });
    let read = |relative: &str| {
        let path = files::resolve_inside(folder, relative).ok()?;
        files::without_links().read(true).open(path).ok()
    };
    let is_same = |other: &String| {
        let (Some(one), Some(other)) = (read(relative), read(other)) else {
            return false;
        };
        have_same_bytes(one, other).unwrap_or(false)
    };
    earlier.take(MAX_COMPARED).find(is_same)
}

fn have_same_bytes(one: File, other: File) -> std::io::Result<bool> {
    if one.metadata()?.len() != other.metadata()?.len() {
        return Ok(false);
    }
    let (mut one, mut other) = (BufReader::new(one), BufReader::new(other));
    loop {
        let (left, right) = (one.fill_buf()?, other.fill_buf()?);
        let length = left.len().min(right.len());
        if length == 0 {
            return Ok(true);
        }
        if left[..length] != right[..length] {
            return Ok(false);
        }
        one.consume(length);
        other.consume(length);
    }
}

/// Makes a photo of an iPhone one that everything opens.
async fn convert(folder: &Path, relative: &str) -> Result<String> {
    let Some((stem, extension)) = relative.rsplit_once('.') else {
        return Ok(relative.to_string());
    };
    if !PHONE_PHOTOS.contains(&extension.to_ascii_lowercase().as_str()) {
        return Ok(relative.to_string());
    }
    let (inside, stem) = stem.rsplit_once('/').unwrap_or((ATTACHMENTS_FOLDER, stem));
    let converted = create(folder, Some(inside), &format!("{stem}.jpg"), false)?;
    let original = files::resolve_inside(folder, relative)?;
    let target = files::resolve_inside(folder, &converted)?;
    let mut command = process::clean_command("/usr/bin/sips", "/usr/bin:/bin".as_ref());
    command.args(["-s", "format", "jpeg", "-s", "formatOptions", "90"]);
    command.arg(&original).arg("--out").arg(&target);
    if let Err(error) = process::run(command).await {
        tracing::warn!(%error, "Could not convert a photo: it goes as it is");
        std::fs::remove_file(target)?;
        return Ok(relative.to_string());
    }
    std::fs::remove_file(original)?;
    Ok(converted)
}

/// What the person is told when a file couldn't be attached.
pub fn failed(error: AppError) -> AppError {
    AppError::new(ErrorCode::AttachmentFailed, error.detail)
}

/// Deletes the attachments that `is_used` doesn't know, by their path relative to `folder`.
pub fn forget(folder: &Path, is_used: impl Fn(&str) -> Result<bool>) -> Result<()> {
    let attachments = folder.join(ATTACHMENTS_FOLDER);
    if !files::is_folder(&attachments) {
        return Ok(());
    }
    for entry in std::fs::read_dir(attachments)?.flatten() {
        let is_old = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .is_ok_and(|time| time.elapsed().is_ok_and(|age| age > UNUSED_AGE));
        let name = entry.file_name();
        if !is_old || is_used(&format!("{ATTACHMENTS_FOLDER}/{}", name.to_string_lossy()))? {
            continue;
        }
        let path = entry.path();
        if files::is_folder(&path) {
            std::fs::remove_dir_all(path)?;
        } else {
            std::fs::remove_file(path)?;
        }
    }
    Ok(())
}

/// The interface can only write here, and in the results: the person can also leave files there.
fn check(relative: &str) -> Result<()> {
    let path = Path::new(relative);
    if path.starts_with(ATTACHMENTS_FOLDER) || path.starts_with(RESULTS_FOLDER) {
        Ok(())
    } else {
        Err(AppError::new(ErrorCode::NotFound, relative))
    }
}
