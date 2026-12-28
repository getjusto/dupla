//! What the interface can do with the browser.

use dupla_core::app::Dupla;
use dupla_core::browser::Browser as _;
use dupla_core::error::{AppError, Result};
use dupla_core::model::{BrowserTab, Viewport};
use tauri::State;
use url::Url;

use super::page::{self, Move};
use super::{Bounds, Tabs, ZoomStep};

/// Where what isn't an address is searched.
const SEARCH: &str = "https://www.google.com/search";

#[tauri::command]
pub fn browser_tabs(tabs: State<'_, Tabs>, chat_id: String) -> Vec<BrowserTab> {
    tabs.tabs(&chat_id)
}

/// Opens a tab with an address, or empty.
#[tauri::command]
pub async fn open_tab(
    tabs: State<'_, Tabs>,
    chat_id: String,
    address: Option<String>,
) -> Result<BrowserTab> {
    let url = address.as_deref().map(typed).transpose()?;
    tabs.open(&chat_id, url, true)
        .await
        .map_err(AppError::internal)
}

#[tauri::command]
pub async fn navigate_tab(tabs: State<'_, Tabs>, id: String, address: String) -> Result<()> {
    let url = typed(&address)?;
    tabs.navigate(&id, url).await.map_err(AppError::internal)
}

#[tauri::command]
pub async fn close_tab(tabs: State<'_, Tabs>, id: String) -> Result<()> {
    tabs.close(&id).await.map_err(AppError::internal)
}

/// The person looks at this tab: the assistant uses it unless it names another.
#[tauri::command]
pub fn select_tab(tabs: State<'_, Tabs>, id: String) {
    tabs.select(&id);
}

/// The chat of these tabs exists now.
#[tauri::command]
pub fn adopt_tabs(tabs: State<'_, Tabs>, from: String, to: String) {
    tabs.adopt(&from, &to);
}

/// Back, forward, load again or stop.
#[tauri::command]
pub async fn move_tab(tabs: State<'_, Tabs>, id: String, movement: Move) -> Result<()> {
    let webview = tabs.webview(&id).map_err(AppError::internal)?;
    if movement == Move::Reload {
        tabs.update(&id, |tab| tab.load_error = None);
    }
    page::go(&webview, movement);
    Ok(())
}

/// The interface shows this tab, and has this space for it.
#[tauri::command]
pub async fn place_tab(tabs: State<'_, Tabs>, id: String, bounds: Bounds) -> Result<()> {
    tabs.place(&id, bounds).map_err(AppError::internal)
}

/// What a page shows now, as JPEG, to put it where the page is while something covers it.
#[tauri::command]
pub async fn photograph_tab(
    tabs: State<'_, Tabs>,
    id: String,
    max_width: u32,
) -> Result<tauri::ipc::Response> {
    tabs.photograph(&id, max_width)
        .await
        .map(tauri::ipc::Response::new)
        .map_err(AppError::internal)
}

/// Something of the interface goes where the browser is, or the panel closed.
#[tauri::command]
pub async fn hide_browser(tabs: State<'_, Tabs>) -> Result<()> {
    tabs.hide().map_err(AppError::internal)
}

#[tauri::command]
pub async fn resize_tab(tabs: State<'_, Tabs>, id: String, viewport: Viewport) -> Result<()> {
    tabs.set_viewport(&id, viewport)
        .await
        .map_err(AppError::internal)
}

/// Opens the panel of the Mac to print a page, which can also save it as PDF.
#[tauri::command]
pub async fn print_tab(tabs: State<'_, Tabs>, id: String) -> Result<()> {
    let webview = tabs.webview(&id).map_err(AppError::internal)?;
    webview.print().map_err(AppError::internal)
}

/// Makes a page look bigger or smaller.
#[tauri::command]
pub async fn zoom_tab(tabs: State<'_, Tabs>, id: String, step: ZoomStep) -> Result<()> {
    tabs.zoom(&id, step).map_err(AppError::internal)
}

/// Goes to the next place of a page that has `text`, or to the one before. Answers whether there
/// is one.
#[tauri::command]
pub async fn find_in_tab(
    tabs: State<'_, Tabs>,
    id: String,
    text: String,
    is_backwards: bool,
) -> Result<bool> {
    let webview = tabs.webview(&id).map_err(AppError::internal)?;
    page::find(&webview, text, is_backwards)
        .await
        .map_err(AppError::internal)
}

#[tauri::command]
pub async fn answer_page_dialog(
    tabs: State<'_, Tabs>,
    id: String,
    accept: bool,
    text: Option<String>,
) -> Result<()> {
    tabs.answer_dialog(&id, accept, text)
        .await
        .map_err(AppError::internal)
}

/// What people write in the address bar: an address, or something to search. After a `?` it always
/// is to search, as in other browsers.
fn typed(text: &str) -> Result<Url> {
    let text = text.trim();
    let words = text.strip_prefix('?').map(str::trim);
    let looks_like_address = words.is_none()
        && !text.contains(char::is_whitespace)
        && (text.contains('.') || text.contains(':'));
    if looks_like_address {
        return Dupla::typed_address(text);
    }
    Url::parse_with_params(SEARCH, [("q", words.unwrap_or(text))]).map_err(AppError::internal)
}
