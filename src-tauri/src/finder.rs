//! What a file can do on this Mac, as in Finder.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::time::Duration;

use block2::RcBlock;
use dupla_core::error::{AppError, ErrorCode, Result};
use dupla_core::files;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{
    AnyThread as _, DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send,
};
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSDragOperation, NSDraggingContext,
    NSDraggingFormation, NSDraggingItem, NSDraggingSession, NSDraggingSource, NSEvent,
    NSEventModifierFlags, NSEventType, NSImage, NSPasteboard, NSPasteboardWriting,
    NSSharingServicePicker, NSView, NSWindow, NSWorkspace,
};
use objc2_core_foundation::CGSize;
use objc2_foundation::{
    NSArray, NSData, NSDictionary, NSError, NSFileManager, NSObject, NSObjectProtocol, NSPoint,
    NSProcessInfo, NSRect, NSRectEdge, NSSize, NSString, NSURL,
};
use objc2_quick_look_thumbnailing::{
    QLThumbnailGenerationRequest, QLThumbnailGenerationRequestRepresentationTypes,
    QLThumbnailGenerator, QLThumbnailRepresentation,
};
use tauri::Webview;
use tokio::sync::oneshot;
use tokio::time::timeout;

/// Pixels of a point, on the screens Macs have now.
const SCALE: f64 = 2.0;

fn url_of(path: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()))
}

/// What the document `path` looks like, in a PNG of up to `size` points on each side. The system
/// draws it in a closed process of its own, for every type it knows.
pub async fn thumbnail(path: &Path, size: f64) -> Result<Vec<u8>> {
    let drawn = start_thumbnail(path, size);
    let picture = drawn.await.ok().flatten();
    picture.ok_or_else(|| AppError::new(ErrorCode::NotFound, "no picture of the file"))
}

/// Apart from who waits for it: nothing of Objective-C can go from one thread to another.
fn start_thumbnail(path: &Path, size: f64) -> oneshot::Receiver<Option<Vec<u8>>> {
    let (sender, receiver) = oneshot::channel();
    let sender = Cell::new(Some(sender));
    let finish = RcBlock::new(
        move |drawn: *mut QLThumbnailRepresentation, _: *mut NSError| {
            // SAFETY: the generator gives a live representation, or null.
            let png = unsafe { drawn.as_ref() }.and_then(png_of);
            if let Some(sender) = sender.take() {
                let _ = sender.send(png);
            }
        },
    );
    // SAFETY: the generator can be used from any thread, and it keeps the block until it ends.
    unsafe {
        let request =
            QLThumbnailGenerationRequest::initWithFileAtURL_size_scale_representationTypes(
                QLThumbnailGenerationRequest::alloc(),
                &url_of(path),
                CGSize::new(size, size),
                SCALE,
                QLThumbnailGenerationRequestRepresentationTypes::Thumbnail,
            );
        QLThumbnailGenerator::sharedGenerator()
            .generateBestRepresentationForRequest_completionHandler(&request, &finish);
    }
    receiver
}

fn png_of(drawn: &QLThumbnailRepresentation) -> Option<Vec<u8>> {
    // SAFETY: the picture lives as long as what drew it, and the options are empty.
    unsafe {
        let picture =
            NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &drawn.CGImage());
        let png = picture
            .representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())?;
        Some(png.to_vec())
    }
}

/// Copies files and folders to `folder`, with a number when their name is taken. Answers the
/// names they have there.
pub fn copy_to(paths: &[PathBuf], folder: &Path) -> Result<Vec<String>> {
    paths
        .iter()
        .map(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let copy = |relative: &str| {
                let target = folder.join(relative.trim_start_matches('/'));
                if target.symlink_metadata().is_ok() {
                    return Ok(None);
                }
                // It doesn't replace anything, and a link is copied as a link.
                NSFileManager::defaultManager()
                    .copyItemAtURL_toURL_error(&url_of(path), &url_of(&target))
                    .map_err(AppError::internal)?;
                Ok(Some(()))
            };
            let (relative, ()) = files::create_numbered("", &name, copy)?;
            Ok(relative.trim_start_matches('/').to_string())
        })
        .collect()
}

/// Puts a file or a folder in the Trash. Answers where it is there.
pub fn trash(path: &Path) -> Result<PathBuf> {
    let mut place = None;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url_of(path), Some(&mut place))
        .map_err(AppError::internal)?;
    let place = place.and_then(|place| place.path());
    place
        .map(|place| PathBuf::from(place.to_string()))
        .ok_or_else(|| AppError::internal("the Trash didn't say where it put it"))
}

/// Leaves files in the clipboard, to paste them in Finder, a mail or a chat.
pub fn copy(paths: &[PathBuf]) -> Result<()> {
    let clipboard = NSPasteboard::generalPasteboard();
    clipboard.clearContents();
    let files: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = paths
        .iter()
        .map(|path| ProtocolObject::from_retained(url_of(path)))
        .collect();
    if clipboard.writeObjects(&NSArray::from_retained_slice(&files)) {
        Ok(())
    } else {
        Err(AppError::internal("the clipboard didn't take the files"))
    }
}

/// Opens the list of the Mac with where files can be sent (AirDrop, Mail, Messages…), next to
/// the pointer.
pub fn share(interface: &Webview, paths: Vec<PathBuf>) -> Result<()> {
    with_interface(interface, move |view, _| {
        let Some(window) = view.window() else {
            return;
        };
        let files: Vec<Retained<AnyObject>> = paths
            .iter()
            .map(|path| Retained::into_super(Retained::into_super(url_of(path))))
            .collect();
        // SAFETY: an address of a file is one of the things it takes.
        let list = unsafe {
            NSSharingServicePicker::initWithItems(
                NSSharingServicePicker::alloc(),
                &NSArray::from_retained_slice(&files),
            )
        };
        let pointer = view.convertPoint_fromView(window.mouseLocationOutsideOfEventStream(), None);
        let place = NSRect::new(pointer, NSSize::new(1.0, 1.0));
        list.showRelativeToRect_ofView_preferredEdge(place, view, NSRectEdge::MaxY);
    })
}

/// Runs something with the view of the interface, or of a page, on the main thread.
pub fn with_interface(
    interface: &Webview,
    action: impl FnOnce(&NSView, MainThreadMarker) + Send + 'static,
) -> Result<()> {
    interface
        .with_webview(move |platform| {
            let Some(main_thread) = MainThreadMarker::new() else {
                return;
            };
            // SAFETY: Tauri answers the live view of the interface, on the main thread.
            action(unsafe { &*platform.inner().cast::<NSView>() }, main_thread);
        })
        .map_err(AppError::internal)
}

/// How big the first of the files the person carries looks, in points.
const CARRIED_SIZE: f64 = 88.0;
/// The drag starts without its picture if drawing it takes longer.
const PICTURE_WAIT: Duration = Duration::from_millis(150);
/// Of `NSEvent::pressedMouseButtons`.
const LEFT_BUTTON: usize = 1;

thread_local! {
    /// AppKit doesn't keep who started a drag: it lives here until the next one.
    static CARRIER: RefCell<Option<Retained<Carrier>>> = const { RefCell::new(None) };
}

define_class!(
    /// Who AppKit asks about a drag that starts in the app.
    // SAFETY: `NSObject` asks nothing of its subclasses, and this one isn't `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<Option<oneshot::Sender<()>>>]
    struct Carrier;

    // SAFETY: it asks nothing.
    unsafe impl NSObjectProtocol for Carrier {}

    // SAFETY: the types are the ones of the protocol.
    unsafe impl NSDraggingSource for Carrier {
        /// Always a copy: the file stays in the project.
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn operations(&self, _: &NSDraggingSession, _: NSDraggingContext) -> NSDragOperation {
            NSDragOperation::Copy
        }

        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        fn ended(&self, _: &NSDraggingSession, _: NSPoint, _: NSDragOperation) {
            if let Some(ends) = self.ivars().take() {
                let _ = ends.send(());
            }
        }
    }
);

/// The person carries `paths` out of the interface, to wherever they let them go: Finder, a
/// mail, a page or the app itself. Ends when they do.
pub async fn drag(interface: &Webview, paths: Vec<PathBuf>) -> Result<()> {
    let picture = match paths.first() {
        Some(path) if files::is_document(path) => {
            let drawn = timeout(PICTURE_WAIT, thumbnail(path, CARRIED_SIZE)).await;
            drawn.ok().and_then(Result::ok)
        }
        _ => None,
    };
    let (ends, ended) = oneshot::channel();
    with_interface(interface, move |view, main_thread| {
        start_drag(view, &paths, picture.as_deref(), ends, main_thread);
    })?;
    // Without an answer, it couldn't start.
    if ended.await.is_ok() {
        with_interface(interface, |view, _| release_button(view))?;
    }
    Ok(())
}

fn mouse_event(kind: NSEventType, place: NSPoint, window: &NSWindow) -> Option<Retained<NSEvent>> {
    NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        kind,
        place,
        NSEventModifierFlags::empty(),
        NSProcessInfo::processInfo().systemUptime(),
        window.windowNumber(),
        None,
        0,
        1,
        1.0,
    )
}

/// The drag of the system keeps the end of the press for itself: without it, the interface would
/// go on as if the button was down. In a corner of the window, so it isn't a click on anything.
fn release_button(view: &NSView) {
    let corner = NSPoint::new(1.0, 1.0);
    let window = view.window();
    let event = window.and_then(|window| mouse_event(NSEventType::LeftMouseUp, corner, &window));
    if let Some(event) = event {
        view.mouseUp(&event);
    }
}

fn start_drag(
    view: &NSView,
    paths: &[PathBuf],
    picture: Option<&[u8]>,
    ends: oneshot::Sender<()>,
    main_thread: MainThreadMarker,
) {
    // They let it go before it started.
    if NSEvent::pressedMouseButtons() & LEFT_BUTTON == 0 {
        return;
    }
    let Some(window) = view.window() else {
        return;
    };
    let in_window = window.mouseLocationOutsideOfEventStream();
    let pointer = view.convertPoint_fromView(in_window, None);
    let Some(event) = mouse_event(NSEventType::LeftMouseDragged, in_window, &window) else {
        return;
    };
    let items = NSArray::from_retained_slice(&carried_items(paths, picture, pointer));
    let carrier = Carrier::alloc(main_thread).set_ivars(Cell::new(Some(ends)));
    // SAFETY: the initializer of `NSObject`.
    let carrier: Retained<Carrier> = unsafe { msg_send![super(carrier), init] };
    let source: &ProtocolObject<dyn NSDraggingSource> = ProtocolObject::from_ref(&*carrier);
    // SAFETY: the types are the ones of AppKit. Its bindings say that there always is a session, and
    // there is none when the person already let go or something else is being dragged.
    let session: Option<Retained<NSDraggingSession>> = unsafe {
        msg_send![view, beginDraggingSessionWithItems: &*items, event: &*event, source: source]
    };
    let Some(session) = session else {
        return;
    };
    if paths.len() > 1 {
        session.setDraggingFormation(NSDraggingFormation::Pile);
    }
    CARRIER.set(Some(carrier));
}

/// One for each file, under the pointer. The first one looks like the file and the rest like
/// their icons.
fn carried_items(
    paths: &[PathBuf],
    picture: Option<&[u8]>,
    pointer: NSPoint,
) -> Vec<Retained<NSDraggingItem>> {
    let picture =
        picture.and_then(|png| NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(png)));
    let mut picture = picture;
    paths
        .iter()
        .map(|path| {
            let image = picture.take().unwrap_or_else(|| {
                NSWorkspace::sharedWorkspace()
                    .iconForFile(&NSString::from_str(&path.to_string_lossy()))
            });
            let size = image.size();
            let scale = CARRIED_SIZE / size.width.max(size.height).max(1.0);
            let size = NSSize::new(size.width * scale, size.height * scale);
            let corner = NSPoint::new(pointer.x - size.width / 2.0, pointer.y - size.height / 2.0);
            let url = url_of(path);
            let item = NSDraggingItem::initWithPasteboardWriter(
                NSDraggingItem::alloc(),
                ProtocolObject::from_ref(&*url),
            );
            // SAFETY: an image is one of the things it takes.
            unsafe { item.setDraggingFrame_contents(NSRect::new(corner, size), Some(&image)) };
            item
        })
        .collect()
}
