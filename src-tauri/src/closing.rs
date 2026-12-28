//! Closing the window only puts it away: the assistants go on. Leaving the app asks first if one of
//! them is working.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use dupla_core::app::Dupla;
use dupla_core::error::AppError;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSApplication, NSApplicationTerminateReply,
};
use objc2_foundation::NSString;
use tauri::{AppHandle, Manager as _};

use crate::{MAIN, texts};

/// An assistant that doesn't end can't keep the app open.
const STOP_TIMEOUT: Duration = Duration::from_secs(6);
/// For the interface to keep what the stopped assistants gave back (`src/lib/drafts.ts`).
const SAVE_TIME: Duration = Duration::from_millis(800);
/// The Mac takes about a second to leave the full screen.
const FULLSCREEN_CHECKS: usize = 40;
const FULLSCREEN_CHECK: Duration = Duration::from_millis(100);

static APP: OnceLock<AppHandle> = OnceLock::new();

/// Asks before doing `action`, over whatever is on the screen. On the main thread.
fn ask(title: &str, body: &str, action: &str) -> bool {
    let Some(main) = MainThreadMarker::new() else {
        return true;
    };
    let alert = NSAlert::new(main);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(body));
    alert.addButtonWithTitle(&NSString::from_str(action));
    alert.addButtonWithTitle(&NSString::from_str(texts::CANCEL));
    alert.runModal() == NSAlertFirstButtonReturn
}

/// Whether the app can do `action`, which stops the assistants. Asks if one of them is working. On
/// the main thread.
pub fn can_stop_assistants(app: &AppHandle, body: &str, action: &str) -> bool {
    let working = app.state::<Arc<Dupla>>().working_count();
    working == 0 || ask(&texts::quit_title(working), body, action)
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
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let (title, body) = texts::start_error(error.code);
    let alert = NSAlert::new(main);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(&format!("{body}\n\n{}", error.detail)));
    alert.addButtonWithTitle(&NSString::from_str(texts::QUIT));
    alert.runModal();
}

/// Puts the window away. The icon of the Dock brings it back.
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

/// Hears every way to leave the app: the menu, its keys, the Dock and turning off the Mac. The
/// delegate of Tauri doesn't. On the main thread.
pub fn listen(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let Some(delegate) = NSApplication::sharedApplication(main).delegate() else {
        return;
    };
    let delegate: &AnyObject = (*delegate).as_ref();
    let class = std::ptr::from_ref::<AnyClass>(delegate.class()).cast_mut();
    // SAFETY: the class is registered, the function has the signature of its types, and nothing
    // changes if the class already has the method.
    unsafe {
        let method = std::mem::transmute::<
            unsafe extern "C-unwind" fn(
                &AnyObject,
                Sel,
                &NSApplication,
            ) -> NSApplicationTerminateReply,
            Imp,
        >(should_terminate);
        let selector = sel!(applicationShouldTerminate:);
        objc2::ffi::class_addMethod(class, selector, method, c"Q@:@".as_ptr());
    }
}

/// `-[NSApplicationDelegate applicationShouldTerminate:]`
unsafe extern "C-unwind" fn should_terminate(
    _: &AnyObject,
    _: Sel,
    _: &NSApplication,
) -> NSApplicationTerminateReply {
    let Some(app) = APP.get() else {
        return NSApplicationTerminateReply::TerminateNow;
    };
    if app.state::<Arc<Dupla>>().working_count() == 0 {
        return NSApplicationTerminateReply::TerminateNow;
    }
    if !can_stop_assistants(app, texts::QUIT_BODY, texts::QUIT) {
        return NSApplicationTerminateReply::TerminateCancel;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        stop_assistants(&app).await;
        let _ = app.run_on_main_thread(|| {
            if let Some(main) = MainThreadMarker::new() {
                NSApplication::sharedApplication(main).replyToApplicationShouldTerminate(true);
            }
        });
    });
    NSApplicationTerminateReply::TerminateLater
}
