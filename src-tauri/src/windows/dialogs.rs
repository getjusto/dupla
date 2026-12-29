//! The questions of the app over whatever is on the screen.

use windows::Win32::UI::Controls::{
    TASKDIALOG_BUTTON, TASKDIALOGCONFIG, TDF_ALLOW_DIALOG_CANCELLATION,
    TDF_POSITION_RELATIVE_TO_WINDOW, TaskDialogIndirect,
};
use windows::Win32::UI::WindowsAndMessaging::IDCANCEL;
use windows::core::{HSTRING, PCWSTR};

use crate::texts;

const TITLE: &str = "Dupla";
/// The one of the button that does what was asked.
const DOES: i32 = 100;

/// Asks before doing `action`. On the main thread.
pub fn ask(title: &str, body: &str, action: &str) -> bool {
    show(title, body, &[(DOES, action), (IDCANCEL.0, texts::CANCEL)]) == Some(DOES)
}

/// Tells something that has no answer.
pub fn tell(title: &str, body: &str, action: &str) {
    show(title, body, &[(DOES, action)]);
}

/// Answers the button that was used.
fn show(title: &str, body: &str, buttons: &[(i32, &str)]) -> Option<i32> {
    let window = HSTRING::from(TITLE);
    let (title, body) = (HSTRING::from(title), HSTRING::from(body));
    let names: Vec<HSTRING> = buttons
        .iter()
        .map(|(_, name)| HSTRING::from(*name))
        .collect();
    let buttons: Vec<TASKDIALOG_BUTTON> = buttons
        .iter()
        .zip(&names)
        .map(|((id, _), name)| TASKDIALOG_BUTTON {
            nButtonID: *id,
            pszButtonText: PCWSTR(name.as_ptr()),
        })
        .collect();
    let dialog = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW,
        pszWindowTitle: PCWSTR(window.as_ptr()),
        pszMainInstruction: PCWSTR(title.as_ptr()),
        pszContent: PCWSTR(body.as_ptr()),
        cButtons: buttons.len() as u32,
        pButtons: buttons.as_ptr(),
        ..Default::default()
    };
    let mut used = 0;
    // SAFETY: every text and the buttons live until it answers.
    let shown = unsafe { TaskDialogIndirect(&dialog, Some(&mut used), None, None) };
    match shown {
        Ok(()) => Some(used),
        Err(error) => {
            tracing::error!(%error, "Could not ask something");
            None
        }
    }
}
