//! What an assistant proposes to tell the makers of the app, with files. The call only leaves a
//! card in the chat: nothing leaves the computer until the person sends it from there.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use reqwest::header::CONTENT_LENGTH;
use serde::Deserialize;
use serde_json::{Value, json};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::core::Core;
use crate::error::{AppError, ErrorCode, Result};
use crate::model::{
    ChatItem, Feedback, FeedbackCategory, FeedbackFile, FeedbackStatus, ItemContent, Workspace,
};
use crate::store::{new_id, now_ms};
use crate::{dev, files, http, identity};

/// The service that receives it has the same limits.
const MAX_ZIP_BYTES: u64 = 15_000_000;
const MAX_TEXT_CHARS: usize = 5000;
const MAX_TASK_CHARS: usize = 2000;
const MAX_FILES: usize = 20;
/// Before compressing. More than this wouldn't fit, and it would take long to find out.
const MAX_SOURCE_BYTES: u64 = 150_000_000;
const SEND_TIMEOUT: Duration = Duration::from_secs(20);
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const MAX_ANSWER_BYTES: usize = 64 * 1024;

/// What the assistant reads when the card is in the chat.
pub const SHOWN: &str = "The feedback card is in the chat for the person to decide; do not repeat it or say it was sent.";

#[derive(Debug, Deserialize)]
pub struct FeedbackInput {
    category: FeedbackCategory,
    feedback: String,
    task: Option<String>,
    #[serde(default)]
    files: Vec<String>,
}

impl FeedbackInput {
    /// What a call says. `None` when the tool is another one.
    pub fn read(tool: &str, arguments: &Value) -> Option<Result<Self, String>> {
        (tool == "send_feedback").then(|| {
            let input: Self = serde_json::from_value(arguments.clone())
                .map_err(|error| format!("Invalid arguments: {error}"))?;
            input.check()?;
            Ok(input)
        })
    }

    fn check(&self) -> Result<(), String> {
        if self.feedback.trim().is_empty() {
            return Err("The feedback is empty".to_string());
        }
        let task = self.task.as_deref().unwrap_or_default();
        for (name, text, max) in [
            ("feedback", self.feedback.as_str(), MAX_TEXT_CHARS),
            ("task", task, MAX_TASK_CHARS),
        ] {
            if text.chars().count() > max {
                return Err(format!("{name} has more than {max} characters"));
            }
        }
        if self.files.len() > MAX_FILES {
            return Err(format!("Send at most {MAX_FILES} files"));
        }
        Ok(())
    }
}

/// Shows it in the chat, with the files as they are now. Answers a message for the assistant when
/// it can't.
pub async fn propose(
    core: &Core,
    chat_id: &str,
    workspace: &Workspace,
    input: FeedbackInput,
) -> Result<(), String> {
    let failed = |error: AppError| {
        tracing::error!(%error, "Could not prepare the feedback");
        "The app could not do it".to_string()
    };
    if has_offered(core, chat_id).map_err(failed)? {
        return Err("This chat already has a feedback card waiting for a response.".to_string());
    }
    let sources = find_files(Path::new(&workspace.folder), &input.files)?;
    let id = new_id();
    let zip_bytes = if sources.is_empty() {
        None
    } else {
        let target = zip_path(core, chat_id, &id).map_err(failed)?;
        let entries: Vec<_> = sources
            .iter()
            .map(|source| (source.shown.path.clone(), source.path.clone()))
            .collect();
        let packing = tokio::task::spawn_blocking(move || pack(&target, &entries));
        Some(packing.await.map_err(|error| error.to_string())??)
    };
    let choice = core.store.chat(chat_id).map_err(failed)?.choice;
    let feedback = Feedback {
        category: input.category,
        text: input.feedback.trim().to_string(),
        task: input.task.filter(|task| !task.trim().is_empty()),
        files: sources.into_iter().map(|source| source.shown).collect(),
        zip_bytes,
        app_version: identity::APP_VERSION.to_string(),
        system: system().await,
        assistant: choice.agent,
        model: choice.model,
        project: workspace
            .project
            .as_ref()
            .map(|project| project.url.clone()),
        status: FeedbackStatus::Offered,
    };
    core.save_item(&ChatItem {
        id,
        chat_id: chat_id.to_string(),
        created_at: now_ms(),
        content: ItemContent::Feedback(feedback),
    })
    .map_err(failed)
}

/// The person accepted. Sending it again after a failure doesn't make another one: the id of the
/// item goes with it.
pub async fn send(core: &Core, item_id: &str) -> Result<()> {
    let (mut item, mut feedback) = offered(core, item_id)?;
    let zip = zip_path(core, &item.chat_id, item_id)?;
    let failed = |detail: String| AppError::new(ErrorCode::FeedbackFailed, detail);
    let package = match feedback.zip_bytes {
        Some(_) => Some(
            tokio::fs::read(&zip)
                .await
                .map_err(|error| failed(format!("its files can't be read: {error}")))?,
        ),
        None => None,
    };
    let address = dev::setting(dev::FEEDBACK_URL).unwrap_or(identity::FEEDBACK_URL.to_string());
    let request = core
        .http
        .post(http::trusted_url(&address)?)
        .timeout(SEND_TIMEOUT)
        .json(&json!({
            "id": item_id,
            "category": feedback.category,
            "feedback": feedback.text,
            "task": feedback.task,
            "appVersion": feedback.app_version,
            "system": feedback.system,
            "assistant": feedback.assistant,
            "model": feedback.model,
            "project": feedback.project,
            "zipBytes": package.as_ref().map(Vec::len),
        }));
    let answer = read(request).await.map_err(failed)?;
    if let Some(package) = package {
        let answer: Answer =
            serde_json::from_slice(&answer).map_err(|error| failed(error.to_string()))?;
        let upload = answer
            .upload
            .ok_or_else(|| failed("there is nowhere to upload its files".to_string()))?;
        let mut request = core
            .http
            .put(http::trusted_url(&upload.url)?)
            .timeout(UPLOAD_TIMEOUT);
        for (name, value) in &upload.headers {
            // The body already says it.
            if !name.eq_ignore_ascii_case(CONTENT_LENGTH.as_str()) {
                request = request.header(name, value);
            }
        }
        read(request.body(package)).await.map_err(failed)?;
    }
    feedback.status = FeedbackStatus::Sent;
    close(core, &mut item, feedback, &zip)
}

/// The person prefers not to send it.
pub fn decline(core: &Core, item_id: &str) -> Result<()> {
    let (mut item, mut feedback) = offered(core, item_id)?;
    let zip = zip_path(core, &item.chat_id, item_id)?;
    feedback.status = FeedbackStatus::Declined;
    close(core, &mut item, feedback, &zip)
}

fn close(core: &Core, item: &mut ChatItem, feedback: Feedback, zip: &Path) -> Result<()> {
    if feedback.zip_bytes.is_some()
        && let Err(error) = std::fs::remove_file(zip)
    {
        tracing::warn!(%error, "Could not delete the files of a feedback");
    }
    item.content = ItemContent::Feedback(feedback);
    core.save_item(item)
}

fn offered(core: &Core, item_id: &str) -> Result<(ChatItem, Feedback)> {
    let item = core.store.item(item_id)?;
    match &item.content {
        ItemContent::Feedback(feedback) if feedback.status == FeedbackStatus::Offered => {
            let feedback = feedback.clone();
            Ok((item, feedback))
        }
        _ => Err(AppError::new(
            ErrorCode::NotFound,
            "the person already answered it",
        )),
    }
}

fn has_offered(core: &Core, chat_id: &str) -> Result<bool> {
    let items = core.store.items(chat_id)?;
    Ok(items.iter().any(|item| {
        matches!(&item.content, ItemContent::Feedback(feedback)
            if feedback.status == FeedbackStatus::Offered)
    }))
}

/// Out of the reach of the assistant: what is sent is what the person saw.
fn zip_path(core: &Core, chat_id: &str, item_id: &str) -> Result<PathBuf> {
    let folder = core.paths.chat_dir(chat_id)?.feedback()?;
    Ok(folder.join(format!("{item_id}.zip")))
}

struct Source {
    path: PathBuf,
    shown: FeedbackFile,
}

/// The files the assistant named, once each. They have to be in the working folder.
fn find_files(folder: &Path, names: &[String]) -> Result<Vec<Source>, String> {
    let mut seen = BTreeSet::new();
    let mut sources = Vec::new();
    for name in names {
        let missing = || format!("There is no file {name} in the working folder");
        let relative = files::relative_to(folder, name).ok_or_else(missing)?;
        let path = files::resolve_inside(folder, &relative).map_err(|_| missing())?;
        let metadata = path.metadata().map_err(|_| missing())?;
        if !metadata.is_file() {
            return Err(format!("{name} is a folder: name each of its files"));
        }
        if seen.insert(relative.clone()) {
            sources.push(Source {
                path,
                shown: FeedbackFile {
                    path: relative,
                    size: metadata.len(),
                },
            });
        }
    }
    let total = sources.iter().map(|source| source.shown.size).sum();
    if total > MAX_SOURCE_BYTES {
        return Err(format!(
            "The files are {} before zipping, too much for the {} limit; send fewer or smaller files.",
            megabytes(total),
            megabytes(MAX_ZIP_BYTES)
        ));
    }
    Ok(sources)
}

/// Writes the zip and answers its size, or why not for the assistant.
fn pack(target: &Path, entries: &[(String, PathBuf)]) -> Result<u64, String> {
    let written = write_zip(target, entries).map_err(|error| {
        tracing::error!(%error, "Could not compress the files of a feedback");
        "The app could not compress the files".to_string()
    });
    let result = written.and_then(|bytes| {
        if bytes > MAX_ZIP_BYTES {
            return Err(format!(
                "The zipped files are {}, above the {} limit; send fewer or smaller files.",
                megabytes(bytes),
                megabytes(MAX_ZIP_BYTES)
            ));
        }
        Ok(bytes)
    });
    if result.is_err() {
        let _ = std::fs::remove_file(target);
    }
    result
}

fn write_zip(target: &Path, entries: &[(String, PathBuf)]) -> io::Result<u64> {
    let mut zip = ZipWriter::new(File::create(target)?);
    for (name, path) in entries {
        zip.start_file(name.as_str(), SimpleFileOptions::default())?;
        io::copy(&mut File::open(path)?, &mut zip)?;
    }
    zip.finish()?.metadata().map(|metadata| metadata.len())
}

fn megabytes(bytes: u64) -> String {
    format!("{} MB", bytes.div_ceil(1_000_000))
}

/// `macOS 27.2`.
async fn system() -> String {
    let output = tokio::process::Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output()
        .await;
    let version = output.map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string());
    format!("macOS {}", version.unwrap_or_default())
        .trim_end()
        .to_string()
}

#[derive(Debug, Deserialize)]
struct Answer {
    upload: Option<Upload>,
}

#[derive(Debug, Deserialize)]
struct Upload {
    url: String,
    headers: BTreeMap<String, String>,
}

/// The answer of the service, or what it said when it refused.
async fn read(request: reqwest::RequestBuilder) -> Result<Vec<u8>, String> {
    let response = request
        .send()
        .await
        .map_err(|error| http::unreachable(error).detail)?;
    let status = response.status();
    let body = http::read_limited(response, MAX_ANSWER_BYTES)
        .await
        .map_err(|error| error.detail)?;
    if status.is_success() {
        return Ok(body);
    }
    Err(format!("{status}: {}", String::from_utf8_lossy(&body)))
}
