//! Records a page as a video, from pictures of what it shows. Everything happens on the main
//! thread, where WebKit draws.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSImage;
use objc2_av_foundation::{
    AVAssetWriter, AVAssetWriterInput, AVAssetWriterInputPixelBufferAdaptor, AVAssetWriterStatus,
    AVFileTypeMPEG4, AVMediaTypeVideo, AVVideoCodecKey, AVVideoCodecTypeH264, AVVideoHeightKey,
    AVVideoWidthKey,
};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo,
};
use objc2_core_media::{CMTime, CMTimeFlags};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferCreate, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow,
    CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
    kCVPixelFormatType_32BGRA,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};
use tokio::sync::oneshot;

pub const FRAME_INTERVAL: Duration = Duration::from_millis(100);
pub const MAX_WIDTH: u32 = 1280;
/// A forgotten recording ends by itself.
const MAX_LENGTH: Duration = Duration::from_secs(5 * 60);
/// Thousandths of a second.
const TIME_SCALE: i32 = 1000;

struct Recording {
    file: PathBuf,
    started: Instant,
    writer: Retained<AVAssetWriter>,
    input: Retained<AVAssetWriterInput>,
    adaptor: Retained<AVAssetWriterInputPixelBufferAdaptor>,
    width: usize,
    height: usize,
}

thread_local! {
    /// By tab.
    static RECORDINGS: RefCell<HashMap<String, Rc<Recording>>> = RefCell::default();
}

/// Starts to record a tab. `false` when it can't. The first picture sets the size of the video.
pub fn start(tab_id: &str, first: &NSImage) -> bool {
    let Some(image) = cg_image(first) else {
        return false;
    };
    // The format needs even sides.
    let (width, height) = (
        CGImage::width(Some(&image)) & !1,
        CGImage::height(Some(&image)) & !1,
    );
    let file = std::env::temp_dir().join(format!("dupla-{}.mp4", uuid::Uuid::new_v4()));
    let Some(recording) = Recording::new(file, width, height) else {
        return false;
    };
    recording.add(&image);
    RECORDINGS.with_borrow_mut(|recordings| {
        recordings.insert(tab_id.to_string(), Rc::new(recording));
    });
    true
}

/// Adds what the page shows now. Answers whether the recording goes on.
pub fn add_frame(tab_id: &str, picture: &NSImage) -> bool {
    let recording = RECORDINGS.with_borrow(|recordings| recordings.get(tab_id).cloned());
    let Some(recording) = recording else {
        return false;
    };
    if recording.started.elapsed() > MAX_LENGTH {
        return false;
    }
    if let Some(image) = cg_image(picture) {
        recording.add(&image);
    }
    true
}

/// Drops the recording of a tab that closes.
pub fn forget(tab_id: &str) {
    if let Some(recording) = RECORDINGS.with_borrow_mut(|recordings| recordings.remove(tab_id)) {
        // SAFETY: nothing else is added to it.
        unsafe { recording.writer.cancelWriting() };
        let _ = std::fs::remove_file(&recording.file);
    }
}

/// Ends the recording and sends the video.
pub fn stop(tab_id: &str, answer: oneshot::Sender<Option<Vec<u8>>>) {
    let recording = RECORDINGS.with_borrow_mut(|recordings| recordings.remove(tab_id));
    let Some(recording) = recording else {
        let _ = answer.send(None);
        return;
    };
    let answer = RefCell::new(Some(answer));
    let (file, writer) = (recording.file.clone(), recording.writer.clone());
    let finished = RcBlock::new(move || {
        // SAFETY: a plain property.
        let is_complete = unsafe { writer.status() } == AVAssetWriterStatus::Completed;
        let video = std::fs::read(&file).ok().filter(|_| is_complete);
        let _ = std::fs::remove_file(&file);
        if let Some(answer) = answer.borrow_mut().take() {
            let _ = answer.send(video);
        }
    });
    // SAFETY: the writer started in `Recording::new`, and nothing else is added to it. The block
    // is called once.
    unsafe {
        recording.input.markAsFinished();
        recording
            .writer
            .finishWritingWithCompletionHandler(&finished);
    }
}

impl Recording {
    fn new(file: PathBuf, width: usize, height: usize) -> Option<Self> {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
        // SAFETY: the settings have the keys and types AVFoundation documents.
        unsafe {
            let writer =
                AVAssetWriter::assetWriterWithURL_fileType_error(&url, AVFileTypeMPEG4?).ok()?;
            let numbers = [NSNumber::new_usize(width), NSNumber::new_usize(height)];
            let settings = NSDictionary::from_slices::<NSString>(
                &[AVVideoCodecKey?, AVVideoWidthKey?, AVVideoHeightKey?],
                &[
                    AVVideoCodecTypeH264?.as_ref() as &AnyObject,
                    numbers[0].as_ref(),
                    numbers[1].as_ref(),
                ],
            );
            let input = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(
                AVMediaTypeVideo?,
                Some(&settings),
            );
            input.setExpectsMediaDataInRealTime(true);
            let adaptor = AVAssetWriterInputPixelBufferAdaptor::assetWriterInputPixelBufferAdaptorWithAssetWriterInput_sourcePixelBufferAttributes(&input, None);
            if !writer.canAddInput(&input) {
                return None;
            }
            writer.addInput(&input);
            if !writer.startWriting() {
                return None;
            }
            writer.startSessionAtSourceTime(time(Duration::ZERO));
            Some(Self {
                file,
                started: Instant::now(),
                writer,
                input,
                adaptor,
                width,
                height,
            })
        }
    }

    fn add(&self, image: &CGImage) {
        // SAFETY: the buffer is new and only used here; it is given to the writer once drawn.
        unsafe {
            if !self.input.isReadyForMoreMediaData() {
                return;
            }
            if let Some(buffer) = self.draw(image) {
                let moment = time(self.started.elapsed());
                self.adaptor
                    .appendPixelBuffer_withPresentationTime(&buffer, moment);
            }
        }
    }

    /// The picture as the video needs it.
    unsafe fn draw(&self, image: &CGImage) -> Option<CFRetained<CVPixelBuffer>> {
        let mut created: *mut CVPixelBuffer = std::ptr::null_mut();
        // SAFETY: `created` is written with a buffer that belongs to the caller, or left null.
        let buffer = unsafe {
            CVPixelBufferCreate(
                None,
                self.width,
                self.height,
                kCVPixelFormatType_32BGRA,
                None,
                NonNull::from(&mut created),
            );
            CFRetained::from_raw(NonNull::new(created)?)
        };
        let flags = CVPixelBufferLockFlags(0);
        // SAFETY: the memory of the buffer is used only while it is locked, with its own size.
        unsafe {
            CVPixelBufferLockBaseAddress(&buffer, flags);
            let space = CGColorSpace::new_device_rgb();
            let context = CGBitmapContextCreate(
                CVPixelBufferGetBaseAddress(&buffer),
                self.width,
                self.height,
                8,
                CVPixelBufferGetBytesPerRow(&buffer),
                space.as_deref(),
                CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0,
            );
            let area = CGRect::new(
                CGPoint::new(0.0, 0.0),
                CGSize::new(self.width as f64, self.height as f64),
            );
            CGContext::draw_image(context.as_deref(), area, Some(image));
            CVPixelBufferUnlockBaseAddress(&buffer, flags);
        }
        Some(buffer)
    }
}

fn time(moment: Duration) -> CMTime {
    CMTime {
        value: i64::try_from(moment.as_millis()).unwrap_or(i64::MAX),
        timescale: TIME_SCALE,
        flags: CMTimeFlags::Valid,
        epoch: 0,
    }
}

fn cg_image(image: &NSImage) -> Option<Retained<CGImage>> {
    // SAFETY: without a rectangle, the whole picture.
    unsafe { image.CGImageForProposedRect_context_hints(std::ptr::null_mut(), None, None) }
}
