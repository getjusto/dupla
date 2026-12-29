//! The keys that work anywhere in the window, also while a page of the browser has the keyboard,
//! where the interface doesn't hear them. In a Mac they belong to the menu of the app
//! (`native_menu.rs`), which Windows doesn't have.

use tauri::{Manager as _, Webview, Window};
use webview2_com::AcceleratorKeyPressedEventHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
    COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN, COREWEBVIEW2_PHYSICAL_KEY_STATUS,
    ICoreWebView2Settings3,
};
use windows::Win32::Foundation::{E_POINTER, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VIRTUAL_KEY, VK_0, VK_ADD, VK_CONTROL, VK_F5, VK_F11, VK_LEFT, VK_MENU,
    VK_NUMPAD0, VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PLUS, VK_RIGHT, VK_SHIFT, VK_SUBTRACT,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{SC_KEYMENU, WM_SYSCOMMAND};
use windows::core::Interface as _;

use crate::{MAIN, menu};

/// What was pressed along with a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum With {
    Nothing,
    Control,
    ControlShift,
    Alt,
    Other,
}

/// The action of `src/lib/menu.ts` for a key.
fn action_of(key: VIRTUAL_KEY, with: With) -> Option<&'static str> {
    let letter = u8::try_from(key.0).ok().map(char::from);
    Some(match (with, letter, key) {
        (With::Control, Some('N'), _) => "newChat",
        (With::Control, Some('T'), _) => "newTab",
        (With::Control, Some('P'), _) => "print",
        (With::Control, Some('W'), _) => menu::CLOSE_TAB,
        (With::ControlShift, Some('W'), _) => menu::CLOSE_WINDOW,
        (With::Control, Some('K'), _) => "search",
        (With::Control, Some('F'), _) => menu::FIND,
        (With::Control, Some('B'), _) => "toggleSidebar",
        (With::Control, Some('J'), _) => "togglePanel",
        (With::ControlShift, Some('J'), _) => "widenPanel",
        (With::ControlShift, Some('A'), _) => "files",
        (With::ControlShift, Some('M'), _) => "chooseModel",
        (With::Control, Some('L'), _) => "address",
        (With::Control, Some('R'), _) | (With::Nothing, _, VK_F5) => "reload",
        (With::Alt, _, VK_LEFT) => "back",
        (With::Alt, _, VK_RIGHT) => "forward",
        (With::Control, _, VK_OEM_COMMA) => "settings",
        (With::Control | With::ControlShift, _, VK_OEM_PLUS) | (With::Control, _, VK_ADD) => {
            "zoomIn"
        }
        (With::Control, _, VK_OEM_MINUS | VK_SUBTRACT) => "zoomOut",
        (With::Control, _, VK_0 | VK_NUMPAD0) => "zoomReset",
        (With::Nothing, _, VK_F11) => menu::FULL_SCREEN,
        _ => return None,
    })
}

fn with() -> With {
    // SAFETY: it only reads a state. The highest bit says that it is down.
    let is_down = |key: VIRTUAL_KEY| unsafe { GetKeyState(i32::from(key.0)) } < 0;
    match (is_down(VK_CONTROL), is_down(VK_SHIFT), is_down(VK_MENU)) {
        (false, false, false) => With::Nothing,
        (true, false, false) => With::Control,
        (true, true, false) => With::ControlShift,
        (false, false, true) => With::Alt,
        // With the last two together, some keyboards write a character.
        _ => With::Other,
    }
}

/// Alt alone, or F10, opens the menu bar of a window. This one has none: everything in it would
/// wait for another key, which would be lost. Alt with the space bar still opens its own menu. On
/// the main thread.
pub fn ignore_menu_key(window: &Window) -> tauri::Result<()> {
    let window = HWND(window.hwnd()?.0);
    // SAFETY: the window is alive and this is its thread. What hears its messages keeps nothing.
    let is_heard = unsafe { SetWindowSubclass(window, Some(hear_message), 1, 0) };
    if !is_heard.as_bool() {
        tracing::warn!("Alt alone will stop the window");
    }
    Ok(())
}

unsafe extern "system" fn hear_message(
    window: HWND,
    message: u32,
    command: WPARAM,
    key: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    // Windows uses the last four bits of the command for itself.
    let is_menu_key = message == WM_SYSCOMMAND && command.0 & 0xFFF0 == SC_KEYMENU as usize;
    if is_menu_key && key.0 == 0 {
        return LRESULT(0);
    }
    // SAFETY: the same message, for who heard it before.
    unsafe { DefSubclassProc(window, message, command, key) }
}

/// Hears the keys in a view, and turns off the ones that belong to a browser.
pub fn listen(webview: &Webview) -> tauri::Result<()> {
    let app = webview.app_handle().clone();
    let is_page = webview.label() != MAIN;
    webview.with_webview(move |platform| {
        let pressed = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, key| {
            let key = key.ok_or(E_POINTER)?;
            let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
            let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
            let mut code = 0;
            // SAFETY: plain properties, read on the main thread.
            unsafe {
                key.KeyEventKind(&mut kind)?;
                key.VirtualKey(&mut code)?;
                key.PhysicalKeyStatus(&mut status)?;
            }
            let is_down = kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN;
            if !is_down {
                return Ok(());
            }
            let code = VIRTUAL_KEY(u16::try_from(code).unwrap_or_default());
            if let Some(action) = action_of(code, with()) {
                // SAFETY: as above.
                unsafe { key.SetHandled(true) }?;
                // One that stays down asks once.
                if !status.WasKeyDown.as_bool() {
                    let app = app.clone();
                    // Later: WebView2 waits for this to end.
                    tauri::async_runtime::spawn(async move {
                        let main = app.clone();
                        let _ = main.run_on_main_thread(move || menu::act(&app, action, is_page));
                    });
                }
            }
            Ok(())
        }));
        let controller = platform.controller();
        // SAFETY: Tauri answers the live controller, on the main thread. WebView2 keeps the
        // handler while the view is alive.
        let listening = unsafe {
            controller
                .CoreWebView2()
                .and_then(|view| view.Settings())
                .and_then(|settings| settings.cast::<ICoreWebView2Settings3>())
                .and_then(|settings| settings.SetAreBrowserAcceleratorKeysEnabled(false))
                .and_then(|()| controller.add_AcceleratorKeyPressed(&pressed, &mut 0))
        };
        if let Err(error) = listening {
            tracing::error!(%error, "The keys of the app won't work in a view");
        }
    })
}
