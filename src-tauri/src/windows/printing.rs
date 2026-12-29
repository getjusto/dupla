//! Prints what the interface shows, or saves it as PDF. The interface gives it as a page complete by
//! itself, which loads in a window apart: without scripts and without internet.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as Shared, PoisonError};

use dupla_core::error::{AppError, ErrorCode, Result};
use tauri::webview::NewWindowResponse;
use tauri::{
    AppHandle, Manager as _, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use tokio::sync::{Mutex, oneshot};
use url::Url;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER, ICoreWebView2, ICoreWebView2_2, ICoreWebView2_7,
    ICoreWebView2_16, ICoreWebView2Environment6,
};
use webview2_com::{NavigationCompletedEventHandler, PrintToPdfCompletedHandler};
use windows::Win32::Foundation::E_POINTER;
use windows::core::{BOOL, HSTRING, Interface as _, Result as WindowsResult};

use crate::{MAIN, texts};

/// Around the page, in inches: a bit more than a centimeter.
const MARGIN: f64 = 0.55;
const LABEL: &str = "print_";
const OWN_PAGE: &str = "about:blank";

static OPENED: AtomicUsize = AtomicUsize::new(0);

type Done = Arc<Shared<Option<oneshot::Sender<bool>>>>;

fn end(done: &Done, is_done: bool) {
    let done = done.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(done) = done {
        let _ = done.send(is_done);
    }
}

/// Prints `html`, or saves it as PDF in `target`. Ends when the person closes the window, or when the
/// file is there. Answers whether it was done.
pub async fn print(app: &AppHandle, html: String, target: Option<PathBuf>) -> Result<bool> {
    // One at a time, as in the other systems.
    static PRINTING: Mutex<()> = Mutex::const_new(());
    let _printing = PRINTING.lock().await;
    let (sender, receiver) = oneshot::channel();
    let done: Done = Arc::new(Shared::new(Some(sender)));
    let window = open(app, target.is_none())?;
    let closing = Arc::clone(&done);
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            // To print, closing it is how it ends. A PDF that isn't there yet won't be.
            end(&closing, true);
        }
    });
    let loaded = Arc::clone(&done);
    window
        .as_ref()
        .with_webview(move |platform| {
            let failed = Arc::clone(&loaded);
            // SAFETY: Tauri answers the live controller, on the main thread.
            let started = unsafe { platform.controller().CoreWebView2() }
                .and_then(|view| start(&view, &html, target, loaded));
            if let Err(error) = started {
                tracing::warn!(%error, "Could not print");
                end(&failed, false);
            }
        })
        .map_err(AppError::internal)?;
    let is_done = receiver.await.map_err(AppError::internal)?;
    let _ = window.close();
    Ok(is_done)
}

fn open(app: &AppHandle, is_shown: bool) -> Result<WebviewWindow> {
    let label = format!("{LABEL}{}", OPENED.fetch_add(1, Ordering::Relaxed));
    let blank = Url::parse(OWN_PAGE).map_err(AppError::internal)?;
    let main = app
        .get_window(MAIN)
        .ok_or_else(|| AppError::new(ErrorCode::NotFound, "window"))?;
    let builder = WebviewWindowBuilder::new(app, label, WebviewUrl::External(blank))
        .title(texts::PRINT_TITLE)
        .inner_size(900.0, 760.0)
        .center()
        .visible(is_shown)
        .incognito(true)
        .disable_javascript()
        // What the page is made of comes as an address of its own.
        .on_navigation(|url| url.as_str() == OWN_PAGE || url.scheme() == "data")
        .on_new_window(|_, _| NewWindowResponse::Deny);
    let window = main.hwnd().map_err(AppError::internal)?;
    builder
        .owner_raw(window)
        .build()
        .map_err(AppError::internal)
}

fn start(
    view: &ICoreWebView2,
    html: &str,
    target: Option<PathBuf>,
    done: Done,
) -> WindowsResult<()> {
    let mut token = 0;
    let loaded = NavigationCompletedEventHandler::create(Box::new(move |view, end_of_page| {
        let (view, end_of_page) = (view.ok_or(E_POINTER)?, end_of_page.ok_or(E_POINTER)?);
        let mut is_loaded = BOOL::default();
        // SAFETY: a plain property, read on the main thread.
        unsafe { end_of_page.IsSuccess(&mut is_loaded) }?;
        if !is_loaded.as_bool() {
            end(&done, false);
            return Ok(());
        }
        match &target {
            Some(target) => save(&view, target, &done),
            // SAFETY: on the main thread.
            None => unsafe {
                view.cast::<ICoreWebView2_16>()?
                    .ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER)
            },
        }
    }));
    // SAFETY: on the main thread, and the text lives until it answers.
    unsafe {
        view.add_NavigationCompleted(&loaded, &mut token)?;
        view.NavigateToString(&HSTRING::from(html))
    }
}

fn save(view: &ICoreWebView2, target: &std::path::Path, done: &Done) -> WindowsResult<()> {
    let done = Arc::clone(done);
    let saved = PrintToPdfCompletedHandler::create(Box::new(move |result, is_saved| {
        end(&done, result.is_ok() && is_saved);
        Ok(())
    }));
    // SAFETY: on the main thread. The name lives until it answers, and it keeps the handler.
    unsafe {
        let library: ICoreWebView2Environment6 =
            view.cast::<ICoreWebView2_2>()?.Environment()?.cast()?;
        let settings = library.CreatePrintSettings()?;
        settings.SetMarginTop(MARGIN)?;
        settings.SetMarginBottom(MARGIN)?;
        settings.SetMarginLeft(MARGIN)?;
        settings.SetMarginRight(MARGIN)?;
        settings.SetShouldPrintBackgrounds(true)?;
        settings.SetShouldPrintHeaderAndFooter(false)?;
        view.cast::<ICoreWebView2_7>()?.PrintToPdf(
            &HSTRING::from(target.as_os_str()),
            &settings,
            &saved,
        )
    }
}
