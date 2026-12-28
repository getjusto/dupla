//! Prints what the interface shows, or saves it as PDF. The interface gives it as a page complete by
//! itself, which loads in a view nobody sees: without scripts and without internet.

use std::cell::RefCell;
use std::path::PathBuf;

use dupla_core::error::{AppError, ErrorCode, Result};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{
    AnyThread as _, DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    sel,
};
use objc2_app_kit::{
    NSPrintInfo, NSPrintJobSavingURL, NSPrintOperation, NSPrintSaveJob, NSPrintingPaginationMode,
    NSWindow,
};
use objc2_foundation::{NSError, NSPoint, NSRect, NSSize, NSString, NSURL};
use objc2_web_kit::{
    WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate, WKWebView,
    WKWebViewConfiguration, WKWebsiteDataStore,
};
use tauri::{AppHandle, Manager as _};
use tokio::sync::{Mutex, oneshot};

use crate::MAIN;

/// Around the page, in points: a bit more than a centimeter.
const MARGIN: f64 = 40.0;
/// The page of the app itself, which is not one of the internet.
const OWN_PAGE: &str = "about:blank";

thread_local! {
    /// The ones that haven't ended: nobody else holds them.
    static JOBS: RefCell<Vec<Retained<Job>>> = RefCell::default();
}

struct State {
    view: Retained<WKWebView>,
    window: Retained<NSWindow>,
    /// Where the PDF goes. `None` asks the person for a printer.
    target: Option<PathBuf>,
    done: RefCell<Option<oneshot::Sender<bool>>>,
}

define_class!(
    // SAFETY: `NSObject` has no requirements for its subclasses.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DuplaPrintJob"]
    #[ivars = State]
    struct Job;

    unsafe impl NSObjectProtocol for Job {}

    unsafe impl WKNavigationDelegate for Job {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(
            &self,
            _: &WKWebView,
            action: &WKNavigationAction,
            decide: &block2::DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            // SAFETY: plain properties, read on the main thread.
            let address = unsafe { action.request().URL() }.and_then(|url| url.absoluteString());
            let is_own = address.is_some_and(|address| address.to_string() == OWN_PAGE);
            decide.call((if is_own {
                WKNavigationActionPolicy::Allow
            } else {
                WKNavigationActionPolicy::Cancel
            },));
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn loaded(&self, _: &WKWebView, _: Option<&WKNavigation>) {
            self.print();
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn failed(&self, _: &WKWebView, _: Option<&WKNavigation>, _: &NSError) {
            self.end(false);
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn failed_later(&self, _: &WKWebView, _: Option<&WKNavigation>, _: &NSError) {
            self.end(false);
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn crashed(&self, _: &WKWebView) {
            self.end(false);
        }
    }

    impl Job {
        #[unsafe(method(printOperationDidRun:success:contextInfo:))]
        fn printed(&self, _: &NSPrintOperation, success: Bool, _: *mut std::ffi::c_void) {
            self.end(success.as_bool());
        }
    }
);

impl Job {
    fn new(main: MainThreadMarker, state: State) -> Retained<Self> {
        let job = Self::alloc(main).set_ivars(state);
        // SAFETY: the initializer of `NSObject`.
        unsafe { msg_send![super(job), init] }
    }

    fn print(&self) {
        let State {
            view,
            window,
            target,
            ..
        } = self.ivars();
        // The paper the person uses, and margins of our own.
        let shared = NSPrintInfo::sharedPrintInfo();
        // SAFETY: the attributes come from another one, and the ones added have the type their
        // names ask for. The job is alive until the operation tells it that it ended.
        unsafe {
            let info = NSPrintInfo::initWithDictionary(NSPrintInfo::alloc(), &shared.dictionary());
            for set in [
                NSPrintInfo::setTopMargin,
                NSPrintInfo::setBottomMargin,
                NSPrintInfo::setLeftMargin,
                NSPrintInfo::setRightMargin,
            ] {
                set(&info, MARGIN);
            }
            info.setHorizontalPagination(NSPrintingPaginationMode::Fit);
            info.setVerticalPagination(NSPrintingPaginationMode::Automatic);
            if let Some(target) = target {
                let url = NSURL::fileURLWithPath(&NSString::from_str(&target.to_string_lossy()));
                info.setJobDisposition(NSPrintSaveJob);
                info.dictionary()
                    .insert(NSPrintJobSavingURL, AsRef::<AnyObject>::as_ref(&*url));
            }
            let operation = view.printOperationWithPrintInfo(&info);
            // WebKit gives it a view without size, which would print nothing.
            if let Some(page) = operation.view() {
                page.setFrame(NSRect::new(NSPoint::ZERO, info.paperSize()));
            }
            operation.setShowsPrintPanel(target.is_none());
            operation.setShowsProgressPanel(target.is_none());
            operation.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
                window,
                Some(self.as_ref()),
                Some(sel!(printOperationDidRun:success:contextInfo:)),
                std::ptr::null_mut(),
            );
        }
    }

    fn end(&self, is_done: bool) {
        if let Some(done) = self.ivars().done.borrow_mut().take() {
            let _ = done.send(is_done);
        }
        let ended = std::ptr::from_ref(self);
        // Later: it may be what is running now.
        let app_job = JOBS.with_borrow_mut(|jobs| {
            let place = jobs.iter().position(|job| Retained::as_ptr(job) == ended);
            place.map(|place| jobs.remove(place))
        });
        if let Some(job) = app_job {
            // SAFETY: the object is alive, and `self` answers itself.
            let () = unsafe {
                msg_send![&*job, performSelector: sel!(self), withObject: None::<&AnyObject>, afterDelay: 0.0]
            };
        }
    }
}

/// Prints `html`, or saves it as PDF in `target`. Ends when the person closes the panel, or when the
/// file is there. Answers whether it was done.
pub async fn print(app: &AppHandle, html: String, target: Option<PathBuf>) -> Result<bool> {
    // The window can only have one of them at a time.
    static PRINTING: Mutex<()> = Mutex::const_new(());
    let _printing = PRINTING.lock().await;
    let (sender, receiver) = oneshot::channel();
    let window = app
        .get_window(MAIN)
        .ok_or_else(|| AppError::new(ErrorCode::NotFound, "window"))?;
    app.run_on_main_thread(move || {
        let (Some(main), Ok(window)) = (MainThreadMarker::new(), window.ns_window()) else {
            return;
        };
        // SAFETY: Tauri answers the live window, on the main thread.
        let window = unsafe { &*window.cast::<NSWindow>() };
        start(main, window, &html, target, sender);
    })
    .map_err(AppError::internal)?;
    receiver.await.map_err(AppError::internal)
}

fn start(
    main: MainThreadMarker,
    window: &NSWindow,
    html: &str,
    target: Option<PathBuf>,
    done: oneshot::Sender<bool>,
) {
    let paper = NSPrintInfo::sharedPrintInfo().paperSize();
    let size = NSSize::new(paper.width - 2.0 * MARGIN, paper.height - 2.0 * MARGIN);
    // SAFETY: on the main thread. The view keeps no session and runs no script.
    let view = unsafe {
        let configuration = WKWebViewConfiguration::new(main);
        configuration.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(main));
        configuration
            .defaultWebpagePreferences()
            .setAllowsContentJavaScript(false);
        WKWebView::initWithFrame_configuration(
            WKWebView::alloc(main),
            NSRect::new(NSPoint::ZERO, size),
            &configuration,
        )
    };
    let job = Job::new(
        main,
        State {
            view: view.clone(),
            window: Retained::from(window),
            target,
            done: RefCell::new(Some(done)),
        },
    );
    // SAFETY: the job is alive while the view is: both are in `JOBS`.
    unsafe { view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*job))) };
    JOBS.with_borrow_mut(|jobs| jobs.push(job));
    // SAFETY: on the main thread.
    unsafe { view.loadHTMLString_baseURL(&NSString::from_str(html), None) };
}
