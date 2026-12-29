//! Leaving the app. Closing the window never does it: the icon of the Dock brings it back.

use std::sync::OnceLock;

use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::{NSApplication, NSApplicationTerminateReply};
use tauri::AppHandle;

use crate::closing::{self, can_stop_assistants, stop_assistants};
use crate::texts;

static APP: OnceLock<AppHandle> = OnceLock::new();

/// The person closed the window.
pub fn close_window(app: &AppHandle) {
    closing::hide_window(app);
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
    if !closing::is_working(app) {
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
