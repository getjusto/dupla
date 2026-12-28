//! Running an assistant's program.

use std::ffi::OsStr;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{
    AsyncBufReadExt as _, AsyncRead, AsyncReadExt as _, AsyncWriteExt as _, BufReader, Lines,
};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

use super::install::Program;
use crate::error::{AppError, ErrorCode, Result};

const MAX_KEPT_TEXT: usize = 4000;
const EXIT_TIMEOUT: Duration = Duration::from_secs(3);

/// The process group of a program, which ends with it when this is dropped.
#[derive(Debug)]
struct ProcessGroup(Option<i32>);

/// A program that exchanges one JSON message per line. Its whole process group ends when this
/// is dropped.
#[derive(Debug)]
pub struct JsonProcess {
    group: ProcessGroup,
    child: Child,
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
    errors: tokio::task::JoinHandle<String>,
}

/// A command that inherits nothing but what every program needs.
pub fn command(program: &Program) -> Command {
    clean_command(&program.path, &program.search_path())
}

pub fn clean_command(program: impl AsRef<OsStr>, search_path: &OsStr) -> Command {
    let mut command = Command::new(program);
    command.env_clear().env("PATH", search_path);
    for name in ["HOME", "USER", "LOGNAME", "SHELL", "LANG", "TZ"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command
}

/// Runs a program that asks nothing until it ends, and answers the end of what it printed.
pub async fn run(command: Command) -> Result<String> {
    run_with_page(command, |_| {}).await
}

/// Like [`run`], for a program that can need the person in a page: `on_page` gets the first web
/// address it prints, at once.
pub async fn run_with_page(
    mut command: Command,
    on_page: impl FnOnce(&str) + Send,
) -> Result<String> {
    let mut child = spawn(command.stdin(Stdio::null()))?;
    let mut group = ProcessGroup::of(&child);
    let (sender, page) = tokio::sync::mpsc::channel(1);
    let stdout = child.stdout.take().ok_or_else(no_pipes)?;
    let stderr = child.stderr.take().ok_or_else(no_pipes)?;
    let output = tokio::spawn(keep_end(stdout, Some(sender.clone())));
    let errors = tokio::spawn(keep_end(stderr, Some(sender)));
    let mut page = page;
    if let Some(page) = page.recv().await {
        on_page(&page);
    }
    let status = child.wait().await?;
    group.0 = None;
    // Something it left running, such as an update, could keep the pipes open.
    let printed = tokio::time::timeout(EXIT_TIMEOUT, async { tokio::join!(output, errors) });
    let printed = match printed.await {
        Ok((output, errors)) => [output, errors].map(Result::unwrap_or_default).join("\n"),
        Err(_) => String::new(),
    };
    let printed = printed.trim().to_string();
    if status.success() {
        Ok(printed)
    } else if printed.is_empty() {
        let detail = format!("the program ended with {status}");
        Err(AppError::new(ErrorCode::AgentFailed, detail))
    } else {
        Err(AppError::new(ErrorCode::AgentFailed, printed))
    }
}

fn spawn(command: &mut Command) -> Result<Child> {
    command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| AppError::new(ErrorCode::AgentFailed, error.to_string()))
}

fn no_pipes() -> AppError {
    AppError::internal("the process has no pipes")
}

/// Reads all along, so a full pipe never blocks the program. Only the end is kept.
/// `page` gets the first web address there is.
async fn keep_end(
    mut pipe: impl AsyncRead + Unpin,
    mut page: Option<tokio::sync::mpsc::Sender<String>>,
) -> String {
    let mut kept = Vec::new();
    let mut buffer = [0_u8; 4096];
    while let Ok(read @ 1..) = pipe.read(&mut buffer).await {
        kept.extend_from_slice(&buffer[..read]);
        if let Some(sender) = &page
            && let Some(address) = web_address(&String::from_utf8_lossy(&kept))
        {
            // Another one may have been first.
            let _ = sender.try_send(address);
            page = None;
        }
        let excess = kept.len().saturating_sub(MAX_KEPT_TEXT);
        kept.drain(..excess);
    }
    String::from_utf8_lossy(&kept).trim().to_string()
}

/// The first web address of `text`, once it is complete.
fn web_address(text: &str) -> Option<String> {
    let start = text.find("https://").or_else(|| text.find("http://"))?;
    let is_end = |c: char| c.is_whitespace() || c.is_control() || "\"'<>`\\".contains(c);
    let end = text[start..].find(is_end)?;
    Some(text[start..start + end].to_string())
}

impl ProcessGroup {
    /// The group [`spawn`] created for `child`.
    fn of(child: &Child) -> Self {
        Self(child.id().and_then(|id| i32::try_from(id).ok()))
    }

    fn signal(&self, signal: libc::c_int) {
        if let Some(group) = self.0 {
            // SAFETY: `killpg` only takes integers. The group is the one created in `spawn`.
            unsafe { libc::killpg(group, signal) };
        }
    }

    fn kill(&mut self) {
        self.signal(libc::SIGKILL);
        self.0 = None;
    }
}

impl Drop for ProcessGroup {
    fn drop(&mut self) {
        self.kill();
    }
}

impl JsonProcess {
    pub fn spawn(mut command: Command) -> Result<Self> {
        let mut child = spawn(command.stdin(Stdio::piped()))?;
        let stdout = child.stdout.take().ok_or_else(no_pipes)?;
        let stderr = child.stderr.take().ok_or_else(no_pipes)?;
        Ok(Self {
            group: ProcessGroup::of(&child),
            stdin: child.stdin.take().ok_or_else(no_pipes)?,
            lines: BufReader::new(stdout).lines(),
            child,
            errors: tokio::spawn(keep_end(stderr, None)),
        })
    }

    pub async fn send(&mut self, message: &serde_json::Value) -> Result<()> {
        let mut line = serde_json::to_vec(message)?;
        line.push(b'\n');
        // If the program ended, its own error explains it better: `next` will report it.
        let _ = self.stdin.write_all(&line).await;
        let _ = self.stdin.flush().await;
        Ok(())
    }

    /// The next message. `None` when the program ends. Lines that aren't JSON are skipped.
    pub async fn next(&mut self) -> Result<Option<serde_json::Value>> {
        while let Some(line) = self.lines.next_line().await? {
            if let Ok(message) = serde_json::from_str(&line) {
                return Ok(Some(message));
            }
        }
        Ok(None)
    }

    /// Why the program ended without finishing.
    pub async fn failure(&mut self) -> AppError {
        let status = tokio::time::timeout(EXIT_TIMEOUT, self.child.wait()).await;
        self.group.kill();
        let errors = tokio::time::timeout(EXIT_TIMEOUT, &mut self.errors).await;
        let errors = errors.ok().and_then(Result::ok).unwrap_or_default();
        let detail = match (status, errors.is_empty()) {
            (_, false) => errors,
            (Ok(Ok(status)), true) => format!("the program ended with {status}"),
            _ => "the program stopped answering".to_string(),
        };
        AppError::new(ErrorCode::AgentFailed, detail)
    }

    /// Asks the program to stop, as Ctrl+C does, and gives it a moment to save its work.
    pub async fn interrupt(&mut self) {
        self.group.signal(libc::SIGINT);
        let exit = async {
            // Reading keeps a full pipe from blocking it.
            while let Ok(Some(_)) = self.lines.next_line().await {}
        };
        let _ = tokio::time::timeout(EXIT_TIMEOUT, exit).await;
    }
}
