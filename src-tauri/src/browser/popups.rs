//! The windows that pages open for themselves, with a size, as the sign-in of Google. They keep
//! talking to the page that opened them, which a tab can't do, and share its sessions.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use dupla_core::app::Dupla;
use objc2::runtime::{AnyObject, Imp, Sel};
use objc2::sel;
use objc2_web_kit::WKWebView;
use tauri::webview::{NewWindowFeatures, NewWindowResponse, PermissionResponse};
use tauri::{
    AppHandle, Manager as _, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use url::Url;

use super::page::{add_methods, key, with_view};
use super::{BLANK, USER_AGENT};

const LABEL: &str = "popup_";

static OPENED: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// By the address of their view. Only used on the main thread, as WebKit.
    static POPUPS: RefCell<HashMap<usize, WebviewWindow>> = RefCell::default();
}

/// Opens the window a page asks for. `on_link` gets the links that it opens apart.
pub fn open(
    app: &AppHandle,
    url: &Url,
    features: NewWindowFeatures,
    on_link: impl Fn(Url) + Send + Sync + 'static,
) -> tauri::Result<WebviewWindow> {
    let label = format!("{LABEL}{}", OPENED.fetch_add(1, Ordering::Relaxed));
    // WebKit loads the page by itself once it has the window.
    let blank = WebviewUrl::External(Url::parse(BLANK).map_err(|_| tauri::Error::WindowNotFound)?);
    let window = WebviewWindowBuilder::new(app, label, blank)
        .window_features(features)
        // It has no address bar: the title says who asks for what the person writes there.
        .title(host(url))
        .user_agent(USER_AGENT)
        .on_navigation(|url| url.as_str() == BLANK || Dupla::web_address(url.as_str()).is_ok())
        .on_page_load(|window, load| {
            if load.url().as_str() != BLANK {
                let _ = window.set_title(&host(load.url()));
            }
        })
        .on_new_window(move |url, _| {
            on_link(url);
            NewWindowResponse::Deny
        })
        .on_permission_request(|_, _| PermissionResponse::Deny)
        .build()?;
    let popup = window.clone();
    with_view(window.as_ref(), move |view, _| {
        let id = key(view);
        popup.on_window_event(move |event| {
            if matches!(event, WindowEvent::Destroyed) {
                POPUPS.with_borrow_mut(|popups| popups.remove(&id));
            }
        });
        POPUPS.with_borrow_mut(|popups| popups.insert(id, popup));
        // SAFETY: as in `page::listen`.
        unsafe {
            if let Some(delegate) = view.UIDelegate() {
                add_methods((*delegate).as_ref(), &[close_method()]);
                view.setUIDelegate(None);
                view.setUIDelegate(Some(&delegate));
            }
        }
    });
    Ok(window)
}

/// Closes the one with the keyboard. Answers whether there was one.
pub fn close_focused(app: &AppHandle) -> bool {
    let windows = app.webview_windows();
    let focused = windows
        .iter()
        .find(|(label, window)| label.starts_with(LABEL) && window.is_focused().unwrap_or(false));
    let Some((_, window)) = focused else {
        return false;
    };
    let _ = window.close();
    true
}

fn host(url: &Url) -> String {
    url.host_str().unwrap_or_default().to_string()
}

fn close_method() -> (Sel, Imp, &'static std::ffi::CStr) {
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
