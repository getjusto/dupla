//! Where the person left the window the last time. The Mac remembers it, and brings it back if its
//! screen isn't there anymore.

use objc2_app_kit::NSWindow;
use objc2_foundation::NSString;
use tauri::Window;

/// Puts the window there, and remembers where it goes from now on. On the main thread.
pub fn restore(window: &Window) {
    if let Ok(native) = window.ns_window() {
        // SAFETY: Tauri answers the live window, on the main thread.
        let native = unsafe { &*native.cast::<NSWindow>() };
        let name = NSString::from_str(window.label());
        native.setFrameUsingName(&name);
        native.setFrameAutosaveName(&name);
    }
}
