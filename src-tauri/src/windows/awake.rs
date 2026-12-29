//! Keeps the computer awake while an assistant works. Its screen can turn off.

use std::collections::HashSet;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::sync::{Mutex, PoisonError};

use dupla_core::model::{AgentKind, Chat};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Power::{
    PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest,
};
use windows::Win32::System::SystemServices::POWER_REQUEST_CONTEXT_VERSION;
use windows::Win32::System::Threading::{
    POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
};
use windows::core::{HSTRING, PWSTR};

use crate::texts;

#[derive(Debug, Default)]
pub struct Awake(Mutex<State>);

#[derive(Debug, Default)]
struct State {
    /// Chats with an assistant that goes on by itself.
    working: HashSet<String>,
    /// The computer can sleep again when this is closed.
    request: Option<OwnedHandle>,
}

impl Awake {
    /// Looks at how a chat is now.
    pub fn watch(&self, chat: &Chat) {
        // One that waits for the person can wait while the computer sleeps, and a terminal is open
        // even if nothing happens in it.
        let is_working = chat.running
            && chat.waiting_for.is_none()
            && chat.choice.agent != AgentKind::ClaudeTerminal;
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if is_working {
            state.working.insert(chat.id.clone());
        } else {
            state.working.remove(&chat.id);
        }
        if state.working.is_empty() {
            state.request = None;
        } else if state.request.is_none() {
            state.request = ask()
                .inspect_err(|error| tracing::warn!(%error, "The computer could sleep"))
                .ok();
        }
    }
}

fn ask() -> windows::core::Result<OwnedHandle> {
    let reason = HSTRING::from(texts::AWAKE);
    let context = REASON_CONTEXT {
        Version: POWER_REQUEST_CONTEXT_VERSION,
        Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
        Reason: REASON_CONTEXT_0 {
            SimpleReasonString: PWSTR(reason.as_ptr().cast_mut()),
        },
    };
    // SAFETY: the text lives until it answers, and only this has what it answers.
    unsafe {
        let request = OwnedHandle::from_raw_handle(PowerCreateRequest(&context)?.0);
        PowerSetRequest(HANDLE(request.as_raw_handle()), PowerRequestSystemRequired)?;
        Ok(request)
    }
}
