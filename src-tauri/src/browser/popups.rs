//! The windows that pages open for themselves, with a size, as the sign-in of Google. They keep
//! talking to the page that opened them, which a tab can't do, and share its sessions.

use std::sync::atomic::{AtomicUsize, Ordering};

use dupla_core::app::Dupla;
use tauri::webview::{NewWindowFeatures, NewWindowResponse, PermissionResponse};
use tauri::{AppHandle, Manager as _, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use url::Url;

use super::{BLANK, page};

const LABEL: &str = "popup_";

static OPENED: AtomicUsize = AtomicUsize::new(0);

/// Opens the window a page asks for. `on_link` gets the links that it opens apart.
pub fn open(
    app: &AppHandle,
    url: &Url,
    features: NewWindowFeatures,
    on_link: impl Fn(Url) + Send + Sync + 'static,
) -> tauri::Result<WebviewWindow> {
    let label = format!("{LABEL}{}", OPENED.fetch_add(1, Ordering::Relaxed));
    // The browser loads the page by itself once it has the window.
    let blank = WebviewUrl::External(Url::parse(BLANK).map_err(|_| tauri::Error::WindowNotFound)?);
    let builder = WebviewWindowBuilder::new(app, label, blank)
        .window_features(features)
        // It has no address bar: the title says who asks for what the person writes there.
        .title(host(url))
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
        .on_permission_request(|_, _| PermissionResponse::Deny);
    let window = match page::USER_AGENT {
        Some(name) => builder.user_agent(name),
        None => builder,
    }
    .build()?;
    page::close_with_page(window.clone());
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
