//! Settings for people working on Dupla. They only exist in debug builds: a release build
//! ignores every one of them, so an environment variable can never redirect credentials.

/// Reads `name` in debug builds. Always `None` in release builds.
pub fn setting(name: &str) -> Option<String> {
    if cfg!(debug_assertions) {
        std::env::var(name).ok().filter(|value| !value.is_empty())
    } else {
        None
    }
}

/// Folder for the database, the workspaces and the agents' homes.
pub const DATA_DIR: &str = "DUPLA_DATA_DIR";
/// `https://api.anthropic.com` replacement.
pub const ANTHROPIC_API_URL: &str = "DUPLA_ANTHROPIC_API_URL";
/// Where the feedback goes, instead of `identity::FEEDBACK_URL`.
pub const FEEDBACK_URL: &str = "DUPLA_FEEDBACK_URL";
