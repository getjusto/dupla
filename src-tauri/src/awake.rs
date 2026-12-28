//! Keeps the Mac awake while an assistant works. Its screen can turn off.

use std::collections::HashSet;
use std::sync::{Mutex, PoisonError};

use dupla_core::model::{AgentKind, Chat};
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};

use crate::texts;

#[derive(Debug, Default)]
pub struct Awake(Mutex<State>);

#[derive(Debug, Default)]
struct State {
    /// Chats with an assistant that goes on by itself.
    working: HashSet<String>,
    activity: Option<Activity>,
}

#[derive(Debug)]
struct Activity(Retained<ProtocolObject<dyn NSObjectProtocol>>);

// SAFETY: it is only a token that goes back to `NSProcessInfo`, which can be used from any thread.
unsafe impl Send for Activity {}

impl Awake {
    /// Looks at how a chat is now.
    pub fn watch(&self, chat: &Chat) {
        // One that waits for the person can wait while the Mac sleeps, and a terminal is open even
        // if nothing happens in it.
        let is_working = chat.running
            && chat.waiting_for.is_none()
            && chat.choice.agent != AgentKind::ClaudeTerminal;
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if is_working {
            state.working.insert(chat.id.clone());
        } else {
            state.working.remove(&chat.id);
        }
        let process = NSProcessInfo::processInfo();
        match (state.working.is_empty(), state.activity.take()) {
            // SAFETY: it is what `beginActivityWithOptions:reason:` answered, once.
            (true, Some(Activity(token))) => unsafe { process.endActivity(&token) },
            (false, None) => {
                let options = NSActivityOptions::UserInitiated;
                let reason = NSString::from_str(texts::AWAKE);
                let token = process.beginActivityWithOptions_reason(options, &reason);
                state.activity = Some(Activity(token));
            }
            (_, activity) => state.activity = activity,
        }
    }
}
