//! The right button opens the menus of the interface, also inside a page. The ones of WebKit,
//! which belong to a browser and can load the interface again, never open.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ptr::NonNull;
use std::rc::Rc;

use block2::RcBlock;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{msg_send, sel};
use objc2_app_kit::{NSEvent, NSEventMask, NSEventTrackingRunLoopMode, NSMenu, NSView};
use objc2_foundation::{NSArray, NSPoint};
use objc2_web_kit::WKWebView;
use tauri::Webview;

/// Where the person used the right button, from the top left.
#[derive(Debug, Clone, Copy)]
pub struct Press {
    /// In the page of the view, in its own pixels.
    pub in_page: NSPoint,
    /// In the window, which is the space of the interface.
    pub in_window: NSPoint,
}

type OnPress = Rc<dyn Fn(Press)>;

thread_local! {
    /// By the address of the view. WebKit opens its menus on the main thread.
    static LISTENERS: RefCell<HashMap<usize, OnPress>> = RefCell::default();
    /// Where a button of the mouse went down last, in its window.
    static LAST_PRESS: Cell<Option<NSPoint>> = const { Cell::new(None) };
}

/// Remembers where the mouse is pressed. By the time WebKit opens a menu it has asked the page, and
/// the event it gives is whatever came last. On the main thread.
pub fn watch_presses() {
    let remember = RcBlock::new(|event: NonNull<NSEvent>| {
        // SAFETY: AppKit gives a live event, on the main thread.
        LAST_PRESS.set(Some(unsafe { event.as_ref() }.locationInWindow()));
        event.as_ptr()
    });
    // The left button opens a menu with the control key.
    let presses = NSEventMask::RightMouseDown | NSEventMask::LeftMouseDown;
    // SAFETY: the block answers the same event. What this answers is only to stop listening.
    let watching =
        unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(presses, &remember) };
    // It goes on while the app is open.
    std::mem::forget(watching);
}

fn key(view: &WKWebView) -> usize {
    std::ptr::from_ref(view) as usize
}

/// Runs `on_press` instead of opening a menu of WebKit in this view. It isn't called when the page
/// answered by itself.
pub fn listen(webview: &Webview, on_press: impl Fn(Press) + Send + 'static) -> tauri::Result<()> {
    webview.with_webview(move |platform| {
        // SAFETY: Tauri answers the live `WKWebView` of this webview, on the main thread.
        let view = unsafe { &*platform.inner().cast::<WKWebView>() };
        LISTENERS.with_borrow_mut(|listeners| listeners.insert(key(view), Rc::new(on_press)));
        let class = std::ptr::from_ref::<AnyClass>(AsRef::<AnyObject>::as_ref(view).class());
        // SAFETY: the class is registered, the function has the signature of its types, and
        // nothing changes if the class already has the method.
        unsafe {
            let method = std::mem::transmute::<
                unsafe extern "C-unwind" fn(&WKWebView, Sel, &NSMenu, &NSEvent),
                Imp,
            >(will_open_menu);
            let selector = sel!(willOpenMenu:withEvent:);
            objc2::ffi::class_addMethod(class.cast_mut(), selector, method, c"v@:@@".as_ptr());
        }
    })
}

pub fn forget(view: &WKWebView) {
    LISTENERS.with_borrow_mut(|listeners| listeners.remove(&key(view)));
}

/// `-[NSView willOpenMenu:withEvent:]`
unsafe extern "C-unwind" fn will_open_menu(view: &WKWebView, _: Sel, menu: &NSMenu, _: &NSEvent) {
    cancel(menu);
    let listener = LISTENERS.with_borrow(|listeners| listeners.get(&key(view)).cloned());
    let Some(on_press) = listener else {
        return;
    };
    // SAFETY: a plain property, read on the main thread.
    let zoom = unsafe { view.pageZoom() };
    let Some(window) = view.window() else {
        return;
    };
    let press = LAST_PRESS
        .get()
        .unwrap_or_else(|| window.mouseLocationOutsideOfEventStream());
    let in_view = place_in(view, press);
    on_press(Press {
        in_page: NSPoint::new(in_view.x / zoom, in_view.y / zoom),
        in_window: window
            .contentView()
            .map_or(in_view, |content| place_in(&content, press)),
    });
}

/// Ends the menu that is about to open. Without items it isn't seen, but it would go on waiting for
/// the next click, and keep it.
fn cancel(menu: &NSMenu) {
    menu.removeAllItems();
    // SAFETY: a constant of AppKit, and an action that takes nothing. It is done as soon as the
    // menu starts to wait, which is when this mode runs.
    unsafe {
        let modes = NSArray::from_slice(&[NSEventTrackingRunLoopMode]);
        let () = msg_send![
            menu,
            performSelector: sel!(cancelTrackingWithoutAnimation),
            withObject: None::<&AnyObject>,
            afterDelay: 0.0,
            inModes: &*modes,
        ];
    }
}

/// A point of the window in a view of it, from its top left.
fn place_in(view: &NSView, point: NSPoint) -> NSPoint {
    let NSPoint { x, y } = view.convertPoint_fromView(point, None);
    if view.isFlipped() {
        NSPoint::new(x, y)
    } else {
        NSPoint::new(x, view.bounds().size.height - y)
    }
}
