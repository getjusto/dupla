//! What the Mac does with the text of a field, for the menus of the interface: it can't read the
//! clipboard or the dictionaries by itself.

use dupla_core::error::{AppError, Result};
use objc2::runtime::Sel;
use objc2::sel;
use objc2_app_kit::NSSpellChecker;
use objc2_foundation::NSString;
use serde::Deserialize;
use tauri::Webview;
use tokio::sync::oneshot;

use crate::finder::with_interface;

/// The ones that fit in a menu.
const MAX_CORRECTIONS: usize = 4;

/// The actions of the Edit menu.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Edit {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

impl Edit {
    fn selector(self) -> Sel {
        match self {
            Self::Cut => sel!(cut:),
            Self::Copy => sel!(copy:),
            Self::Paste => sel!(paste:),
            Self::SelectAll => sel!(selectAll:),
        }
    }
}

/// Does what the Edit menu does, where the cursor of this view is.
pub fn edit(webview: &Webview, edit: Edit) -> Result<()> {
    with_interface(webview, move |view, _| {
        if let Some(window) = view.window() {
            window.makeFirstResponder(Some(view));
        }
        // SAFETY: these actions take who asks for them, which can be nobody.
        unsafe { view.tryToPerform_with(edit.selector(), None) };
    })
}

/// Other ways to write the word of `text` in this place, counted as JavaScript does. None when it
/// is right.
pub async fn corrections(
    interface: &Webview,
    text: String,
    start: usize,
    length: usize,
) -> Result<Vec<String>> {
    let (sender, receiver) = oneshot::channel();
    with_interface(interface, move |_, _| {
        let _ = sender.send(guesses(&NSString::from_str(&text), start, length));
    })?;
    receiver.await.map_err(AppError::internal)
}

fn guesses(text: &NSString, start: usize, length: usize) -> Vec<String> {
    let checker = NSSpellChecker::sharedSpellChecker();
    let Ok(offset) = isize::try_from(start) else {
        return Vec::new();
    };
    // All of the text tells in what language it is.
    let wrong = checker.checkSpellingOfString_startingAt(text, offset);
    if (wrong.location, wrong.length) != (start, length) {
        return Vec::new();
    }
    let guesses =
        checker.guessesForWordRange_inString_language_inSpellDocumentWithTag(wrong, text, None, 0);
    guesses
        .iter()
        .flatten()
        .take(MAX_CORRECTIONS)
        .map(|guess| guess.to_string())
        .collect()
}
