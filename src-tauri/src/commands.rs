//! What the interface can ask for. `src/lib/app.ts` has the same list with types.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use dupla_core::app::Dupla;
use dupla_core::error::{AppError, Result};
use dupla_core::files;
use dupla_core::model::{
    AgentFolder, AgentKind, AgentModel, AgentStatus, AppVersion, ApprovalDecision, Chat, ChatItem,
    ChatMatch, FileVersion, InstallLink, LocalProjectInput, McpServer, McpServerInput, ModelChoice,
    NewSheet, OpenAccess, ProjectPreview, Sheet, TerminalOutput, Workspace, WorkspaceFile,
};
use rfd::AsyncFileDialog;
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Manager as _, State, Webview};
use tauri_plugin_opener::OpenerExt as _;
use uuid::Uuid;

use crate::browser::Tabs;
use crate::editing::{self, Edit};
use crate::updates::{self, Updates};
use crate::{Arrivals, finder, leaving, printing};

type App<'a> = State<'a, Arc<Dupla>>;

/// The interface is listening: shows what opened the app.
#[tauri::command]
pub fn ready(app: App<'_>, arrivals: State<'_, Arrivals>) {
    for arrival in arrivals.take() {
        crate::open(&app, &arrival);
    }
}

/// Puts the window away, as its red button does.
#[tauri::command]
pub fn close_window(app: AppHandle) {
    leaving::close_window(&app);
}

// The app itself.

#[tauri::command]
pub fn app_version(app: AppHandle, updates: State<'_, Updates>) -> AppVersion {
    AppVersion {
        version: app.package_info().version.to_string(),
        update: updates.state(),
    }
}

#[tauri::command]
pub async fn check_app_update(app: AppHandle) {
    updates::look(&app).await;
}

/// Changes to the new version now, without waiting for the person to leave.
#[tauri::command]
pub async fn restart_to_update(app: AppHandle) {
    updates::restart(&app);
}

// Workspaces.

#[tauri::command]
pub fn workspaces(app: App<'_>) -> Result<Vec<Workspace>> {
    app.workspaces()
}

#[tauri::command]
pub async fn open_workspace(app: App<'_>, id: String) -> Result<Workspace> {
    app.open_workspace(&id)
}

#[tauri::command]
pub fn create_local_project(app: App<'_>, input: LocalProjectInput) -> Result<Workspace> {
    app.create_local_project(&input)
}

#[tauri::command]
pub fn update_local_project(
    app: App<'_>,
    id: String,
    input: LocalProjectInput,
) -> Result<Workspace> {
    app.update_local_project(&id, &input)
}

#[tauri::command]
pub fn save_mcp_server(
    app: App<'_>,
    workspace_id: String,
    input: McpServerInput,
) -> Result<McpServer> {
    app.save_mcp_server(&workspace_id, &input)
}

#[tauri::command]
pub fn remove_mcp_server(app: App<'_>, workspace_id: String, server_id: String) -> Result<()> {
    app.remove_mcp_server(&workspace_id, &server_id)
}

#[tauri::command]
pub fn connect_mcp_server(app: App<'_>, workspace_id: String, server_id: String) -> Result<()> {
    app.connect_mcp_server(&workspace_id, &server_id)
}

#[tauri::command]
pub fn disconnect_mcp_server(app: App<'_>, workspace_id: String, server_id: String) -> Result<()> {
    app.disconnect_mcp_server(&workspace_id, &server_id)
}

#[tauri::command]
pub fn cancel_mcp_setup(app: App<'_>, workspace_id: String, server_id: String) {
    app.cancel_mcp_setup(&workspace_id, &server_id);
}

#[tauri::command]
pub async fn remove_workspace(
    app: App<'_>,
    tabs: State<'_, Tabs>,
    id: String,
) -> Result<Option<OpenAccess>> {
    let open = app.remove_workspace(&id).await?;
    // The workspace is gone: what stays of its pages doesn't change that.
    if let Err(error) = tabs.forget_workspace(&id).await {
        tracing::warn!(%error, "Could not delete the sessions of a workspace");
    }
    Ok(open)
}

// Projects.

#[tauri::command]
pub fn read_link(link: String) -> Result<InstallLink> {
    Dupla::read_link(&link)
}

#[tauri::command]
pub async fn preview_project(app: App<'_>, link: InstallLink) -> Result<ProjectPreview> {
    app.preview_project(&link).await
}

#[tauri::command]
pub async fn install_project(app: App<'_>, link: InstallLink) -> Result<Workspace> {
    app.install_project(&link).await
}

#[tauri::command]
pub async fn connect_project(app: App<'_>, id: String) -> Result<()> {
    app.connect_project(&id);
    Ok(())
}

#[tauri::command]
pub async fn change_project_account(app: App<'_>, id: String) -> Result<()> {
    app.change_project_account(&id);
    Ok(())
}

#[tauri::command]
pub fn cancel_project_setup(app: App<'_>, id: String) {
    app.cancel_project_setup(&id);
}

// Assistants.

#[tauri::command]
pub async fn agent_status(app: App<'_>, agent: AgentKind) -> Result<AgentStatus> {
    app.agent_status(agent).await
}

#[tauri::command]
pub async fn agent_folders(app: App<'_>, agent: AgentKind) -> Result<Vec<AgentFolder>> {
    app.agent_folders(agent)
}

#[tauri::command]
pub async fn choose_agent_folder(app: App<'_>, agent: AgentKind, path: String) -> Result<()> {
    app.choose_agent_folder(agent, &path).await
}

#[tauri::command]
pub async fn activate_agent(app: App<'_>, agent: AgentKind) -> Result<()> {
    app.activate_agent(agent);
    Ok(())
}

#[tauri::command]
pub async fn change_agent_account(app: App<'_>, agent: AgentKind) -> Result<()> {
    app.change_agent_account(agent);
    Ok(())
}

#[tauri::command]
pub async fn update_agent(app: App<'_>, agent: AgentKind) -> Result<()> {
    app.update_agent(agent);
    Ok(())
}

#[tauri::command]
pub async fn cancel_agent_setup(app: App<'_>, agent: AgentKind) -> Result<()> {
    app.cancel_agent_setup(agent);
    Ok(())
}

#[tauri::command]
pub async fn agent_models(app: App<'_>, agent: AgentKind) -> Result<Vec<AgentModel>> {
    app.agent_models(agent).await
}

// Chats.

#[tauri::command]
pub fn chats(app: App<'_>, workspace_id: String) -> Result<Vec<Chat>> {
    app.chats(&workspace_id)
}

#[tauri::command]
pub async fn search_chats(
    app: App<'_>,
    workspace_id: String,
    search: String,
) -> Result<Vec<ChatMatch>> {
    app.search_chats(&workspace_id, &search)
}

#[tauri::command]
pub fn create_chat(app: App<'_>, workspace_id: String, choice: ModelChoice) -> Result<Chat> {
    app.create_chat(&workspace_id, &choice)
}

#[tauri::command]
pub async fn choose_model(app: App<'_>, id: String, choice: ModelChoice) -> Result<Chat> {
    app.choose_model(&id, &choice)
}

#[tauri::command]
pub fn rename_chat(app: App<'_>, id: String, title: String) -> Result<Chat> {
    app.rename_chat(&id, &title)
}

#[tauri::command]
pub async fn delete_chat(app: App<'_>, id: String) -> Result<()> {
    app.delete_chat(&id).await
}

/// Chats that can still come back.
#[tauri::command]
pub fn deleted_chats(app: App<'_>, workspace_id: String) -> Result<Vec<Chat>> {
    app.deleted_chats(&workspace_id)
}

#[tauri::command]
pub async fn restore_chat(app: App<'_>, id: String) -> Result<Chat> {
    app.restore_chat(&id)
}

/// Deletes a chat for good.
#[tauri::command]
pub async fn erase_chat(app: App<'_>, id: String) -> Result<()> {
    app.erase_chat(&id).await
}

#[tauri::command]
pub fn chat_items(app: App<'_>, chat_id: String) -> Result<Vec<ChatItem>> {
    app.chat_items(&chat_id)
}

#[tauri::command]
pub async fn send_message(
    app: App<'_>,
    chat_id: String,
    text: String,
    attachments: Vec<String>,
) -> Result<()> {
    app.send_message(&chat_id, &text, &attachments).await
}

#[tauri::command]
pub async fn resume_turn(app: App<'_>, chat_id: String, attachments: Vec<String>) -> Result<()> {
    app.resume_turn(&chat_id, &attachments).await
}

#[tauri::command]
pub fn stop_turn(app: App<'_>, chat_id: String) {
    app.stop_turn(&chat_id);
}

#[tauri::command]
pub fn decide(app: App<'_>, item_id: String, decision: ApprovalDecision) -> Result<()> {
    app.decide(&item_id, decision)
}

/// `answers` is `None` when the person closes the question.
#[tauri::command]
pub async fn answer(
    app: App<'_>,
    item_id: String,
    answers: Option<HashMap<String, Vec<String>>>,
) -> Result<()> {
    app.answer(&item_id, answers).await
}

// Attachments.

#[tauri::command]
pub async fn create_attachment(
    app: App<'_>,
    workspace_id: String,
    inside: Option<String>,
    name: String,
    is_folder: bool,
) -> Result<String> {
    app.create_attachment(&workspace_id, inside.as_deref(), &name, is_folder)
}

/// Adds the bytes of the call to an attachment. What it goes to is in the headers, in base64
/// because they only take ASCII.
#[tauri::command]
pub async fn write_attachment(app: App<'_>, request: Request<'_>) -> Result<()> {
    let header = |name: &str| {
        let value = request.headers().get(name).map(|value| value.as_bytes());
        let value = STANDARD.decode(value.unwrap_or_default());
        String::from_utf8(value.map_err(AppError::internal)?).map_err(AppError::internal)
    };
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err(AppError::internal("an attachment needs its bytes"));
    };
    app.write_attachment(&header("workspace")?, &header("path")?, bytes)
}

#[tauri::command]
pub async fn finish_attachment(app: App<'_>, workspace_id: String, path: String) -> Result<String> {
    app.finish_attachment(&workspace_id, &path).await
}

// Terminals.

#[tauri::command]
pub async fn open_terminal(
    app: App<'_>,
    chat_id: String,
    columns: u16,
    rows: u16,
) -> Result<TerminalOutput> {
    app.open_terminal(&chat_id, columns, rows).await
}

#[tauri::command]
pub async fn write_terminal(app: App<'_>, id: String, text: String) -> Result<()> {
    app.write_terminal(&id, &text)
}

#[tauri::command]
pub fn resize_terminal(app: App<'_>, id: String, columns: u16, rows: u16) {
    app.resize_terminal(&id, columns, rows);
}

// Files.

#[tauri::command]
pub async fn files(app: App<'_>, workspace_id: String) -> Result<Vec<WorkspaceFile>> {
    app.files(&workspace_id)
}

#[tauri::command]
pub async fn read_file(
    app: App<'_>,
    workspace_id: String,
    path: String,
) -> Result<tauri::ipc::Response> {
    app.read_file(&workspace_id, &path)
        .map(tauri::ipc::Response::new)
}

/// What a document of the workspace looks like, in a PNG of up to `size` points on each side.
#[tauri::command]
pub async fn thumbnail(
    app: App<'_>,
    workspace_id: String,
    path: String,
    size: f64,
) -> Result<tauri::ipc::Response> {
    let path = app.document_path(&workspace_id, &path)?;
    let png = finder::thumbnail(&path, size.clamp(16.0, 2000.0)).await?;
    Ok(tauri::ipc::Response::new(png))
}

/// Opens a document of the workspace with the app the person uses for its type.
#[tauri::command]
pub async fn open_file(
    handle: AppHandle,
    app: App<'_>,
    workspace_id: String,
    path: String,
) -> Result<()> {
    let path = app.document_path(&workspace_id, &path)?;
    handle
        .opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(AppError::internal)
}

/// A new folder in another one of the results. Answers its path.
#[tauri::command]
pub async fn create_folder(
    app: App<'_>,
    workspace_id: String,
    inside: String,
    name: String,
) -> Result<String> {
    app.create_folder(&workspace_id, &inside, &name)
}

#[tauri::command]
pub async fn move_files(
    app: App<'_>,
    workspace_id: String,
    paths: Vec<String>,
    inside: String,
) -> Result<Vec<String>> {
    app.move_files(&workspace_id, &paths, &inside)
}

/// Copies files the person sent to a folder of the results. Answers the new paths.
#[tauri::command]
pub async fn keep_files(
    app: App<'_>,
    workspace_id: String,
    paths: Vec<String>,
    inside: String,
) -> Result<Vec<String>> {
    app.keep_files(&workspace_id, &paths, &inside)
}

#[tauri::command]
pub async fn rename_file(
    app: App<'_>,
    workspace_id: String,
    path: String,
    name: String,
) -> Result<String> {
    app.rename_file(&workspace_id, &path, &name)
}

/// A part of a long file, such as a video. Empty when it ended.
#[tauri::command]
pub async fn read_part(
    app: App<'_>,
    workspace_id: String,
    path: String,
    version: Option<String>,
    start: u64,
    length: u64,
) -> Result<tauri::ipc::Response> {
    app.read_part(&workspace_id, &path, version.as_deref(), start, length)
        .map(tauri::ipc::Response::new)
}

/// The sheets of a workbook, or of how it was in a `version`.
#[tauri::command]
pub async fn read_sheets(
    app: App<'_>,
    workspace_id: String,
    path: String,
    version: Option<String>,
) -> Result<Vec<Sheet>> {
    app.read_sheets(&workspace_id, &path, version.as_deref())
        .await
}

/// A document of Word, as a page.
#[tauri::command]
pub async fn read_document(
    app: App<'_>,
    workspace_id: String,
    path: String,
    version: Option<String>,
) -> Result<String> {
    app.read_document(&workspace_id, &path, version.as_deref())
        .await
}

/// Opens the panel of the Mac to print `html`, a page complete by itself.
#[tauri::command]
pub async fn print_page(handle: AppHandle, html: String) -> Result<()> {
    printing::print(&handle, html, None).await.map(drop)
}

/// Leaves `html` in the files as a PDF. Answers its path.
#[tauri::command]
pub async fn save_pdf(
    handle: AppHandle,
    app: App<'_>,
    workspace_id: String,
    name: String,
    html: String,
) -> Result<String> {
    // With a name of its own: nobody sees half of it.
    let part = app
        .downloads(&workspace_id)?
        .join(Uuid::new_v4().to_string());
    let made = printing::print(&handle, html, Some(part.clone())).await;
    let kept = match made {
        Ok(true) => app.keep_made(&workspace_id, &part, &format!("{name}.pdf")),
        Ok(false) => Err(AppError::internal("the system couldn't make the PDF")),
        Err(error) => Err(error),
    };
    if kept.is_err() {
        let _ = std::fs::remove_file(part);
    }
    kept
}

/// Leaves a workbook of Excel in the files. Answers its path.
#[tauri::command]
pub async fn save_workbook(
    app: App<'_>,
    workspace_id: String,
    name: String,
    sheets: Vec<NewSheet>,
) -> Result<String> {
    app.save_workbook(&workspace_id, &name, &sheets)
}

/// How a file was before, the last one first.
#[tauri::command]
pub async fn file_versions(
    app: App<'_>,
    workspace_id: String,
    path: String,
) -> Result<Vec<FileVersion>> {
    app.file_versions(&workspace_id, &path)
}

#[tauri::command]
pub async fn read_version(
    app: App<'_>,
    workspace_id: String,
    path: String,
    id: String,
) -> Result<tauri::ipc::Response> {
    app.read_version(&workspace_id, &path, &id)
        .map(tauri::ipc::Response::new)
}

/// Leaves a file as it was. Answers the version it had, to go back to it.
#[tauri::command]
pub async fn restore_version(
    app: App<'_>,
    workspace_id: String,
    path: String,
    id: String,
) -> Result<String> {
    app.restore_version(&workspace_id, &path, &id)
}

/// Brings back files that an assistant deleted. Answers their paths.
#[tauri::command]
pub async fn recover_files(
    app: App<'_>,
    workspace_id: String,
    paths: Vec<String>,
) -> Result<Vec<String>> {
    app.recover_files(&workspace_id, &paths)
}

/// Puts files in the Trash. Answers the id to undo it.
#[tauri::command]
pub async fn delete_files(
    app: App<'_>,
    workspace_id: String,
    paths: Vec<String>,
) -> Result<String> {
    app.delete_files(&workspace_id, &paths)
}

#[tauri::command]
pub async fn undo_deletion(app: App<'_>, id: String) -> Result<()> {
    app.undo_deletion(&id)
}

/// The real paths of files and folders of a workspace.
fn real_paths(app: &App<'_>, workspace_id: &str, paths: &[String]) -> Result<Vec<PathBuf>> {
    let real = paths.iter().map(|path| app.file_path(workspace_id, path));
    real.collect()
}

/// Copies files and folders to the person's downloads. Answers the names they have there.
#[tauri::command]
pub async fn download_files(
    handle: AppHandle,
    app: App<'_>,
    workspace_id: String,
    paths: Vec<String>,
) -> Result<Vec<String>> {
    let downloads = handle.path().download_dir().map_err(AppError::internal)?;
    finder::copy_to(&real_paths(&app, &workspace_id, &paths)?, &downloads)
}

/// Shows in Finder something that was just downloaded.
#[tauri::command]
pub async fn reveal_download(handle: AppHandle, name: String) -> Result<()> {
    let downloads = handle.path().download_dir().map_err(AppError::internal)?;
    let path = files::resolve_inside(&downloads, &name)?;
    let opener = handle.opener();
    opener.reveal_item_in_dir(path).map_err(AppError::internal)
}

/// Leaves files in the clipboard, as Finder does.
#[tauri::command]
pub async fn copy_files(app: App<'_>, workspace_id: String, paths: Vec<String>) -> Result<()> {
    finder::copy(&real_paths(&app, &workspace_id, &paths)?)
}

#[tauri::command]
pub async fn share_files(
    webview: Webview,
    app: App<'_>,
    workspace_id: String,
    paths: Vec<String>,
) -> Result<()> {
    finder::share(&webview, real_paths(&app, &workspace_id, &paths)?)
}

/// The person starts to drag files or folders of the workspace. Ends when they let them go.
#[tauri::command]
pub async fn drag_files(
    webview: Webview,
    app: App<'_>,
    workspace_id: String,
    paths: Vec<String>,
) -> Result<()> {
    finder::drag(&webview, real_paths(&app, &workspace_id, &paths)?).await
}

/// Shows a file of the workspace in Finder, or what is in a folder.
#[tauri::command]
pub async fn reveal_file(
    handle: AppHandle,
    app: App<'_>,
    workspace_id: String,
    path: String,
) -> Result<()> {
    let path = app.file_path(&workspace_id, &path)?;
    let opener = handle.opener();
    if path.is_dir() {
        opener.open_path(path.to_string_lossy(), None::<&str>)
    } else {
        opener.reveal_item_in_dir(path)
    }
    .map_err(AppError::internal)
}

/// Copies a file of the workspace where the person chooses. Tauri's own plugin for this changes
/// the dialogs of every page of the browser.
#[tauri::command]
pub async fn save_copy(
    webview: Webview,
    app: App<'_>,
    workspace_id: String,
    path: String,
) -> Result<()> {
    let name = path.rsplit('/').next().unwrap_or(&path);
    let mut dialog = AsyncFileDialog::new().set_file_name(name);
    if let Ok(downloads) = webview.path().download_dir() {
        dialog = dialog.set_directory(downloads);
    }
    if cfg!(windows) {
        // Without a window to belong to, it can end behind the app.
        dialog = dialog.set_parent(&webview.window());
        // Windows hides what a name ends with, so people don't write it: this adds it for them.
        if let Some((_, ending)) = name.rsplit_once('.') {
            dialog = dialog.add_filter(ending.to_uppercase(), &[ending]);
        }
    }
    match dialog.save_file().await {
        Some(target) => app.copy_file(&workspace_id, &path, target.path()),
        None => Ok(()),
    }
}

/// Does what the Edit menu does with the text of the interface, or of a page.
#[tauri::command]
pub async fn edit(
    webview: Webview,
    tabs: State<'_, Tabs>,
    edit: Edit,
    tab_id: Option<String>,
) -> Result<()> {
    match tab_id {
        Some(id) => tabs.edit(&id, edit).map_err(AppError::internal),
        None => editing::edit(&webview, edit),
    }
}

/// Other ways to write a word of `text`. None if it is right.
#[tauri::command]
pub async fn corrections(
    webview: Webview,
    text: String,
    start: usize,
    length: usize,
) -> Result<Vec<String>> {
    editing::corrections(&webview, text, start, length).await
}

#[tauri::command]
pub fn open_web(handle: AppHandle, url: String) -> Result<()> {
    let url = Dupla::web_address(&url)?;
    handle
        .opener()
        .open_url(url, None::<&str>)
        .map_err(AppError::internal)
}

#[tauri::command]
pub fn instructions(app: App<'_>, workspace_id: String) -> Result<String> {
    app.instructions(&workspace_id)
}

#[tauri::command]
pub fn set_instructions(app: App<'_>, workspace_id: String, text: String) -> Result<()> {
    app.set_instructions(&workspace_id, &text)
}

// Preferences of the interface.

#[tauri::command]
pub fn preference(app: App<'_>, name: String) -> Result<Option<String>> {
    app.preference(&name)
}

#[tauri::command]
pub fn set_preference(app: App<'_>, name: String, value: String) -> Result<()> {
    app.set_preference(&name, &value)
}
