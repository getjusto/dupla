//! What the keys and the menus of the app do. Its shortcuts also work while a page of the browser
//! has the keyboard, where the interface doesn't hear them: in a Mac they belong to its menu
//! (`native_menu.rs`), and in Windows to each view (`shortcuts.rs`).

use tauri::{AppHandle, Emitter as _, EventTarget, Manager as _};

use crate::browser::popups;
use crate::{MAIN, leaving};

/// Name of the event that tells the interface what was chosen. Its actions are in
/// `src/lib/menu.ts`.
const MENU_EVENT: &str = "menu-action";
pub const CLOSE_TAB: &str = "closeTab";
pub const CLOSE_WINDOW: &str = "closeWindow";
pub const FIND: &str = "find";
/// The same keys, while a page has the keyboard.
const FIND_IN_PAGE: &str = "findInPage";
#[cfg(windows)]
pub const FULL_SCREEN: &str = "fullScreen";
/// These write in the interface: it needs the keyboard.
const WRITING_ACTIONS: [&str; 6] = [
    "newChat",
    "search",
    "files",
    "newTab",
    "address",
    "chooseModel",
];

/// Does what was chosen. `is_in_page` tells who had the keyboard: a page or the interface.
pub fn act(app: &AppHandle, action: &str, is_in_page: bool) {
    if [CLOSE_TAB, CLOSE_WINDOW].contains(&action) && popups::close_focused(app) {
        return;
    }
    if action == CLOSE_WINDOW {
        leaving::close_window(app);
        return;
    }
    #[cfg(windows)]
    if action == FULL_SCREEN {
        if let Some(window) = app.get_window(MAIN) {
            let is_full = window.is_fullscreen().unwrap_or(false);
            let _ = window.set_fullscreen(!is_full);
        }
        return;
    }
    if (action == FIND || WRITING_ACTIONS.contains(&action))
        && let Some(interface) = app.get_webview(MAIN)
    {
        let _ = interface.set_focus();
    }
    let is_find_in_page = action == FIND && is_in_page;
    tell(
        app,
        if is_find_in_page {
            FIND_IN_PAGE
        } else {
            action
        },
    );
}

fn tell(app: &AppHandle, action: &str) {
    if let Err(error) = app.emit_to(EventTarget::webview(MAIN), MENU_EVENT, action) {
        tracing::error!(%error, "Could not tell the interface what was chosen in the menu");
    }
}
