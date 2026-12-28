//! The few texts outside the interface and `prompts`. Everything else people read is in
//! `src/copy.ts`.

/// Told to an assistant that takes over a chat from another one.
pub const EARLIER_CONVERSATION_NOTE: &str = "You are taking over this chat from another assistant. \
    Use the earlier conversation below as context: don't repeat it, and don't redo actions marked \
    [done: ...].";

/// Sent to the assistant when the person asks it to finish an answer that was cut.
pub const CONTINUE_MESSAGE: &str = "Your last answer was cut off. Continue from where it stopped.";

/// Title of a chat before its first message.
pub const NEW_CHAT_TITLE: &str = "Nuevo chat";
