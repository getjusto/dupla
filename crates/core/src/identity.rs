//! The product's own name in one place, so a fork can rename it here and in
//! `src-tauri/tauri.conf.json`.

pub const APP_NAME: &str = "Dupla";
/// Stable identifier sent to agents and platforms.
pub const APP_ID: &str = "dupla";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Scheme of the links that open the app (`dupla://install`).
pub const URL_SCHEME: &str = "dupla";
/// Who gets the feedback people send from their chats. A fork needs its own.
pub const FEEDBACK_URL: &str = "https://api.service.getjusto.com/dupla/feedback";
