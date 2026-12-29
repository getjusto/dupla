//! Records a page as a video, from pictures of what it shows, with the encoder of Windows.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGR, IWICBitmapSource, IWICImagingFactory,
    WICBitmapInterpolationModeLinear, WICConvertBitmapSource, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::Media::MediaFoundation::{
    IMFSinkWriter, MF_API_VERSION, MF_MT_AVG_BITRATE, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE,
    MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_PIXEL_ASPECT_RATIO,
    MF_MT_SUBTYPE, MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample,
    MFCreateSinkWriterFromURL, MFMediaType_Video, MFSTARTUP_LITE, MFStartup, MFVideoFormat_H264,
    MFVideoFormat_RGB32, MFVideoInterlace_Progressive,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::core::{Error, HSTRING, Interface as _, Result};

use super::sight::Look;

pub const FRAME_INTERVAL: Duration = Duration::from_millis(100);
pub const MAX_WIDTH: u32 = 1280;
/// A forgotten recording ends by itself.
const MAX_LENGTH: Duration = Duration::from_secs(5 * 60);
const FRAMES_PER_SECOND: u32 = 10;
const BITS_PER_SECOND: u32 = 4_000_000;
/// Bytes of a pixel.
const PIXEL: u32 = 4;

struct Recording {
    file: PathBuf,
    started: Instant,
    writer: IMFSinkWriter,
    stream: u32,
    width: u32,
    height: u32,
    /// The page has to be drawn while it is recorded.
    _look: Look,
}

// SAFETY: the writer can be used from any thread that opened the library, one at a time.
unsafe impl Send for Recording {}

/// By tab.
static RECORDINGS: LazyLock<Mutex<HashMap<String, Recording>>> = LazyLock::new(Mutex::default);

fn recordings() -> MutexGuard<'static, HashMap<String, Recording>> {
    RECORDINGS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Opens the library of Windows in this thread, which stays open: the ones that record are few and
/// are used again.
fn open_library() -> Result<()> {
    // SAFETY: it can be asked more than once.
    unsafe {
        // The same thread can already have it.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_API_VERSION, MFSTARTUP_LITE)
    }
}

/// Starts to record a tab. `false` when it can't. The first picture sets the size of the video.
pub fn start(tab_id: &str, first: &[u8], look: Look) -> bool {
    let started =
        open_library()
            .and_then(|()| decode(first, None))
            .and_then(|(pixels, width, height)| {
                let recording = Recording::new(width, height, look)?;
                recording.add(&pixels)?;
                Ok(recording)
            });
    match started {
        Ok(recording) => {
            recordings().insert(tab_id.to_string(), recording);
            true
        }
        Err(error) => {
            tracing::warn!(%error, "Could not record a page");
            false
        }
    }
}

/// Adds what the page shows now. Answers whether the recording goes on.
pub fn add_frame(tab_id: &str, picture: Option<&[u8]>) -> bool {
    let mut recordings = recordings();
    let Some(recording) = recordings.get_mut(tab_id) else {
        return false;
    };
    if recording.started.elapsed() > MAX_LENGTH {
        return false;
    }
    if let Some(picture) = picture {
        let size = Some((recording.width, recording.height));
        let added = open_library()
            .and_then(|()| decode(picture, size))
            .and_then(|(pixels, ..)| recording.add(&pixels));
        if let Err(error) = added {
            tracing::warn!(%error, "A picture of a recording was lost");
        }
    }
    true
}

/// Drops the recording of a tab that closes.
pub fn forget(tab_id: &str) {
    let recording = recordings().remove(tab_id);
    if let Some(Recording { file, writer, .. }) = recording {
        drop(writer);
        let _ = std::fs::remove_file(file);
    }
}

/// Ends the recording and answers the video.
pub fn stop(tab_id: &str) -> Option<Vec<u8>> {
    let Recording { file, writer, .. } = recordings().remove(tab_id)?;
    open_library().ok()?;
    // SAFETY: nothing else is added to it.
    let is_complete = unsafe { writer.Finalize() }.is_ok();
    drop(writer);
    let video = std::fs::read(&file).ok().filter(|_| is_complete);
    let _ = std::fs::remove_file(file);
    video
}

/// Two numbers in one, as this library takes sizes and rates.
fn pair(high: u32, low: u32) -> u64 {
    u64::from(high) << 32 | u64::from(low)
}

impl Recording {
    fn new(width: u32, height: u32, look: Look) -> Result<Self> {
        let file = std::env::temp_dir().join(format!("dupla-{}.mp4", uuid::Uuid::new_v4()));
        // SAFETY: the library is open in this thread, and every object is alive while it is used.
        unsafe {
            let writer = MFCreateSinkWriterFromURL(&HSTRING::from(file.as_os_str()), None, None)?;
            let format = |kind| -> Result<_> {
                let format = MFCreateMediaType()?;
                format.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                format.SetGUID(&MF_MT_SUBTYPE, &kind)?;
                format.SetUINT32(
                    &MF_MT_INTERLACE_MODE,
                    MFVideoInterlace_Progressive.0.cast_unsigned(),
                )?;
                format.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height))?;
                format.SetUINT64(&MF_MT_FRAME_RATE, pair(FRAMES_PER_SECOND, 1))?;
                format.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
                Ok(format)
            };
            let video = format(MFVideoFormat_H264)?;
            video.SetUINT32(&MF_MT_AVG_BITRATE, BITS_PER_SECOND)?;
            let stream = writer.AddStream(&video)?;
            let pixels = format(MFVideoFormat_RGB32)?;
            // From the top, as pictures are.
            pixels.SetUINT32(&MF_MT_DEFAULT_STRIDE, width * PIXEL)?;
            writer.SetInputMediaType(stream, &pixels, None)?;
            writer.BeginWriting()?;
            Ok(Self {
                file,
                started: Instant::now(),
                writer,
                stream,
                width,
                height,
                _look: look,
            })
        }
    }

    fn add(&self, pixels: &[u8]) -> Result<()> {
        /// In units of 100 nanoseconds.
        const UNITS: u128 = 100;
        let time = self.started.elapsed().as_nanos() / UNITS;
        let length = FRAME_INTERVAL.as_nanos() / UNITS;
        // SAFETY: the buffer has the size of the picture, and nobody else uses it.
        unsafe {
            let buffer = MFCreateMemoryBuffer(pixels.len() as u32)?;
            let mut place = std::ptr::null_mut();
            buffer.Lock(&mut place, None, None)?;
            place.copy_from_nonoverlapping(pixels.as_ptr(), pixels.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(pixels.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(time as i64)?;
            sample.SetSampleDuration(length as i64)?;
            self.writer.WriteSample(self.stream, &sample)
        }
    }
}

/// The pixels of a picture, with its size or with another one. The video needs even sides.
fn decode(picture: &[u8], size: Option<(u32, u32)>) -> Result<(Vec<u8>, u32, u32)> {
    // SAFETY: the library is open in this thread. The picture and the pixels live until the end.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(picture)?;
        let decoder = factory.CreateDecoderFromStream(
            &stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame: IWICBitmapSource = decoder.GetFrame(0)?.cast()?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        let (width, height) = size.unwrap_or((width & !1, height & !1));
        if width == 0 || height == 0 {
            return Err(Error::empty());
        }
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&frame, width, height, WICBitmapInterpolationModeLinear)?;
        let picture = WICConvertBitmapSource(&GUID_WICPixelFormat32bppBGR, &scaler)?;
        let mut pixels = vec![0; (width * height * PIXEL) as usize];
        picture.CopyPixels(std::ptr::null(), width * PIXEL, &mut pixels)?;
        Ok((pixels, width, height))
    }
}
