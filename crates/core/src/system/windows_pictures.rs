//! Pictures, with the codecs of Windows. The ones of an iPhone need the extension of Microsoft's
//! store, which most computers already have.

use std::path::Path;

use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_ContainerFormatPng,
    GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat32bppBGRA, IWICBitmapFrameDecode,
    IWICBitmapSource, IWICImagingFactory, WICBitmapEncoderNoCache, WICBitmapInterpolationModeFant,
    WICBitmapTransformFlipHorizontal, WICBitmapTransformOptions, WICBitmapTransformRotate90,
    WICBitmapTransformRotate180, WICBitmapTransformRotate270, WICConvertBitmapSource,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::Storage::FileSystem::FILE_ACCESS_RIGHTS;
use windows::Win32::System::Com::StructuredStorage::{PROPBAG2, PROPVARIANT, PropVariantToUInt32};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{HSTRING, Interface as _, PWSTR, Result, w};

use super::super::{NewPicture, PictureFormat};

/// The library of the system, while this thread uses it.
struct Library {
    factory: Option<IWICImagingFactory>,
}

impl Library {
    fn open() -> Result<Self> {
        // SAFETY: each one that goes well has its end in `drop`.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        // SAFETY: the library of this thread is open.
        let factory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) };
        let mut library = Self { factory: None };
        library.factory = Some(factory?);
        Ok(library)
    }

    fn factory(&self) -> &IWICImagingFactory {
        self.factory.as_ref().expect("it is there until the end")
    }

    fn read(&self, picture: &Path) -> Result<IWICBitmapFrameDecode> {
        // SAFETY: the name lives until it answers.
        unsafe {
            self.factory()
                .CreateDecoderFromFilename(
                    &HSTRING::from(picture.as_os_str()),
                    None,
                    GENERIC_READ,
                    WICDecodeMetadataCacheOnDemand,
                )?
                .GetFrame(0)
        }
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        self.factory = None;
        // SAFETY: nothing of the library is left in this thread.
        unsafe { CoUninitialize() };
    }
}

pub fn longest_side(picture: &Path) -> Result<u32> {
    let library = Library::open()?;
    let (width, height) = size(&library.read(picture)?.cast()?)?;
    Ok(width.max(height))
}

fn size(picture: &IWICBitmapSource) -> Result<(u32, u32)> {
    let (mut width, mut height) = (0, 0);
    // SAFETY: both live until it answers.
    unsafe { picture.GetSize(&mut width, &mut height) }?;
    Ok((width, height))
}

/// How a camera was held: what is kept is the picture without turning it.
fn turn(frame: &IWICBitmapFrameDecode) -> WICBitmapTransformOptions {
    let orientation = || -> Result<u32> {
        // SAFETY: the frame is alive, and the name is one of the system.
        unsafe {
            let mut value = PROPVARIANT::default();
            frame
                .GetMetadataQueryReader()?
                .GetMetadataByName(w!("System.Photo.Orientation"), &mut value)?;
            PropVariantToUInt32(&value)
        }
    };
    let flipped = WICBitmapTransformFlipHorizontal.0;
    WICBitmapTransformOptions(match orientation().unwrap_or(1) {
        2 => flipped,
        3 => WICBitmapTransformRotate180.0,
        4 => WICBitmapTransformRotate180.0 | flipped,
        5 => WICBitmapTransformRotate270.0 | flipped,
        6 => WICBitmapTransformRotate90.0,
        7 => WICBitmapTransformRotate90.0 | flipped,
        8 => WICBitmapTransformRotate270.0,
        _ => 0,
    })
}

pub fn write(source: &Path, target: &Path, new: NewPicture) -> Result<()> {
    let library = Library::open()?;
    let factory = library.factory();
    let frame = library.read(source)?;
    let options = turn(&frame);
    let mut picture: IWICBitmapSource = frame.cast()?;
    let (width, height) = size(&picture)?;
    // SAFETY: every object is alive until the end, and the library is of this thread.
    unsafe {
        if let Some(side) = new.longest_side.filter(|side| *side < width.max(height)) {
            let scale = f64::from(side) / f64::from(width.max(height));
            let scaled = |length: u32| ((f64::from(length) * scale).round() as u32).max(1);
            let scaler = factory.CreateBitmapScaler()?;
            scaler.Initialize(
                &picture,
                scaled(width),
                scaled(height),
                WICBitmapInterpolationModeFant,
            )?;
            picture = scaler.cast()?;
        }
        if options.0 != 0 {
            // It can only turn what is already in memory.
            let whole = factory.CreateBitmapFromSource(
                &picture,
                windows::Win32::Graphics::Imaging::WICBitmapCacheOnLoad,
            )?;
            let rotator = factory.CreateBitmapFlipRotator()?;
            rotator.Initialize(&whole, options)?;
            picture = rotator.cast()?;
        }
        let (container, mut pixels) = match new.format {
            PictureFormat::Jpeg(_) => (GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR),
            PictureFormat::Png => (GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA),
        };
        let picture = WICConvertBitmapSource(&pixels, &picture)?;
        let (width, height) = size(&picture)?;

        let file = factory.CreateStream()?;
        let generic_write = FILE_ACCESS_RIGHTS(windows::Win32::Foundation::GENERIC_WRITE.0);
        file.InitializeFromFilename(&HSTRING::from(target.as_os_str()), generic_write.0)?;
        let encoder = factory.CreateEncoder(&container, std::ptr::null())?;
        encoder.Initialize(&file, WICBitmapEncoderNoCache)?;
        let (mut frame, mut settings) = (None, None);
        encoder.CreateNewFrame(&mut frame, &mut settings)?;
        let frame = frame.ok_or_else(windows::core::Error::empty)?;
        if let (PictureFormat::Jpeg(quality), Some(settings)) = (new.format, &settings) {
            let mut name: Vec<u16> = "ImageQuality\0".encode_utf16().collect();
            let option = PROPBAG2 {
                pstrName: PWSTR(name.as_mut_ptr()),
                ..Default::default()
            };
            settings.Write(1, &option, &VARIANT::from(f32::from(quality) / 100.0))?;
        }
        frame.Initialize(settings.as_ref())?;
        frame.SetSize(width, height)?;
        frame.SetPixelFormat(&mut pixels)?;
        frame.WriteSource(&picture, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()
    }
}
