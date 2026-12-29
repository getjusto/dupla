//! Leaving the app. Windows has no Dock to come back to a window that was put away: closing it
//! leaves the app, unless an assistant is working. Then it stays beside the clock.

use tauri::AppHandle;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

use crate::{closing, show_window, texts};

const OPEN: &str = "open";
const QUIT: &str = "quit";

/// Leaves the icon beside the clock. On the main thread.
pub fn listen(app: &AppHandle) {
    if let Err(error) = add_icon(app) {
        tracing::error!(%error, "The app has no icon beside the clock");
    }
}

fn add_icon(app: &AppHandle) -> tauri::Result<()> {
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, OPEN, texts::OPEN, true, None::<&str>)?,
            &MenuItem::with_id(app, QUIT, texts::QUIT, true, None::<&str>)?,
        ],
    )?;
    let builder = TrayIconBuilder::new()
        .tooltip(&app.package_info().name)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            OPEN => show_window(app),
            QUIT => leave(app),
            _ => {}
        })
        .on_tray_icon_event(|icon, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_window(icon.app_handle());
            }
        });
    match app.default_window_icon() {
        Some(icon) => builder.icon(icon.clone()),
        None => builder,
    }
    .build(app)?;
    Ok(())
}

/// The person closed the window.
pub fn close_window(app: &AppHandle) {
    if closing::is_working(app) {
        closing::hide_window(app);
    } else {
        app.exit(0);
    }
}

/// Leaves, once the assistants stopped. Asks first if one is working. On the main thread.
fn leave(app: &AppHandle) {
    if !closing::can_stop_assistants(app, texts::QUIT_BODY, texts::QUIT) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        closing::stop_assistants(&app).await;
        app.exit(0);
    });
}
