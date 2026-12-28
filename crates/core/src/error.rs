use rusqlite::ErrorCode as SqliteCode;
use serde::Serialize;
use ts_rs::TS;

/// What went wrong, for the interface to explain. The wording of each code lives in the
/// interface (`src/copy.ts`); `detail` is technical and only shown on request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    Internal,
    NotFound,
    /// The app is older than its own data.
    DatabaseTooNew,
    /// Its data can't be read, and no copy of it either.
    DatabaseDamaged,
    InvalidUrl,
    /// The file of a project has something wrong.
    ProjectInvalid,
    /// It is for a newer app.
    ProjectUnsupported,
    ProjectNotFound,
    ProgramInstallFailed,
    InvalidFolder,
    FileTooLarge,
    /// Something the person dropped, pasted or chose couldn't be copied.
    AttachmentFailed,
    /// There is another file with that name.
    NameTaken,
    /// The person's notes have more than what the assistant gets.
    InstructionsTooLong,
    ProviderUnreachable,
    SignInTimedOut,
    SignInFailed,
    AgentNotInstalled,
    AgentInstallFailed,
    AgentOutdated,
    AgentNotSignedIn,
    /// The person wrote a path that isn't a folder of this computer.
    AgentFolderNotFound,
    AgentFailed,
    UsageLimitReached,
    /// The automatic review blocked several actions in a row, and the assistant gave up.
    ReviewBlocked,
    TurnInProgress,
    /// What the person accepted to send to the makers of the app didn't get there.
    FeedbackFailed,
}

#[derive(Debug, Clone, Serialize, TS, thiserror::Error)]
#[error("{code:?}: {detail}")]
pub struct AppError {
    pub code: ErrorCode,
    pub detail: String,
}

pub type Result<T, E = AppError> = std::result::Result<T, E>;

impl AppError {
    pub fn new(code: ErrorCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }

    pub fn internal(detail: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::Internal, detail.to_string())
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(error: rusqlite::Error) -> Self {
        match error {
            rusqlite::Error::QueryReturnedNoRows => Self::new(ErrorCode::NotFound, "no rows"),
            error => match error.sqlite_error_code() {
                Some(SqliteCode::DatabaseCorrupt | SqliteCode::NotADatabase) => {
                    Self::new(ErrorCode::DatabaseDamaged, error.to_string())
                }
                _ => Self::internal(error),
            },
        }
    }
}

impl From<std::io::Error> for AppError {
    fn from(error: std::io::Error) -> Self {
        Self::internal(error)
    }
}

impl From<serde_json::Error> for AppError {
    fn from(error: serde_json::Error) -> Self {
        Self::internal(error)
    }
}
