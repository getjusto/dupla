//! What Windows does with the text of a field, for the menus of the interface: it can't read the
//! clipboard or the dictionaries by itself.

use dupla_core::error::{AppError, Result};
use serde::Deserialize;
use serde_json::json;
use tauri::Webview;
use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
use windows::Win32::Globalization::{
    GetUserPreferredUILanguages, ISpellChecker, ISpellCheckerFactory, MUI_LANGUAGE_NAME,
    SpellCheckerFactory,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::core::{HSTRING, PWSTR};

/// The ones that fit in a menu.
const MAX_CORRECTIONS: usize = 4;
/// Of the most common languages among who uses the app, when the ones of the computer have no
/// dictionary.
const USUAL_LANGUAGES: [&str; 4] = ["es-MX", "es-ES", "es-CL", "en-US"];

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
    fn command(self) -> &'static str {
        match self {
            Self::Cut => "cut",
            Self::Copy => "copy",
            Self::Paste => "paste",
            Self::SelectAll => "selectAll",
        }
    }
}

/// Does what the Edit menu does, where the cursor of this view is.
pub fn edit(webview: &Webview, edit: Edit) -> Result<()> {
    webview.set_focus().map_err(AppError::internal)?;
    // A key that does nothing but this: a script can't read the clipboard.
    let key = json!({"type": "rawKeyDown", "commands": [edit.command()]});
    let key = HSTRING::from(key.to_string());
    webview
        .with_webview(move |platform| {
            let ignore =
                CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
            let method = HSTRING::from("Input.dispatchKeyEvent");
            // SAFETY: Tauri answers the live controller, on the main thread.
            let done = unsafe {
                platform
                    .controller()
                    .CoreWebView2()
                    .and_then(|view| view.CallDevToolsProtocolMethod(&method, &key, &ignore))
            };
            if let Err(error) = done {
                tracing::warn!(%error, "Could not edit a text");
            }
        })
        .map_err(AppError::internal)
}

/// Other ways to write the word of `text` in this place, counted as JavaScript does. None when it
/// is right.
pub async fn corrections(
    _: &Webview,
    text: String,
    start: usize,
    length: usize,
) -> Result<Vec<String>> {
    let words: Vec<u16> = text.encode_utf16().skip(start).take(length).collect();
    let word = HSTRING::from_wide(&words);
    tauri::async_runtime::spawn_blocking(move || {
        guesses(&word).unwrap_or_else(|error| {
            tracing::info!(%error, "Windows has no dictionary to correct a word");
            Vec::new()
        })
    })
    .await
    .map_err(AppError::internal)
}

fn guesses(word: &HSTRING) -> windows::core::Result<Vec<String>> {
    // SAFETY: the library of this thread can be opened more than once. Every object is used only
    // here, and each text is let go after it is copied.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let checker = dictionary()?;
        let errors = checker.Check(word)?;
        let mut first = None;
        if errors.Next(&mut first).is_err() || first.is_none() {
            return Ok(Vec::new());
        }
        let suggested = checker.Suggest(word)?;
        let mut found = Vec::new();
        while found.len() < MAX_CORRECTIONS {
            let mut one = [PWSTR::null()];
            let mut count = 0;
            if suggested.Next(&mut one, Some(&mut count)).is_err() || count == 0 {
                break;
            }
            found.push(one[0].to_string().unwrap_or_default());
            CoTaskMemFree(Some(one[0].0.cast()));
        }
        Ok(found)
    }
}

/// The one of the first language of the person that has it.
unsafe fn dictionary() -> windows::core::Result<ISpellChecker> {
    // SAFETY: the library of this thread is open.
    unsafe {
        let all: ISpellCheckerFactory =
            CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER)?;
        let languages = languages();
        let languages = languages.iter().map(String::as_str).chain(USUAL_LANGUAGES);
        for language in languages {
            let language = HSTRING::from(language);
            if all.IsSupported(&language)?.as_bool() {
                return all.CreateSpellChecker(&language);
            }
        }
        Err(windows::core::Error::empty())
    }
}

/// The ones the person chose for Windows, in order.
fn languages() -> Vec<String> {
    let (mut count, mut length) = (0, 0);
    // SAFETY: the first call only answers how long the list is, and the second one fills a place of
    // that length.
    unsafe {
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, None, &mut length).is_err() {
            return Vec::new();
        }
        let mut list = vec![0; length as usize];
        let place = PWSTR(list.as_mut_ptr());
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, Some(place), &mut length)
            .is_err()
        {
            return Vec::new();
        }
        String::from_utf16_lossy(&list)
            .split('\0')
            .filter(|language| !language.is_empty())
            .map(String::from)
            .collect()
    }
}
