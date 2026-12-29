//! Where the person left the window the last time. Windows only remembers it for who asks: it is
//! kept in a file of the app.

use std::path::PathBuf;

use tauri::{Manager as _, Window, WindowEvent};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowPlacement, SW_SHOWMAXIMIZED, SW_SHOWNORMAL, SetWindowPlacement, WINDOWPLACEMENT,
};

const FILE: &str = "window.json";

/// The sides of the window when it doesn't fill the screen, and whether it does.
type Place = ([i32; 4], bool);

fn file(window: &Window) -> Option<PathBuf> {
    let folder = window.path().app_local_data_dir().ok()?;
    Some(folder.join(FILE))
}

/// Puts the window there, and remembers where it goes from now on. On the main thread.
pub fn restore(window: &Window) {
    let place = file(window)
        .and_then(|file| std::fs::read(file).ok())
        .and_then(|place| serde_json::from_slice::<Place>(&place).ok());
    if let (Some(([left, top, right, bottom], fills_screen)), Ok(native)) = (place, window.hwnd()) {
        let place = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            showCmd: if fills_screen {
                SW_SHOWMAXIMIZED
            } else {
                SW_SHOWNORMAL
            }
            .0
            .cast_unsigned(),
            ptMaxPosition: POINT { x: -1, y: -1 },
            rcNormalPosition: RECT {
                left,
                top,
                right,
                bottom,
            },
            ..Default::default()
        };
        // SAFETY: the window is alive, and this is its thread. Windows brings it to a screen that
        // is there.
        if let Err(error) = unsafe { SetWindowPlacement(HWND(native.0), &place) } {
            tracing::warn!(%error, "The window isn't where it was");
        }
    }
    let remembered = window.clone();
    window.on_window_event(move |event| {
        let has_changed = matches!(
            event,
            WindowEvent::CloseRequested { .. } | WindowEvent::Focused(false)
        );
        if has_changed && let Err(error) = remember(&remembered) {
            tracing::warn!(%error, "Could not remember where the window is");
        }
    });
}

fn remember(window: &Window) -> Result<(), Box<dyn std::error::Error>> {
    let mut place = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: the window is alive, and the structure says its size.
    unsafe { GetWindowPlacement(HWND(window.hwnd()?.0), &mut place) }?;
    let sides = place.rcNormalPosition;
    let place: Place = (
        [sides.left, sides.top, sides.right, sides.bottom],
        place.showCmd == SW_SHOWMAXIMIZED.0.cast_unsigned(),
    );
    if let Some(file) = file(window) {
        std::fs::write(file, serde_json::to_vec(&place)?)?;
    }
    Ok(())
}
