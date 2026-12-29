//! The right button opens the menus of the interface, also inside a page. The ones of WebView2,
//! which belong to a browser and can load the interface again, never open.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use tauri::Webview;
use webview2_com::ContextMenuRequestedEventHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_11;
use windows::Win32::Foundation::{E_POINTER, HWND, POINT};
use windows::Win32::Graphics::Gdi::MapWindowPoints;
use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor};
use windows::core::Interface as _;

#[derive(Debug, Clone, Copy)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// Where the person used the right button, from the top left.
#[derive(Debug, Clone, Copy)]
pub struct Press {
    /// In the page of the view, in its own pixels.
    pub in_page: Point,
    /// In the window, which is the space of the interface.
    pub in_window: Point,
}

type OnPress = Rc<dyn Fn(Press)>;

thread_local! {
    /// By the name of the view. WebView2 opens its menus on the main thread.
    static LISTENERS: RefCell<HashMap<String, OnPress>> = RefCell::default();
}

/// WebView2 already says where the mouse was pressed.
pub fn watch_presses() {}

/// Runs `on_press` instead of opening a menu of WebView2 in this view. It isn't called when the
/// page answered by itself.
pub fn listen(webview: &Webview, on_press: impl Fn(Press) + Send + 'static) -> tauri::Result<()> {
    let label = webview.label().to_string();
    let screen = webview.window();
    webview.with_webview(move |platform| {
        LISTENERS.with_borrow_mut(|listeners| listeners.insert(label.clone(), Rc::new(on_press)));
        let controller = platform.controller();
        let place = controller.clone();
        let opening = ContextMenuRequestedEventHandler::create(Box::new(move |_, menu| {
            let menu = menu.ok_or(E_POINTER)?;
            let (mut point, mut zoom, mut parent) = (POINT::default(), 1.0, HWND::default());
            // SAFETY: plain properties, read on the main thread.
            unsafe {
                menu.SetHandled(true)?;
                menu.Location(&mut point)?;
                place.ZoomFactor(&mut zoom)?;
                // Each view is alone in a small window of its own inside the one of the app.
                place.ParentWindow(&mut parent)?;
            }
            let mut corner = [POINT::default()];
            // SAFETY: both windows are alive while the view is.
            unsafe {
                let whole = GetAncestor(parent, GA_ROOT);
                MapWindowPoints(Some(parent), Some(whole), &mut corner);
            }
            let listener = LISTENERS.with_borrow(|listeners| listeners.get(&label).cloned());
            if let Some(on_press) = listener {
                let screen = screen.scale_factor().unwrap_or(1.0);
                // It already comes in points, and the corner of the view in pixels.
                let (x, y) = (f64::from(point.x), f64::from(point.y));
                on_press(Press {
                    in_page: Point {
                        x: x / zoom,
                        y: y / zoom,
                    },
                    in_window: Point {
                        x: x + f64::from(corner[0].x) / screen,
                        y: y + f64::from(corner[0].y) / screen,
                    },
                });
            }
            Ok(())
        }));
        // SAFETY: Tauri answers the live controller, on the main thread. WebView2 keeps the
        // handler while the view is alive.
        let listening = unsafe {
            controller
                .CoreWebView2()
                .and_then(|view| view.cast::<ICoreWebView2_11>())
                .and_then(|view| view.add_ContextMenuRequested(&opening, &mut 0))
        };
        if let Err(error) = listening {
            tracing::error!(%error, "The right button will open the menus of WebView2");
        }
    })
}

/// By the id of the tab, which is the name of its view.
pub fn forget(tab_id: &str) {
    LISTENERS.with_borrow_mut(|listeners| listeners.remove(tab_id));
}
