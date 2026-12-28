//! Terminals inside the app: the original Claude Code interface and the assistants'
//! installers. A terminal goes on while nobody looks at it, and keeps the end of its output to
//! show it again.

use std::collections::HashMap;
use std::io::{Read as _, Write};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::core::Core;
use crate::error::{AppError, ErrorCode, Result};
use crate::gateway::Access;
use crate::model::{AppEvent, TerminalOutput};

/// Enough to fill the screen again several times.
const MAX_KEPT_BYTES: usize = 256 * 1024;

#[derive(Debug, Default)]
pub struct Terminals {
    open: Mutex<HashMap<String, Terminal>>,
}

struct Terminal {
    /// Distinguishes a terminal from the next one with the same id.
    run: u64,
    master: Box<dyn MasterPty + Send>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    output: Arc<Mutex<Output>>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    /// The gateway accepts the program while it runs.
    _access: Access,
}

/// The end of what a terminal wrote.
#[derive(Debug, Default)]
struct Output {
    bytes: Vec<u8>,
    /// Bytes written before the ones that are kept.
    offset: usize,
}

impl Output {
    fn push(&mut self, bytes: &[u8]) -> TerminalOutput {
        let piece = TerminalOutput {
            offset: self.offset + self.bytes.len(),
            data: STANDARD.encode(bytes),
        };
        self.bytes.extend_from_slice(bytes);
        if self.bytes.len() > 2 * MAX_KEPT_BYTES {
            let excess = self.bytes.len() - MAX_KEPT_BYTES;
            self.bytes.drain(..excess);
            self.offset += excess;
        }
        piece
    }

    fn kept(&self) -> TerminalOutput {
        TerminalOutput {
            offset: self.offset,
            data: STANDARD.encode(&self.bytes),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl std::fmt::Debug for Terminal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Terminal")
            .field("run", &self.run)
            .finish_non_exhaustive()
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.killer.kill();
    }
}

fn size(columns: u16, rows: u16) -> PtySize {
    PtySize {
        cols: columns.max(20),
        rows: rows.max(5),
        pixel_width: 0,
        pixel_height: 0,
    }
}

impl Terminals {
    fn open(&self) -> MutexGuard<'_, HashMap<String, Terminal>> {
        lock(&self.open)
    }

    /// Looks at a terminal that is already open. Answers what it wrote so far.
    pub fn attach(&self, id: &str, columns: u16, rows: u16) -> Option<TerminalOutput> {
        self.resize(id, columns, rows);
        let open = self.open();
        let output = lock(&open.get(id)?.output).kept();
        Some(output)
    }

    /// Starts `command` in the terminal `id`, replacing the one that was there.
    pub fn start(
        self: &Arc<Self>,
        core: &Arc<Core>,
        id: &str,
        command: CommandBuilder,
        access: Access,
        columns: u16,
        rows: u16,
    ) -> Result<()> {
        let failed =
            |error: anyhow::Error| AppError::new(ErrorCode::AgentFailed, error.to_string());
        let pair = native_pty_system()
            .openpty(size(columns, rows))
            .map_err(failed)?;
        let mut child = pair.slave.spawn_command(command).map_err(failed)?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(failed)?;
        let writer = pair.master.take_writer().map_err(failed)?;

        let output = Arc::new(Mutex::new(Output::default()));
        let run = {
            let mut open = self.open();
            let run = open.get(id).map_or(1, |terminal| terminal.run + 1);
            open.insert(
                id.to_string(),
                Terminal {
                    run,
                    master: pair.master,
                    writer: Arc::new(Mutex::new(writer)),
                    output: Arc::clone(&output),
                    killer: child.clone_killer(),
                    _access: access,
                },
            );
            run
        };
        core.set_running(id, true);
        let (terminals, core, id) = (Arc::clone(self), Arc::clone(core), id.to_string());
        // A thread of its own: reading a terminal blocks.
        std::thread::spawn(move || {
            let mut buffer = [0_u8; 16 * 1024];
            while let Ok(read @ 1..) = reader.read(&mut buffer) {
                let piece = lock(&output).push(&buffer[..read]);
                core.host.emit(AppEvent::TerminalOutput {
                    chat_id: id.clone(),
                    output: piece,
                });
            }
            let _ = child.wait();
            let ended = {
                let mut open = terminals.open();
                let is_current = open.get(&id).is_some_and(|terminal| terminal.run == run);
                is_current.then(|| open.remove(&id))
            };
            if ended.is_some() {
                core.set_running(&id, false);
                core.host.emit(AppEvent::TerminalExited { chat_id: id });
            }
        });
        Ok(())
    }

    pub fn write(&self, id: &str, text: &str) -> Result<()> {
        // Not under the lock of every terminal: a program that stops reading blocks the write.
        let writer = self
            .open()
            .get(id)
            .map(|terminal| Arc::clone(&terminal.writer));
        if let Some(writer) = writer {
            let mut writer = lock(&writer);
            writer.write_all(text.as_bytes())?;
            writer.flush()?;
        }
        Ok(())
    }

    pub fn resize(&self, id: &str, columns: u16, rows: u16) {
        if let Some(terminal) = self.open().get(id)
            && let Err(error) = terminal.master.resize(size(columns, rows))
        {
            tracing::warn!(%error, "Could not resize a terminal");
        }
    }

    pub fn close(&self, core: &Core, id: &str) {
        let closed = self.open().remove(id);
        if closed.is_some() {
            core.set_running(id, false);
        }
    }
}
