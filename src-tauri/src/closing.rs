//! Closing the window only puts it away: the assistants go on. Leaving the app asks first if one of
//! them is working.

use std::sync::Arc;
use std::time::Duration;

use dupla_core::app::Dupla;
use dupla_core::error::AppError;
use tauri::{AppHandle, Manager as _};

use crate::{MAIN, dialogs, texts};

/// An assistant that doesn't end can't keep the app open.
const STOP_TIMEOUT: Duration = Duration::from_secs(6);
/// For the interface to keep what the stopped assistants gave back (`src/lib/drafts.ts`).
const SAVE_TIME: Duration = Duration::from_millis(800);
/// The Mac takes about a second to leave the full screen.
const FULLSCREEN_CHECKS: usize = 40;
const FULLSCREEN_CHECK: Duration = Duration::from_millis(100);

/// Whether the app can do `action`, which stops the assistants. Asks if one of them is working. On
/// the main thread.
pub fn can_stop_assistants(app: &AppHandle, body: &str, action: &str) -> bool {
    let working = app.state::<Arc<Dupla>>().working_count();
    working == 0 || dialogs::ask(&texts::quit_title(working), body, action)
}

pub fn is_working(app: &AppHandle) -> bool {
    app.state::<Arc<Dupla>>().working_count() > 0
}

/// Puts the window away and stops the assistants, with time to keep what they did.
pub async fn stop_assistants(app: &AppHandle) {
    if let Some(window) = app.get_window(MAIN) {
        let _ = window.hide();
    }
    let dupla = Arc::clone(&app.state::<Arc<Dupla>>());
    let _ = tokio::time::timeout(STOP_TIMEOUT, dupla.stop_all()).await;
    tokio::time::sleep(SAVE_TIME).await;
}

/// Tells why the app can't start, before it ends. On the main thread.
pub fn tell_start_error(error: &AppError) {
    let (title, body) = texts::start_error(error.code);
    let body = format!("{body}\n\n{}", error.detail);
    dialogs::tell(title, &body, texts::QUIT);
}

/// Puts the window away. The icon of the app brings it back.
pub fn hide_window(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(window) = app.get_window(MAIN) else {
            return;
        };
        // In full screen it has a space of its own, which would stay there, black.
        if window.is_fullscreen().unwrap_or(false) {
            let _ = window.set_fullscreen(false);
            for _ in 0..FULLSCREEN_CHECKS {
                tokio::time::sleep(FULLSCREEN_CHECK).await;
                if !window.is_fullscreen().unwrap_or(false) {
                    break;
                }
            }
            // It still has to finish its movement.
            tokio::time::sleep(FULLSCREEN_CHECK * 5).await;
        }
        let _ = window.hide();
    });
}
