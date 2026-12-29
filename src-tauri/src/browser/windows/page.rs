//! What the browser needs from WebView2, the one of Edge, that Tauri doesn't offer. Most of it goes
//! through its own protocol to be driven, the one of the developer tools of Chrome.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::LazyLock;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use dupla_core::browser::{ColorScheme, page_library, read_place};
use dupla_core::model::{PageDialog, PageDialogKind, PagePlace};
use serde_json::{Value, json};
use tauri::{Webview, WebviewWindow};
use tokio::sync::oneshot;
use url::Url;
use uuid::Uuid;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_SCRIPT_DIALOG_KIND, COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT,
    COREWEBVIEW2_SCRIPT_DIALOG_KIND_BEFOREUNLOAD, COREWEBVIEW2_SCRIPT_DIALOG_KIND_CONFIRM,
    COREWEBVIEW2_WEB_ERROR_STATUS,
    COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT,
    COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED,
    COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID,
    COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED,
    COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED, COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED,
    COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED,
    COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED, COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT,
    COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN, ICoreWebView2, ICoreWebView2Deferral,
    ICoreWebView2ScriptDialogOpeningEventArgs, ICoreWebView2Settings4,
};
use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, NavigationCompletedEventHandler,
    NavigationStartingEventHandler, ProcessFailedEventHandler, ScriptDialogOpeningEventHandler,
    SourceChangedEventHandler, WindowCloseRequestedEventHandler, take_pwstr,
};
use windows::Win32::Foundation::E_POINTER;
use windows::core::{BOOL, HSTRING, Interface as _, PWSTR, Result as WindowsResult};

use super::sight::{self, Look};
pub use super::sight::{hide, set_bounds, show};
use super::{Dialog, failed, recording};
use crate::{right_click, shortcuts, texts};

/// The one of Edge is already known by every site.
pub const USER_AGENT: Option<&str> = None;
/// The world of the app's scripts, which the page can't see.
const WORLD: &str = "dupla";
/// Answered when the page doesn't have the app's functions yet.
const NEEDS_LIBRARY: &str = "needs-library";
const GONE: &str = "The page changed before answering. Take a fresh snapshot before trying again.";
const CLOSED: &str = "This browser tab is closed. Call preview_open.";

static LIBRARY: LazyLock<String> = LazyLock::new(|| format!("{}; return ''", page_library()));

/// How to answer a dialog: accepted or not, and with what text.
type DialogAnswer = Box<dyn Fn(bool, Option<String>)>;

thread_local! {
    /// Dialogs waiting for an answer, by tab. WebView2 must be answered on the main thread.
    static DIALOGS: RefCell<HashMap<String, DialogAnswer>> = RefCell::default();
    /// The tabs with a page that is loading: WebView2 only tells when it starts and ends.
    static LOADING: RefCell<HashMap<String, Loading>> = RefCell::default();
}

/// A page on its way to a tab.
struct Loading {
    /// `None` until WebView2 starts, a moment after it is asked to.
    navigation: Option<u64>,
    /// Where it goes, if it is known: until it arrives, the tab says where it was.
    url: Option<String>,
}

/// Runs something with the view, on the main thread.
fn with_view(
    webview: &Webview,
    action: impl FnOnce(&ICoreWebView2) -> WindowsResult<()> + Send + 'static,
) {
    let result = webview.with_webview(move |platform| {
        // SAFETY: Tauri answers the live controller of this webview, on the main thread.
        let done = unsafe { platform.controller().CoreWebView2() }.and_then(|view| action(&view));
        if let Err(error) = done {
            tracing::warn!(%error, "WebView2 refused something of a page");
        }
    });
    if let Err(error) = result {
        tracing::warn!(%error, "Could not reach a page");
    }
}

/// Each workspace has its own cookies and sign-ins.
pub fn data_store(workspace_id: &str) -> Option<[u8; 16]> {
    Some(Uuid::parse_str(workspace_id).ok()?.into_bytes())
}

pub struct PageState {
    pub url: Option<String>,
    pub title: Option<String>,
    pub is_loading: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
}

pub fn read(webview: &Webview, action: impl FnOnce(PageState) + Send + 'static) {
    let tab_id = webview.label().to_string();
    with_view(webview, move |view| {
        let (mut url, mut title) = (PWSTR::null(), PWSTR::null());
        let (mut can_go_back, mut can_go_forward) = (BOOL::default(), BOOL::default());
        // SAFETY: plain properties, read on the main thread. The texts are of who asks.
        let (url, title) = unsafe {
            view.Source(&mut url)?;
            view.DocumentTitle(&mut title)?;
            view.CanGoBack(&mut can_go_back)?;
            view.CanGoForward(&mut can_go_forward)?;
            (take_pwstr(url), take_pwstr(title))
        };
        let (is_loading, url) = LOADING.with_borrow(|loading| {
            let page = loading.get(&tab_id);
            let goes_to = page.and_then(|page| page.url.clone());
            (page.is_some(), goes_to.or(Some(url)))
        });
        action(PageState {
            url: url.filter(|url| !url.is_empty()),
            title: Some(title),
            is_loading,
            can_go_back: can_go_back.as_bool(),
            can_go_forward: can_go_forward.as_bool(),
        });
        Ok(())
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Move {
    Back,
    Forward,
    Reload,
    Stop,
}

/// Goes to an address.
pub fn load(webview: &Webview, url: Url) -> Result<(), String> {
    let (tab_id, to) = (webview.label().to_string(), url.to_string());
    with_view(webview, move |_| {
        asked(tab_id, Some(to));
        Ok(())
    });
    webview.navigate(url).map_err(failed)
}

/// Without this, a page that was only asked for would look like one that ended loading.
fn asked(tab_id: String, url: Option<String>) {
    let page = Loading {
        navigation: None,
        url,
    };
    LOADING.with_borrow_mut(|loading| loading.insert(tab_id, page));
}

pub fn go(webview: &Webview, movement: Move) {
    let tab_id = webview.label().to_string();
    with_view(webview, move |view| {
        let mut can_go = BOOL::default();
        // SAFETY: plain properties and actions, on the main thread.
        unsafe {
            match movement {
                Move::Back => view.CanGoBack(&mut can_go)?,
                Move::Forward => view.CanGoForward(&mut can_go)?,
                Move::Reload => can_go = true.into(),
                Move::Stop => {}
            }
            if can_go.as_bool() {
                asked(tab_id, None);
            }
            match movement {
                Move::Back => view.GoBack(),
                Move::Forward => view.GoForward(),
                Move::Reload => view.Reload(),
                Move::Stop => view.Stop(),
            }
        }
    });
}

/// Asks something to the developer tools of the page.
/// <https://chromedevtools.github.io/devtools-protocol/>
async fn ask(webview: &Webview, method: &str, params: Value) -> Result<Value, String> {
    let (sender, receiver) = oneshot::channel();
    let (method, params) = (HSTRING::from(method), HSTRING::from(params.to_string()));
    with_view(webview, move |view| {
        let answered =
            CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, answer| {
                // What went wrong is in the answer, as JSON.
                let _ = sender.send(result.map(|()| answer.clone()).map_err(|_| answer));
                Ok(())
            }));
        // SAFETY: on the main thread. The texts live until it answers, and it keeps the handler.
        unsafe { view.CallDevToolsProtocolMethod(&method, &params, &answered) }
    });
    match receiver.await {
        Ok(Ok(answer)) => serde_json::from_str(&answer).map_err(failed),
        Ok(Err(refusal)) => {
            tracing::debug!(%refusal, "The developer tools refused something");
            Err(GONE.to_string())
        }
        Err(_) => Err(CLOSED.to_string()),
    }
}

/// Calls a function of the app's library in the page.
pub async fn run(webview: &Webview, function: &str, input: &Value) -> Result<Value, String> {
    // JSON inside JSON: a text the script reads, never code.
    let input = serde_json::to_string(&input.to_string()).map_err(failed)?;
    let body = format!(
        "if (typeof __dupla === 'undefined') return '{NEEDS_LIBRARY}';\n\
         return JSON.stringify(await __dupla.run('{function}', JSON.parse({input})))"
    );
    let mut answer = call(webview, &body, true).await?;
    if answer == NEEDS_LIBRARY {
        call(webview, &LIBRARY, true).await?;
        answer = call(webview, &body, true).await?;
    }
    serde_json::from_str(&answer).map_err(failed)
}

/// What there is in this point of the page, in its own pixels.
pub async fn place_at(webview: &Webview, x: f64, y: f64) -> Result<PagePlace, String> {
    serde_json::from_str(&call(webview, &read_place(x, y), true).await?).map_err(failed)
}

/// Runs the body of an async function in the page's own world.
pub async fn evaluate(webview: &Webview, body: &str) -> Result<Value, String> {
    let body = format!(
        "const value = await (async () => {{\n{body}\n}})();\nreturn JSON.stringify(value) ?? 'null'"
    );
    serde_json::from_str(&call(webview, &body, false).await?).map_err(failed)
}

async fn call(webview: &Webview, body: &str, is_apart: bool) -> Result<String, String> {
    let mut params = json!({
        "expression": format!("(async () => {{\n{body}\n}})()"),
        "awaitPromise": true,
        "returnByValue": true,
        "userGesture": true,
    });
    if is_apart {
        let tree = ask(webview, "Page.getFrameTree", json!({})).await?;
        let page = &tree["frameTree"]["frame"]["id"];
        // It answers the same one while the page is the same.
        let world = json!({"frameId": page, "worldName": WORLD});
        let world = ask(webview, "Page.createIsolatedWorld", world).await?;
        params["contextId"] = world["executionContextId"].clone();
    }
    let answer = ask(webview, "Runtime.evaluate", params).await?;
    if let Some(error) = script_error(&answer["exceptionDetails"]) {
        return Err(error);
    }
    let text = answer["result"]["value"].as_str();
    text.map(String::from).ok_or_else(|| GONE.to_string())
}

/// The page's own words for what went wrong.
fn script_error(details: &Value) -> Option<String> {
    let text = details["exception"]["description"]
        .as_str()
        .or_else(|| details["exception"]["value"].as_str())
        .or_else(|| details["text"].as_str())?;
    // After the first line, it says where.
    let text = text.split("\n    at ").next().unwrap_or(text);
    Some(text.strip_prefix("Error: ").unwrap_or(text).to_string())
}

/// Moves the pointer over a point of the page, in its own pixels. The real one stays where it is.
pub fn hover(webview: &Webview, x: f64, y: f64) {
    let webview = webview.clone();
    tauri::async_runtime::spawn(async move {
        let event = json!({"type": "mouseMoved", "x": x, "y": y});
        let _ = ask(&webview, "Input.dispatchMouseEvent", event).await;
    });
}

/// Selects the next place that has `text`, or the one before. Answers whether there is one.
pub async fn find(webview: &Webview, text: String, is_backwards: bool) -> Result<bool, String> {
    let text = serde_json::to_string(&text).map_err(failed)?;
    let body = format!("return String(window.find({text}, false, {is_backwards}, true))");
    Ok(call(webview, &body, true).await? == "true")
}

/// What the page shows, as PNG.
pub async fn screenshot(webview: &Webview, max_width: u32) -> Result<Vec<u8>, String> {
    picture(webview, max_width, json!({"format": "png"})).await
}

/// The same as JPEG, which is made in less time.
pub async fn photo(webview: &Webview, max_width: u32) -> Result<Vec<u8>, String> {
    let format = json!({"format": "jpeg", "quality": 85, "optimizeForSpeed": true});
    picture(webview, max_width, format).await
}

/// Takes a picture of what the page shows.
async fn picture(webview: &Webview, max_width: u32, mut format: Value) -> Result<Vec<u8>, String> {
    let metrics = ask(webview, "Page.getLayoutMetrics", json!({})).await?;
    let seen = &metrics["cssVisualViewport"];
    let zoom = seen["zoom"].as_f64().unwrap_or(1.0);
    // In points of the screen, which is how it asks for a part.
    let number = |name: &str| seen[name].as_f64().unwrap_or(0.0) * zoom;
    let (width, height) = (number("clientWidth"), number("clientHeight"));
    if width < 1.0 || height < 1.0 {
        return Err("The page could not be captured.".to_string());
    }
    let _look = Look::at(webview).map_err(failed)?;
    // The picture has as many pixels as the screen gives to the page.
    let screen = webview.window().scale_factor().unwrap_or(1.0);
    let scale = f64::from(max_width) / (width * screen);
    // Without a part it is all that is seen, with its scroll bars.
    if scale < 1.0 {
        format["clip"] = json!({
            "x": number("pageX"), "y": number("pageY"), "width": width, "height": height,
            "scale": scale,
        });
    }
    let picture = ask(webview, "Page.captureScreenshot", format).await?;
    let picture = picture["data"].as_str().unwrap_or_default();
    STANDARD.decode(picture).map_err(failed)
}

/// Starts to record a tab. Answers whether it could.
pub async fn start_recording(webview: &Webview, tab_id: &str) -> Result<bool, String> {
    let look = Look::at(webview).map_err(failed)?;
    let first = photo(webview, recording::MAX_WIDTH).await?;
    let id = tab_id.to_string();
    let started = tauri::async_runtime::spawn_blocking(move || recording::start(&id, &first, look));
    started.await.map_err(failed)
}

/// Adds what the page shows now to its recording. Answers whether it goes on.
pub async fn record_frame(webview: &Webview, tab_id: &str) -> bool {
    let picture = photo(webview, recording::MAX_WIDTH).await.ok();
    let id = tab_id.to_string();
    let added = move || recording::add_frame(&id, picture.as_deref());
    let added = tauri::async_runtime::spawn_blocking(added);
    added.await.unwrap_or(false)
}

/// Ends the recording of a tab and answers the video.
pub async fn stop_recording(_: &Webview, tab_id: &str) -> Result<Vec<u8>, String> {
    let id = tab_id.to_string();
    let video = tauri::async_runtime::spawn_blocking(move || recording::stop(&id));
    let video = video.await.ok().flatten();
    video.ok_or_else(|| "This tab is not being recorded, or the video failed.".to_string())
}

pub fn set_color_scheme(webview: &Webview, scheme: ColorScheme) {
    let scheme = match scheme {
        ColorScheme::System => "",
        ColorScheme::Light => "light",
        ColorScheme::Dark => "dark",
    };
    let webview = webview.clone();
    tauri::async_runtime::spawn(async move {
        let features = json!({"features": [{"name": "prefers-color-scheme", "value": scheme}]});
        let _ = ask(&webview, "Emulation.setEmulatedMedia", features).await;
    });
}

/// Tells the dialogs of a page, and why it couldn't load.
pub fn listen(
    webview: &Webview,
    tab_id: &str,
    on_dialog: impl Fn(Dialog) + Send + Sync + 'static,
    on_failure: impl Fn(String) + Send + Sync + 'static,
) -> Result<(), String> {
    shortcuts::listen(webview).map_err(failed)?;
    let tab_id = tab_id.to_string();
    let on_failure = std::sync::Arc::new(on_failure);
    with_view(webview, move |view| {
        let mut token = 0;
        // SAFETY: on the main thread, where WebView2 also calls the handlers. It keeps them while
        // the view is alive.
        unsafe {
            let settings = view.Settings()?;
            // The app shows them in its own way.
            settings.SetAreDefaultScriptDialogsEnabled(false)?;
            settings.SetIsBuiltInErrorPageEnabled(false)?;
            settings.SetIsStatusBarEnabled(false)?;
            settings.SetAreHostObjectsAllowed(false)?;
            if let Ok(settings) = settings.cast::<ICoreWebView2Settings4>() {
                settings.SetIsPasswordAutosaveEnabled(false)?;
                settings.SetIsGeneralAutofillEnabled(false)?;
            }

            let id = tab_id.clone();
            let opening = ScriptDialogOpeningEventHandler::create(Box::new(move |_, dialog| {
                ask_person(&id, dialog.ok_or(E_POINTER)?, &on_dialog)
            }));
            view.add_ScriptDialogOpening(&opening, &mut token)?;

            let id = tab_id.clone();
            let starting = NavigationStartingEventHandler::create(Box::new(move |_, start| {
                let start = start.ok_or(E_POINTER)?;
                let (mut navigation, mut url) = (0, PWSTR::null());
                start.NavigationId(&mut navigation)?;
                start.Uri(&mut url)?;
                let page = Loading {
                    navigation: Some(navigation),
                    url: Some(take_pwstr(url)),
                };
                LOADING.with_borrow_mut(|loading| loading.insert(id.clone(), page));
                Ok(())
            }));
            view.add_NavigationStarting(&starting, &mut token)?;

            // Going to another place of the same page doesn't load anything.
            let id = tab_id.clone();
            let moved = SourceChangedEventHandler::create(Box::new(move |_, change| {
                let mut is_new = BOOL::default();
                change.ok_or(E_POINTER)?.IsNewDocument(&mut is_new)?;
                if !is_new.as_bool() {
                    end_loading(&id, None);
                }
                Ok(())
            }));
            view.add_SourceChanged(&moved, &mut token)?;

            let (id, on_error) = (tab_id.clone(), std::sync::Arc::clone(&on_failure));
            let completed = NavigationCompletedEventHandler::create(Box::new(move |_, end| {
                let end = end.ok_or(E_POINTER)?;
                let mut navigation = 0;
                end.NavigationId(&mut navigation)?;
                end_loading(&id, Some(navigation));
                let mut is_done = BOOL::default();
                let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                end.IsSuccess(&mut is_done)?;
                end.WebErrorStatus(&mut status)?;
                if !is_done.as_bool()
                    && let Some(error) = load_error(status)
                {
                    on_error(error.to_string());
                }
                Ok(())
            }));
            view.add_NavigationCompleted(&completed, &mut token)?;

            let failed = ProcessFailedEventHandler::create(Box::new(move |_, _| {
                LOADING.with_borrow_mut(|loading| loading.remove(&tab_id));
                on_failure(texts::PAGE_STOPPED.to_string());
                Ok(())
            }));
            view.add_ProcessFailed(&failed, &mut token)
        }
    });
    Ok(())
}

/// Ends one step of a tab, unless it already goes to another page.
fn end_loading(tab_id: &str, navigation: Option<u64>) {
    LOADING.with_borrow_mut(|loading| {
        if loading
            .get(tab_id)
            .is_some_and(|page| page.navigation == navigation)
        {
            loading.remove(tab_id);
        }
    });
}

/// Why a page didn't load. `None` when nothing went wrong: another page took its place, the person
/// stopped it, or it was a download.
fn load_error(status: COREWEBVIEW2_WEB_ERROR_STATUS) -> Option<&'static str> {
    Some(match status {
        COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED
        | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED
        | COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN => return None,
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => texts::PAGE_NOT_FOUND,
        COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => texts::PAGE_WITHOUT_INTERNET,
        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => texts::PAGE_TOO_SLOW,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT
        | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED
        | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED
        | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID => texts::PAGE_NOT_SECURE,
        _ => texts::PAGE_NOT_ANSWERING,
    })
}

/// Shows a dialog and keeps how to answer it.
fn ask_person(
    tab_id: &str,
    dialog: ICoreWebView2ScriptDialogOpeningEventArgs,
    on_dialog: &dyn Fn(Dialog),
) -> WindowsResult<()> {
    let mut kind = COREWEBVIEW2_SCRIPT_DIALOG_KIND::default();
    let (mut message, mut default_text) = (PWSTR::null(), PWSTR::null());
    // SAFETY: plain properties, read on the main thread. The texts are of who asks.
    let (message, default_text, waiting) = unsafe {
        dialog.Kind(&mut kind)?;
        if kind == COREWEBVIEW2_SCRIPT_DIALOG_KIND_BEFOREUNLOAD {
            // Leaving a page never needs a yes: who leaves is the person or the assistant.
            return dialog.Accept();
        }
        dialog.Message(&mut message)?;
        dialog.DefaultText(&mut default_text)?;
        (
            take_pwstr(message),
            take_pwstr(default_text),
            dialog.GetDeferral()?,
        )
    };
    let shown = PageDialog {
        kind: match kind {
            COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT => PageDialogKind::Alert,
            COREWEBVIEW2_SCRIPT_DIALOG_KIND_CONFIRM => PageDialogKind::Confirm,
            _ => PageDialogKind::Prompt,
        },
        message,
        default_text: default_text.clone(),
    };
    let answer: DialogAnswer = Box::new(move |accept, text| {
        let text = text.unwrap_or_else(|| default_text.clone());
        if let Err(error) = answer_page(&dialog, &waiting, accept, &text) {
            tracing::warn!(%error, "Could not answer the dialog of a page");
        }
    });
    DIALOGS.with_borrow_mut(|dialogs| dialogs.insert(tab_id.to_string(), answer));
    on_dialog(Some(shown));
    Ok(())
}

fn answer_page(
    dialog: &ICoreWebView2ScriptDialogOpeningEventArgs,
    waiting: &ICoreWebView2Deferral,
    accept: bool,
    text: &str,
) -> WindowsResult<()> {
    // SAFETY: on the main thread. The page waits until the last one.
    unsafe {
        if accept {
            dialog.SetResultText(&HSTRING::from(text))?;
            dialog.Accept()?;
        }
        waiting.Complete()
    }
}

/// Forgets a page that is closing. A dialog left open would keep it from ending.
pub fn forget(webview: &Webview, tab_id: &str) {
    let tab_id = tab_id.to_string();
    recording::forget(&tab_id);
    sight::forget(webview);
    with_view(webview, move |_| {
        LOADING.with_borrow_mut(|loading| loading.remove(&tab_id));
        right_click::forget(&tab_id);
        if let Some(answer) = DIALOGS.with_borrow_mut(|dialogs| dialogs.remove(&tab_id)) {
            answer(false, None);
        }
        Ok(())
    });
}

pub fn answer_dialog(webview: &Webview, tab_id: &str, accept: bool, text: Option<String>) {
    let tab_id = tab_id.to_string();
    with_view(webview, move |_| {
        if let Some(answer) = DIALOGS.with_borrow_mut(|dialogs| dialogs.remove(&tab_id)) {
            answer(accept, text);
        }
        Ok(())
    });
}

/// Closes the window that a page opened for itself when the page asks for it, once it finished.
pub fn close_with_page(popup: WebviewWindow) {
    let window = popup.clone();
    with_view(window.as_ref(), move |view| {
        let closing = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
            let _ = popup.close();
            Ok(())
        }));
        // SAFETY: as in `listen`.
        unsafe { view.add_WindowCloseRequested(&closing, &mut 0) }
    });
}
