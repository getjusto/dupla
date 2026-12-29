//! What the browser needs from WebKit that Tauri doesn't offer: running a script and getting its
//! answer, a picture of the page, its dialogs and why it couldn't load.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::CStr;
use std::ptr::NonNull;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use block2::{Block, RcBlock};
use dupla_core::browser::{ColorScheme, page_library, read_place};
use dupla_core::model::{PageDialog, PageDialogKind, PagePlace};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{AnyThread as _, MainThreadMarker, sel};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization as _, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSBitmapImageFileType, NSBitmapImageRep, NSEvent, NSEventModifierFlags, NSEventType, NSImage,
};
use objc2_foundation::{NSDictionary, NSError, NSNumber, NSPoint, NSProcessInfo, NSString};
use objc2_web_kit::{
    WKContentWorld, WKFindConfiguration, WKFindResult, WKFrameInfo, WKNavigation,
    WKSnapshotConfiguration, WKWebView,
};
use serde_json::Value;
use tauri::{Rect, Webview, WebviewWindow, WindowEvent};
use tokio::sync::oneshot;
use url::Url;
use uuid::Uuid;

use super::{Dialog, failed, recording};
use crate::right_click;

/// Safari's own: some sites refuse a browser they don't know.
pub const USER_AGENT: Option<&str> = Some(
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) \
     Version/26.0 Safari/605.1.15",
);
/// The world of the app's scripts, which the page can't see.
const WORLD: &str = "dupla";
/// Answered when the page doesn't have the app's functions yet.
const NEEDS_LIBRARY: &str = "needs-library";
const GONE: &str = "The page changed before answering. Take a fresh snapshot before trying again.";
/// `NSURLErrorCancelled`: another page took its place, or the person stopped it.
const CANCELLED: isize = -999;
/// `WebKitErrorFrameLoadInterruptedByPolicyChange`: the app didn't allow the address.
const INTERRUPTED: isize = 102;

static LIBRARY: LazyLock<String> = LazyLock::new(|| format!("{}; return ''", page_library()));

/// Runs something with the WebKit view, on the main thread.
fn with_view(
    webview: &Webview,
    action: impl FnOnce(&WKWebView, MainThreadMarker) + Send + 'static,
) {
    let result = webview.with_webview(move |platform| {
        let Some(main_thread) = MainThreadMarker::new() else {
            return;
        };
        // SAFETY: Tauri answers the live `WKWebView` of this webview, on the main thread.
        let view = unsafe { &*platform.inner().cast::<WKWebView>() };
        action(view, main_thread);
    });
    if let Err(error) = result {
        tracing::warn!(%error, "Could not reach a page");
    }
}

/// Each workspace has its own cookies and sign-ins. `None` before macOS 14.
pub fn data_store(workspace_id: &str) -> Option<[u8; 16]> {
    let version = NSProcessInfo::processInfo().operatingSystemVersion();
    let id = Uuid::parse_str(workspace_id).ok()?;
    (version.majorVersion >= 14).then(|| id.into_bytes())
}

pub struct PageState {
    pub url: Option<String>,
    pub title: Option<String>,
    pub is_loading: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
}

pub fn read(webview: &Webview, action: impl FnOnce(PageState) + Send + 'static) {
    with_view(webview, move |view, _| {
        // SAFETY: plain properties, read on the main thread.
        let state = unsafe {
            PageState {
                url: view
                    .URL()
                    .and_then(|url| url.absoluteString())
                    .map(|url| url.to_string()),
                title: view.title().map(|title| title.to_string()),
                is_loading: view.isLoading(),
                can_go_back: view.canGoBack(),
                can_go_forward: view.canGoForward(),
            }
        };
        action(state);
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
    webview.navigate(url).map_err(failed)
}

/// Gives a page its place and its size.
pub fn set_bounds(webview: &Webview, bounds: Rect) -> tauri::Result<()> {
    webview.set_bounds(bounds)
}

/// Puts a page on the screen.
pub fn show(webview: &Webview) -> tauri::Result<()> {
    webview.show()
}

/// Takes a page off the screen.
pub fn hide(webview: &Webview) -> tauri::Result<()> {
    webview.hide()
}

pub fn go(webview: &Webview, movement: Move) {
    with_view(webview, move |view, _| {
        // SAFETY: plain actions, on the main thread.
        unsafe {
            match movement {
                Move::Back => drop(view.goBack()),
                Move::Forward => drop(view.goForward()),
                Move::Reload => drop(view.reload()),
                Move::Stop => view.stopLoading(),
            }
        }
    });
}

/// Calls a function of the app's library in the page.
pub async fn run(webview: &Webview, function: &str, input: &Value) -> Result<Value, String> {
    // JSON inside JSON: a text the script reads, never code.
    let input = serde_json::to_string(&input.to_string()).map_err(failed)?;
    let body = format!(
        "if (typeof __dupla === 'undefined') return '{NEEDS_LIBRARY}';\n\
         return JSON.stringify(await __dupla.run('{function}', JSON.parse({input})))"
    );
    let mut answer = call(webview, body.clone(), true).await?;
    if answer == NEEDS_LIBRARY {
        call(webview, LIBRARY.clone(), true).await?;
        answer = call(webview, body, true).await?;
    }
    serde_json::from_str(&answer).map_err(failed)
}

/// What there is in this point of the page, in its own pixels.
pub async fn place_at(webview: &Webview, x: f64, y: f64) -> Result<PagePlace, String> {
    serde_json::from_str(&call(webview, read_place(x, y), true).await?).map_err(failed)
}

/// Runs the body of an async function in the page's own world.
pub async fn evaluate(webview: &Webview, body: &str) -> Result<Value, String> {
    let body = format!(
        "const value = await (async () => {{\n{body}\n}})();\nreturn JSON.stringify(value) ?? 'null'"
    );
    serde_json::from_str(&call(webview, body, false).await?).map_err(failed)
}

async fn call(webview: &Webview, body: String, is_apart: bool) -> Result<String, String> {
    let (sender, receiver) = oneshot::channel();
    with_view(webview, move |view, main_thread| {
        let sender = RefCell::new(Some(sender));
        let handler = RcBlock::new(move |value: *mut AnyObject, error: *mut NSError| {
            // SAFETY: WebKit gives valid objects, or null.
            let result = unsafe {
                match (value.as_ref(), error.as_ref()) {
                    (_, Some(error)) => Err(script_error(error)),
                    (Some(value), None) => match value.downcast_ref::<NSString>() {
                        Some(text) => Ok(text.to_string()),
                        None => Err(GONE.to_string()),
                    },
                    (None, None) => Err(GONE.to_string()),
                }
            };
            if let Some(sender) = sender.borrow_mut().take() {
                let _ = sender.send(result);
            }
        });
        // SAFETY: on the main thread; the block is called once, there too.
        unsafe {
            let world = if is_apart {
                APART.with_borrow_mut(|world| {
                    let named =
                        || WKContentWorld::worldWithName(&NSString::from_str(WORLD), main_thread);
                    world.get_or_insert_with(named).clone()
                })
            } else {
                WKContentWorld::pageWorld(main_thread)
            };
            view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(&body),
                None,
                None,
                &world,
                Some(&handler),
            );
        }
    });
    receiver.await.unwrap_or_else(|_| Err(GONE.to_string()))
}

/// The page's own words for what went wrong.
fn script_error(error: &NSError) -> String {
    let key = NSString::from_str("WKJavaScriptExceptionMessage");
    let message = error.userInfo().objectForKey(&key);
    message
        .and_then(|message| message.downcast::<NSString>().ok())
        .map_or_else(|| GONE.to_string(), |message| message.to_string())
}

/// Moves the pointer over a point of the page, in its own pixels. The real one stays where it is.
pub fn hover(webview: &Webview, x: f64, y: f64) {
    with_view(webview, move |view, _| {
        let Some(window) = view.window() else {
            return;
        };
        // SAFETY: a plain property, read on the main thread.
        let zoom = unsafe { view.pageZoom() };
        let point = view.convertPoint_toView(NSPoint::new(x * zoom, y * zoom), None);
        let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            NSEventType::MouseMoved,
            point,
            NSEventModifierFlags::empty(),
            NSProcessInfo::processInfo().systemUptime(),
            window.windowNumber(),
            None,
            0,
            0,
            0.0,
        );
        if let Some(event) = event {
            view.mouseMoved(&event);
        }
    });
}

/// Selects the next place that has `text`, or the one before. Answers whether there is one.
pub async fn find(webview: &Webview, text: String, is_backwards: bool) -> Result<bool, String> {
    let (sender, receiver) = oneshot::channel();
    with_view(webview, move |view, main_thread| {
        let once = RefCell::new(Some(sender));
        let handler = RcBlock::new(move |result: NonNull<WKFindResult>| {
            if let Some(sender) = once.borrow_mut().take() {
                // SAFETY: WebKit gives a live result.
                let _ = sender.send(unsafe { result.as_ref().matchFound() });
            }
        });
        // SAFETY: on the main thread; the block is called once, there too.
        unsafe {
            let configuration = WKFindConfiguration::new(main_thread);
            configuration.setBackwards(is_backwards);
            configuration.setWraps(true);
            view.findString_withConfiguration_completionHandler(
                &NSString::from_str(&text),
                Some(&configuration),
                &handler,
            );
        }
    });
    receiver.await.map_err(|error| error.to_string())
}

/// What the page shows, as PNG.
pub async fn screenshot(webview: &Webview, max_width: u32) -> Result<Vec<u8>, String> {
    encoded_picture(webview, max_width, NSBitmapImageFileType::PNG).await
}

/// The same as JPEG, which is made in less time.
pub async fn photo(webview: &Webview, max_width: u32) -> Result<Vec<u8>, String> {
    encoded_picture(webview, max_width, NSBitmapImageFileType::JPEG).await
}

async fn encoded_picture(
    webview: &Webview,
    max_width: u32,
    format: NSBitmapImageFileType,
) -> Result<Vec<u8>, String> {
    picture(webview, max_width, move |image| {
        image.and_then(|image| encode(image, format))
    })
    .await?
    .ok_or_else(|| "The page could not be captured.".to_string())
}

/// Takes a picture of what the page shows and answers what `read` finds in it, on the main
/// thread.
async fn picture<T: Send + 'static>(
    webview: &Webview,
    max_width: u32,
    read: impl FnOnce(Option<&NSImage>) -> T + Send + 'static,
) -> Result<T, String> {
    let (sender, receiver) = oneshot::channel();
    with_view(webview, move |view, main_thread| {
        let once = RefCell::new(Some((sender, read)));
        let handler = RcBlock::new(move |image: *mut NSImage, _: *mut NSError| {
            if let Some((sender, read)) = once.borrow_mut().take() {
                // SAFETY: WebKit gives a valid picture, or null.
                let _ = sender.send(read(unsafe { image.as_ref() }));
            }
        });
        // SAFETY: on the main thread; the block is called once, there too.
        unsafe {
            let configuration = WKSnapshotConfiguration::new(main_thread);
            // As wide as the page is for itself, also when it looks smaller here. In points: the
            // picture has as many pixels as the screen gives to each one.
            let width = view.frame().size.width / view.pageZoom();
            let scale = view
                .window()
                .map_or(2.0, |window| window.backingScaleFactor());
            let width = width.min(f64::from(max_width) / scale);
            configuration.setSnapshotWidth(Some(&NSNumber::new_f64(width)));
            configuration.setAfterScreenUpdates(false);
            view.takeSnapshotWithConfiguration_completionHandler(Some(&configuration), &handler);
        }
    });
    receiver
        .await
        .map_err(|_| "This browser tab is closed. Call preview_open.".to_string())
}

fn encode(image: &NSImage, format: NSBitmapImageFileType) -> Option<Vec<u8>> {
    let tiff = image.TIFFRepresentation()?;
    let bitmap = NSBitmapImageRep::initWithData(NSBitmapImageRep::alloc(), &tiff)?;
    // SAFETY: no property needs a type.
    let data = unsafe { bitmap.representationUsingType_properties(format, &NSDictionary::new()) };
    Some(data?.to_vec())
}

/// Starts to record a tab. Answers whether it could.
pub async fn start_recording(webview: &Webview, tab_id: &str) -> Result<bool, String> {
    let id = tab_id.to_string();
    let started = picture(webview, recording::MAX_WIDTH, move |image| {
        image.is_some_and(|image| recording::start(&id, image))
    });
    started.await
}

/// Adds what the page shows now to its recording. Answers whether it goes on.
pub async fn record_frame(webview: &Webview, tab_id: &str) -> bool {
    let id = tab_id.to_string();
    let goes_on = picture(webview, recording::MAX_WIDTH, move |image| {
        image.is_none_or(|image| recording::add_frame(&id, image))
    });
    goes_on.await.unwrap_or(false)
}

/// Ends the recording of a tab and answers the video.
pub async fn stop_recording(webview: &Webview, tab_id: &str) -> Result<Vec<u8>, String> {
    let (sender, receiver) = oneshot::channel();
    let tab_id = tab_id.to_string();
    with_view(webview, move |_, _| recording::stop(&tab_id, sender));
    let video = receiver.await.ok().flatten();
    video.ok_or_else(|| "This tab is not being recorded, or the video failed.".to_string())
}

pub fn set_color_scheme(webview: &Webview, scheme: ColorScheme) {
    with_view(webview, move |view, _| {
        // SAFETY: constants of AppKit.
        let name = unsafe {
            match scheme {
                ColorScheme::System => None,
                ColorScheme::Light => Some(NSAppearanceNameAqua),
                ColorScheme::Dark => Some(NSAppearanceNameDarkAqua),
            }
        };
        view.setAppearance(name.and_then(NSAppearance::appearanceNamed).as_deref());
    });
}

// Dialogs and failures. WebKit tells them to the delegates that Tauri sets, which don't listen:
// the methods are added to their classes.

type OnDialog = Arc<dyn Fn(Dialog) + Send + Sync>;
type OnFailure = Arc<dyn Fn(String) + Send + Sync>;

struct Listener {
    tab_id: String,
    on_dialog: OnDialog,
    on_failure: OnFailure,
}

/// By the address of the view.
static LISTENERS: LazyLock<Mutex<HashMap<usize, Listener>>> = LazyLock::new(Mutex::default);

/// How to answer a dialog: accepted or not, and with what text.
type DialogAnswer = Box<dyn Fn(bool, Option<String>)>;

thread_local! {
    /// WebKit forgets a world, with what was defined in it, once nobody holds it.
    static APART: RefCell<Option<Retained<WKContentWorld>>> = const { RefCell::new(None) };
    /// Dialogs waiting for an answer, by tab. WebKit must be answered on the main thread.
    static DIALOGS: RefCell<HashMap<String, DialogAnswer>> = RefCell::default();
    /// The windows of pages, by the address of their view.
    static POPUPS: RefCell<HashMap<usize, WebviewWindow>> = RefCell::default();
}

fn listeners() -> std::sync::MutexGuard<'static, HashMap<usize, Listener>> {
    LISTENERS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn key(view: &WKWebView) -> usize {
    std::ptr::from_ref(view) as usize
}

/// Tells the dialogs of a page, and why it couldn't load.
pub fn listen(
    webview: &Webview,
    tab_id: &str,
    on_dialog: impl Fn(Dialog) + Send + Sync + 'static,
    on_failure: impl Fn(String) + Send + Sync + 'static,
) -> Result<(), String> {
    let listener = Listener {
        tab_id: tab_id.to_string(),
        on_dialog: Arc::new(on_dialog),
        on_failure: Arc::new(on_failure),
    };
    with_view(webview, move |view, _| {
        listeners().insert(key(view), listener);
        // SAFETY: the delegates are alive while the view is, and the functions have the
        // signature WebKit declares for each method. Setting a delegate again makes WebKit look
        // at which methods it has.
        unsafe {
            if let Some(delegate) = view.UIDelegate() {
                add_methods((*delegate).as_ref(), &dialog_methods());
                view.setUIDelegate(None);
                view.setUIDelegate(Some(&delegate));
            }
            if let Some(delegate) = view.navigationDelegate() {
                add_methods((*delegate).as_ref(), &failure_methods());
                view.setNavigationDelegate(None);
                view.setNavigationDelegate(Some(&delegate));
            }
        }
    });
    Ok(())
}

/// Forgets a page that is closing. A dialog left open would keep it from ending.
pub fn forget(webview: &Webview, tab_id: &str) {
    let tab_id = tab_id.to_string();
    with_view(webview, move |view, _| {
        recording::forget(&tab_id);
        listeners().remove(&key(view));
        right_click::forget(view);
        if let Some(answer) = DIALOGS.with_borrow_mut(|dialogs| dialogs.remove(&tab_id)) {
            answer(false, None);
        }
    });
}

pub fn answer_dialog(webview: &Webview, tab_id: &str, accept: bool, text: Option<String>) {
    let tab_id = tab_id.to_string();
    with_view(webview, move |_, _| {
        if let Some(answer) = DIALOGS.with_borrow_mut(|dialogs| dialogs.remove(&tab_id)) {
            answer(accept, text);
        }
    });
}

type Method = (Sel, Imp, &'static CStr);

/// Adds to the class of `delegate` the methods it doesn't have.
///
/// # Safety
/// Each function must have the signature its types say.
unsafe fn add_methods(delegate: &AnyObject, methods: &[Method]) {
    let class = std::ptr::from_ref::<AnyClass>(delegate.class()).cast_mut();
    for (selector, function, types) in methods {
        // SAFETY: the class is registered, and `class_addMethod` changes nothing if it already
        // has the method.
        unsafe { objc2::ffi::class_addMethod(class, *selector, *function, types.as_ptr()) };
    }
}

fn dialog_methods() -> [Method; 3] {
    // SAFETY: a method is called with the signature of its types, which each function has.
    unsafe {
        [
            (
                sel!(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:),
                std::mem::transmute::<
                    unsafe extern "C-unwind" fn(
                        &AnyObject,
                        Sel,
                        &WKWebView,
                        &NSString,
                        &WKFrameInfo,
                        &Block<dyn Fn()>,
                    ),
                    Imp,
                >(run_alert),
                c"v@:@@@@?",
            ),
            (
                sel!(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:),
                std::mem::transmute::<
                    unsafe extern "C-unwind" fn(
                        &AnyObject,
                        Sel,
                        &WKWebView,
                        &NSString,
                        &WKFrameInfo,
                        &Block<dyn Fn(objc2::runtime::Bool)>,
                    ),
                    Imp,
                >(run_confirm),
                c"v@:@@@@?",
            ),
            (
                sel!(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:),
                std::mem::transmute::<
                    unsafe extern "C-unwind" fn(
                        &AnyObject,
                        Sel,
                        &WKWebView,
                        &NSString,
                        Option<&NSString>,
                        &WKFrameInfo,
                        &Block<dyn Fn(*mut NSString)>,
                    ),
                    Imp,
                >(run_prompt),
                c"v@:@@@@@?",
            ),
        ]
    }
}

fn failure_methods() -> [Method; 1] {
    // SAFETY: as above.
    unsafe {
        [(
            sel!(webView:didFailProvisionalNavigation:withError:),
            std::mem::transmute::<
                unsafe extern "C-unwind" fn(
                    &AnyObject,
                    Sel,
                    &WKWebView,
                    Option<&WKNavigation>,
                    &NSError,
                ),
                Imp,
            >(did_fail),
            c"v@:@@@",
        )]
    }
}

/// Shows a dialog and keeps how to answer it. A page nobody listens to is answered at once.
fn ask(view: &WKWebView, dialog: PageDialog, answer: DialogAnswer) {
    let listener = listeners()
        .get(&key(view))
        .map(|listener| (listener.tab_id.clone(), Arc::clone(&listener.on_dialog)));
    match listener {
        Some((tab_id, on_dialog)) => {
            DIALOGS.with_borrow_mut(|dialogs| dialogs.insert(tab_id, answer));
            on_dialog(Some(dialog));
        }
        None => answer(false, None),
    }
}

unsafe extern "C-unwind" fn run_alert(
    _: &AnyObject,
    _: Sel,
    view: &WKWebView,
    message: &NSString,
    _: &WKFrameInfo,
    handler: &Block<dyn Fn()>,
) {
    let handler = handler.copy();
    let dialog = PageDialog {
        kind: PageDialogKind::Alert,
        message: message.to_string(),
        default_text: String::new(),
    };
    ask(view, dialog, Box::new(move |_, _| handler.call(())));
}

unsafe extern "C-unwind" fn run_confirm(
    _: &AnyObject,
    _: Sel,
    view: &WKWebView,
    message: &NSString,
    _: &WKFrameInfo,
    handler: &Block<dyn Fn(objc2::runtime::Bool)>,
) {
    let handler = handler.copy();
    let dialog = PageDialog {
        kind: PageDialogKind::Confirm,
        message: message.to_string(),
        default_text: String::new(),
    };
    ask(
        view,
        dialog,
        Box::new(move |accept, _| handler.call((accept.into(),))),
    );
}

unsafe extern "C-unwind" fn run_prompt(
    _: &AnyObject,
    _: Sel,
    view: &WKWebView,
    message: &NSString,
    default_text: Option<&NSString>,
    _: &WKFrameInfo,
    handler: &Block<dyn Fn(*mut NSString)>,
) {
    let handler = handler.copy();
    let default_text = default_text.map(ToString::to_string).unwrap_or_default();
    let dialog = PageDialog {
        kind: PageDialogKind::Prompt,
        message: message.to_string(),
        default_text: default_text.clone(),
    };
    ask(
        view,
        dialog,
        Box::new(move |accept, text| {
            let text = accept.then(|| NSString::from_str(text.as_deref().unwrap_or(&default_text)));
            let text = text.as_deref().map_or(std::ptr::null_mut(), |text| {
                std::ptr::from_ref::<NSString>(text).cast_mut()
            });
            handler.call((text,));
        }),
    );
}

unsafe extern "C-unwind" fn did_fail(
    _: &AnyObject,
    _: Sel,
    view: &WKWebView,
    _: Option<&WKNavigation>,
    error: &NSError,
) {
    if matches!(error.code(), CANCELLED | INTERRUPTED) {
        return;
    }
    let on_failure = listeners()
        .get(&key(view))
        .map(|listener| Arc::clone(&listener.on_failure));
    if let Some(on_failure) = on_failure {
        on_failure(error.localizedDescription().to_string());
    }
}

/// Closes the window that a page opened for itself when the page asks for it, once it finished.
pub fn close_with_page(popup: WebviewWindow) {
    let window = popup.clone();
    with_view(window.as_ref(), move |view, _| {
        let id = key(view);
        popup.on_window_event(move |event| {
            if matches!(event, WindowEvent::Destroyed) {
                POPUPS.with_borrow_mut(|popups| popups.remove(&id));
            }
        });
        POPUPS.with_borrow_mut(|popups| popups.insert(id, popup));
        // SAFETY: as in `listen`.
        unsafe {
            if let Some(delegate) = view.UIDelegate() {
                add_methods((*delegate).as_ref(), &[close_method()]);
                view.setUIDelegate(None);
                view.setUIDelegate(Some(&delegate));
            }
        }
    });
}

fn close_method() -> Method {
    // SAFETY: the method is called with the signature of its types, which the function has.
    unsafe {
        (
            sel!(webViewDidClose:),
            std::mem::transmute::<unsafe extern "C-unwind" fn(&AnyObject, Sel, &WKWebView), Imp>(
                did_close,
            ),
            c"v@:@",
        )
    }
}

/// The page closed itself, once it finished.
unsafe extern "C-unwind" fn did_close(_: &AnyObject, _: Sel, view: &WKWebView) {
    let popup = POPUPS.with_borrow_mut(|popups| popups.remove(&key(view)));
    if let Some(popup) = popup {
        let _ = popup.close();
    }
}
