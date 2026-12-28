//! Writes the types the interface shares with the core to `src/types`.

use std::path::Path;

use dupla_core::error::AppError;
use dupla_core::model::{
    AgentFolder, AgentModel, AgentStatus, AppEvent, AppVersion, ApprovalDecision, ChatMatch,
    FileVersion, LocalProjectInput, McpServer, McpServerInput, ModelChoice, NewSheet, OpenAccess,
    ProjectPreview, Sheet, WorkspaceFile,
};
use ts_rs::TS;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/types/generated");
    // A type that no longer exists must not stay behind.
    std::fs::remove_dir_all(&folder)?;
    AppError::export_all_to(&folder)?;
    AppEvent::export_all_to(&folder)?;
    AppVersion::export_all_to(&folder)?;
    AgentStatus::export_all_to(&folder)?;
    AgentFolder::export_all_to(&folder)?;
    AgentModel::export_all_to(&folder)?;
    ApprovalDecision::export_all_to(&folder)?;
    ChatMatch::export_all_to(&folder)?;
    LocalProjectInput::export_all_to(&folder)?;
    McpServer::export_all_to(&folder)?;
    McpServerInput::export_all_to(&folder)?;
    ModelChoice::export_all_to(&folder)?;
    NewSheet::export_all_to(&folder)?;
    OpenAccess::export_all_to(&folder)?;
    ProjectPreview::export_all_to(&folder)?;
    FileVersion::export_all_to(&folder)?;
    Sheet::export_all_to(&folder)?;
    WorkspaceFile::export_all_to(&folder)?;

    let mut files = std::fs::read_dir(&folder)?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect::<std::io::Result<Vec<String>>>()?;
    files.sort();
    let index: String = files
        .iter()
        .map(|file| format!("export type * from './generated/{file}'\n"))
        .collect();
    std::fs::write(folder.with_file_name("index.ts"), index)?;
    Ok(())
}
