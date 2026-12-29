//! The questions of the app over whatever is on the screen.

use objc2::MainThreadMarker;
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn};
use objc2_foundation::NSString;

use crate::texts;

/// Asks before doing `action`. On the main thread.
pub fn ask(title: &str, body: &str, action: &str) -> bool {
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

/// Tells something that has no answer. On the main thread.
pub fn tell(title: &str, body: &str, action: &str) {
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let alert = NSAlert::new(main);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(body));
    alert.addButtonWithTitle(&NSString::from_str(action));
    alert.runModal();
}
