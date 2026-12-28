//! The pictures of a message, as Anthropic takes them.

use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::agents::process;

const TOOL: &str = "/usr/bin/sips";
/// It makes the larger ones smaller by itself: more would only take longer.
const MAX_SIDE: u32 = 1568;
/// It refuses the ones of more than 5 MB in base64, which is a third longer.
const MAX_BYTES: u64 = 3_500_000;
/// Of a message, all together: it doesn't take a longer one.
const MAX_MESSAGE_BYTES: usize = 15_000_000;

/// What each picture shows, for a message of Claude Code. One that can't be read stays only as the
/// link of the text. `scratch` is a folder for what is made smaller.
pub async fn blocks(files: &[impl AsRef<Path>], scratch: &Path) -> Vec<Value> {
    let mut blocks = Vec::new();
    let mut total = 0;
    for file in files {
        if let Some((kind, bytes)) = read(file.as_ref(), scratch).await
            && total + bytes.len() <= MAX_MESSAGE_BYTES
        {
            total += bytes.len();
            blocks.push(json!({
                "type": "image",
                "source": {"type": "base64", "media_type": kind, "data": STANDARD.encode(bytes)},
            }));
        }
    }
    blocks
}

async fn read(file: &Path, scratch: &Path) -> Option<(&'static str, Vec<u8>)> {
    let extension = file.extension()?.to_str()?.to_ascii_lowercase();
    let kind = match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => return None,
    };
    let is_light = file.metadata().ok()?.len() <= MAX_BYTES;
    if is_light && side(file).await.is_some_and(|side| side <= MAX_SIDE) {
        return Some((kind, std::fs::read(file).ok()?));
    }
    let small = scratch.join(format!("{}.jpg", Uuid::new_v4()));
    let mut command = process::clean_command(TOOL, "/usr/bin:/bin".as_ref());
    command
        .args(["-s", "format", "jpeg", "-s", "formatOptions", "85", "-Z"])
        .arg(MAX_SIDE.to_string())
        .arg(file)
        .arg("--out")
        .arg(&small);
    process::run(command).await.ok()?;
    let bytes = std::fs::read(&small).ok();
    let _ = std::fs::remove_file(small);
    let bytes = bytes.filter(|bytes| bytes.len() as u64 <= MAX_BYTES)?;
    Some(("image/jpeg", bytes))
}

/// The longest side of a picture, in pixels.
async fn side(file: &Path) -> Option<u32> {
    let mut command = process::clean_command(TOOL, "/usr/bin:/bin".as_ref());
    command
        .args(["-g", "pixelWidth", "-g", "pixelHeight"])
        .arg(file);
    let printed = process::run(command).await.ok()?;
    let sides = printed
        .lines()
        .filter_map(|line| line.rsplit_once(": ")?.1.trim().parse().ok());
    sides.max()
}
