//! What pages are on the screen. WebView2 draws nothing of a page that is hidden, and a picture of
//! it never comes. While someone looks at one, it is shown out of the window, where nobody sees it.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use tauri::{Position, Rect, Result, Webview};

/// Where the window doesn't reach, in points.
const AWAY: f64 = -20_000.0;

#[derive(Default)]
struct Page {
    is_on_screen: bool,
    /// How many look at it, besides the person.
    looks: usize,
    /// Its place when it is on the screen.
    bounds: Option<Rect>,
}

/// By the label of its view.
static PAGES: LazyLock<Mutex<HashMap<String, Page>>> = LazyLock::new(Mutex::default);

fn pages() -> MutexGuard<'static, HashMap<String, Page>> {
    PAGES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The same size, out of the window.
fn away(bounds: Rect) -> Rect {
    Rect {
        position: Position::Logical((AWAY, 0.0).into()),
        ..bounds
    }
}

/// Gives a page its place and its size.
pub fn set_bounds(webview: &Webview, bounds: Rect) -> Result<()> {
    let mut pages = pages();
    let page = pages.entry(webview.label().to_string()).or_default();
    page.bounds = Some(bounds);
    webview.set_bounds(if page.is_on_screen || page.looks == 0 {
        bounds
    } else {
        away(bounds)
    })
}

/// Puts a page on the screen.
pub fn show(webview: &Webview) -> Result<()> {
    let mut pages = pages();
    let page = pages.entry(webview.label().to_string()).or_default();
    page.is_on_screen = true;
    if let Some(bounds) = page.bounds.filter(|_| page.looks > 0) {
        webview.set_bounds(bounds)?;
    }
    webview.show()
}

/// Takes a page off the screen.
pub fn hide(webview: &Webview) -> Result<()> {
    let mut pages = pages();
    let page = pages.entry(webview.label().to_string()).or_default();
    page.is_on_screen = false;
    match page.bounds.filter(|_| page.looks > 0) {
        Some(bounds) => webview.set_bounds(away(bounds)),
        None => webview.hide(),
    }
}

/// Forgets a page that is closing.
pub fn forget(webview: &Webview) {
    pages().remove(webview.label());
}

/// WebView2 draws the page while this exists.
pub struct Look(Webview);

impl Look {
    pub fn at(webview: &Webview) -> Result<Self> {
        let mut pages = pages();
        let page = pages.entry(webview.label().to_string()).or_default();
        page.looks += 1;
        // From here on it is undone when it is dropped, which needs the pages.
        let look = Self(webview.clone());
        let bounds = page
            .bounds
            .filter(|_| page.looks == 1 && !page.is_on_screen);
        drop(pages);
        if let Some(bounds) = bounds {
            webview.set_bounds(away(bounds))?;
            webview.show()?;
        }
        Ok(look)
    }
}

impl Drop for Look {
    fn drop(&mut self) {
        let mut pages = pages();
        let Some(page) = pages.get_mut(self.0.label()) else {
            return;
        };
        page.looks -= 1;
        if page.looks > 0 || page.is_on_screen {
            return;
        }
        let hidden = self.0.hide();
        let back = page.bounds.map(|bounds| self.0.set_bounds(bounds));
        if let Err(error) = hidden.and(back.unwrap_or(Ok(()))) {
            tracing::warn!(%error, "Could not hide a page again");
        }
    }
}
