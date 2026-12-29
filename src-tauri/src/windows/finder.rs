//! What a file can do on this computer, as in the Explorer.

use std::os::windows::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::PoisonError;

use dupla_core::error::{AppError, ErrorCode, Result};
use dupla_core::{NewPicture, PictureFormat, files, make_picture};
use tauri::{AppHandle, Manager as _, Webview};
use tokio::sync::oneshot;
use windows::ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager};
use windows::Foundation::TypedEventHandler;
use windows::Storage::{IStorageItem, StorageFile, StorageFolder};
use windows::Win32::Foundation::{
    DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, HANDLE, HWND, POINT, S_OK,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HBITMAP, HGDIOBJ, ReleaseDC,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IDataObject,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, IDropSource, IDropSource_Impl,
};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows::Win32::UI::Shell::{
    BHID_DataObject, DROPFILES, FOF_NO_UI, FOFX_RECYCLEONDELETE, FileOperation,
    IDataTransferManagerInterop, IFileOperation, IFileOperationProgressSink,
    IFileOperationProgressSink_Impl, ILCreateFromPathW, ILFree, IShellItem, IShellItemImageFactory,
    SHCreateItemFromParsingName, SHCreateShellItemArrayFromIDLists, SHDoDragDrop,
    SIGDN_FILESYSPATH, SIIGBF_RESIZETOFIT, SIIGBF_THUMBNAILONLY,
};
use windows::core::{BOOL, HRESULT, HSTRING, Interface as _, PCWSTR, Ref, implement};

use crate::{MAIN, texts};

fn unavailable(error: windows::core::Error) -> AppError {
    AppError::internal(error.message())
}

/// Does something with the Explorer in a thread apart: it can take long, and it wants a thread of
/// its own kind.
async fn apart<T: Send + 'static>(
    work: impl FnOnce() -> windows::core::Result<T> + Send + 'static,
) -> Result<T> {
    let opened = move || {
        // SAFETY: it can be asked more than once in the same thread.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        work()
    };
    let (sender, receiver) = oneshot::channel();
    // Not one of the shared ones, which can already be of the other kind.
    std::thread::spawn(move || {
        let _ = sender.send(opened());
    });
    receiver
        .await
        .map_err(AppError::internal)?
        .map_err(unavailable)
}

fn item(path: &Path) -> windows::core::Result<IShellItem> {
    // SAFETY: the name lives until it answers.
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None) }
}

/// What the document `path` looks like, in a PNG of up to `size` points on each side. The system
/// draws it, for every type that a program of the person knows. A type that nobody draws is an
/// error: the interface has better icons than the blank paper of Windows.
pub async fn thumbnail(path: &Path, size: f64) -> Result<Vec<u8>> {
    /// Pixels of a point: enough for the screens that have more.
    const SCALE: f64 = 2.0;
    let document = path.to_path_buf();
    let side = (size * SCALE) as i32;
    let drawn = apart(move || {
        let factory: IShellItemImageFactory = item(&document)?.cast()?;
        // SAFETY: the picture is let go after it is copied.
        unsafe {
            let size = windows::Win32::Foundation::SIZE { cx: side, cy: side };
            let picture = factory.GetImage(size, SIIGBF_RESIZETOFIT | SIIGBF_THUMBNAILONLY)?;
            let png = png_of(picture);
            let _ = DeleteObject(HGDIOBJ(picture.0));
            png
        }
    });
    match drawn.await {
        Ok(png) => Ok(png),
        // The person can have them off for the whole computer.
        Err(_) => draw_picture(path, side.unsigned_abs())
            .await
            .map_err(|error| AppError::new(ErrorCode::NotFound, error.detail)),
    }
}

/// The picture `path` as a PNG, without the Explorer.
async fn draw_picture(path: &Path, side: u32) -> Result<Vec<u8>> {
    let small = std::env::temp_dir().join(format!("dupla-{}.png", uuid::Uuid::new_v4()));
    let new = NewPicture {
        format: PictureFormat::Png,
        longest_side: Some(side),
    };
    let made = make_picture(path, &small, new).await;
    let png = std::fs::read(&small);
    let _ = std::fs::remove_file(&small);
    made?;
    Ok(png?)
}

/// # Safety
/// The picture has to be alive.
unsafe fn png_of(picture: HBITMAP) -> windows::core::Result<Vec<u8>> {
    let mut known = BITMAP::default();
    let mut header = BITMAPINFO::default();
    // SAFETY: the picture is alive, and the pixels fit in a place of their size.
    let pixels = unsafe {
        let read = GetObjectW(
            HGDIOBJ(picture.0),
            size_of::<BITMAP>() as i32,
            Some((&raw mut known).cast()),
        );
        if read == 0 {
            return Err(windows::core::Error::from_thread());
        }
        header.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: known.bmWidth,
            // From the top.
            biHeight: -known.bmHeight,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let mut pixels = vec![0_u8; (known.bmWidth * known.bmHeight * 4) as usize];
        let screen = GetDC(None);
        GetDIBits(
            screen,
            picture,
            0,
            known.bmHeight.cast_unsigned(),
            Some(pixels.as_mut_ptr().cast()),
            &mut header,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, screen);
        pixels
    };
    super::picture::png(&pixels, known.bmWidth as u32, known.bmHeight as u32)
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
                copy_all(path, &target)?;
                Ok(Some(()))
            };
            let (relative, ()) = files::create_numbered("", &name, copy)?;
            Ok(relative.trim_start_matches('/').to_string())
        })
        .collect()
}

/// A file, or a folder with what it has. Links are left out: they could lead anywhere.
fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    let kind = from.symlink_metadata()?.file_type();
    if kind.is_dir() {
        std::fs::create_dir(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copy_all(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else if kind.is_file() {
        // With its mark, if it came from the internet.
        std::fs::copy(from, to)?;
    }
    Ok(())
}

/// The names as the clipboard of Windows has them: each one ends in zero, and the last one in two.
fn names(paths: &[PathBuf]) -> Vec<u16> {
    let mut names = Vec::new();
    for path in paths {
        names.extend(path.as_os_str().encode_wide());
        names.push(0);
    }
    names.push(0);
    names
}

/// Leaves files in the clipboard, to paste them in the Explorer, a mail or a chat.
pub fn copy(paths: &[PathBuf]) -> Result<()> {
    let names = names(paths);
    let start = size_of::<DROPFILES>();
    // SAFETY: the place has the size of the header and the names. The clipboard keeps it, and it is
    // closed whatever happens.
    unsafe {
        OpenClipboard(None).map_err(unavailable)?;
        let copied = (|| {
            EmptyClipboard()?;
            let memory = GlobalAlloc(GMEM_MOVEABLE, start + size_of_val(&names[..]))?;
            let place = GlobalLock(memory).cast::<u8>();
            place.cast::<DROPFILES>().write_unaligned(DROPFILES {
                pFiles: start as u32,
                pt: POINT::default(),
                fNC: BOOL::default(),
                fWide: true.into(),
            });
            place
                .add(start)
                .cast::<u16>()
                .copy_from_nonoverlapping(names.as_ptr(), names.len());
            // It answers an error when nobody else has it, which is how it has to be.
            let _ = GlobalUnlock(memory);
            SetClipboardData(u32::from(CF_HDROP.0), Some(HANDLE(memory.0)))
        })();
        let closed = CloseClipboard();
        copied.and(closed).map_err(unavailable)
    }
}

/// Opens the panel of Windows with where files can be sent (mail, people nearby, other apps).
pub fn share(interface: &Webview, paths: Vec<PathBuf>) -> Result<()> {
    let window = main_window(interface.app_handle())?;
    interface
        .run_on_main_thread(move || {
            if let Err(error) = show_share(HWND(window as *mut _), paths) {
                tracing::warn!(%error, "Could not open the panel to share");
            }
        })
        .map_err(AppError::internal)
}

/// The window of the app, as a number: the one of Windows can't go to another thread.
fn main_window(app: &AppHandle) -> Result<usize> {
    let window = app
        .get_window(MAIN)
        .ok_or_else(|| AppError::new(ErrorCode::NotFound, "window"))?;
    let window = window.hwnd().map_err(AppError::internal)?;
    Ok(window.0 as usize)
}

fn storage_item(path: &Path) -> windows::core::Result<IStorageItem> {
    let name = HSTRING::from(path.as_os_str());
    if path.is_dir() {
        StorageFolder::GetFolderFromPathAsync(&name)?.join()?.cast()
    } else {
        StorageFile::GetFileFromPathAsync(&name)?.join()?.cast()
    }
}

fn show_share(window: HWND, paths: Vec<PathBuf>) -> windows::core::Result<()> {
    let panels: IDataTransferManagerInterop =
        windows::core::factory::<DataTransferManager, IDataTransferManagerInterop>()?;
    // SAFETY: the window is the one of the app, and this is its thread.
    let panel: DataTransferManager = unsafe { panels.GetForWindow(window) }?;
    let give = move |_: Ref<'_, DataTransferManager>, asked: Ref<'_, DataRequestedEventArgs>| {
        if let Some(asked) = asked.as_ref() {
            let data = asked.Request()?.Data()?;
            data.Properties()?
                .SetTitle(&HSTRING::from(texts::SHARE_TITLE))?;
            let items = paths.iter().map(|path| storage_item(path).map(Some));
            let items = items.collect::<windows::core::Result<Vec<_>>>()?;
            let items = windows_collections::IIterable::<IStorageItem>::from(items);
            data.SetStorageItemsReadOnly(&items)?;
        }
        Ok(())
    };
    // The one of the last time would give its own files.
    static LAST: Mutex<Option<i64>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(last) = last.take() {
        panel.RemoveDataRequested(last)?;
    }
    *last = Some(panel.DataRequested(&TypedEventHandler::new(give))?);
    // SAFETY: as above.
    unsafe { panels.ShowShareUIForWindow(window) }
}

/// Puts a file or a folder in the Recycle Bin. Answers where it is there.
pub fn trash(path: &Path) -> Result<PathBuf> {
    let path = path.to_path_buf();
    let work = std::thread::spawn(move || {
        // SAFETY: the library of this thread is open until it ends, and every object is used only
        // here.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            operation.SetOperationFlags(FOF_NO_UI | FOFX_RECYCLEONDELETE)?;
            let place = std::sync::Arc::new(Mutex::new(None));
            let sink: IFileOperationProgressSink = Deleted(std::sync::Arc::clone(&place)).into();
            operation.DeleteItem(&item(&path)?, &sink)?;
            operation.PerformOperations()?;
            let place = place.lock().unwrap_or_else(PoisonError::into_inner).take();
            windows::core::Result::Ok(place)
        }
    });
    work.join()
        .map_err(|_| AppError::internal("the Recycle Bin failed"))?
        .map_err(unavailable)?
        .ok_or_else(|| AppError::internal("the Recycle Bin didn't say where it put it"))
}

/// Hears where Windows puts what it deletes.
#[implement(IFileOperationProgressSink)]
struct Deleted(std::sync::Arc<Mutex<Option<PathBuf>>>);

/// It asks about every step of every operation, and only the end of one matters here.
macro_rules! ignored {
    ($($name:ident($($type:ty),*);)*) => {
        $(fn $name(&self, $(_: $type),*) -> windows::core::Result<()> { Ok(()) })*
    };
}

impl IFileOperationProgressSink_Impl for Deleted_Impl {
    fn PostDeleteItem(
        &self,
        _: u32,
        _: Ref<'_, IShellItem>,
        result: HRESULT,
        place: Ref<'_, IShellItem>,
    ) -> windows::core::Result<()> {
        result.ok()?;
        if let Some(place) = place.as_ref() {
            // SAFETY: the item is alive, and the text is let go after it is copied.
            let path = unsafe {
                let name = place.GetDisplayName(SIGDN_FILESYSPATH)?;
                let path = PathBuf::from(name.to_string().unwrap_or_default());
                windows::Win32::System::Com::CoTaskMemFree(Some(name.0.cast()));
                path
            };
            *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(path);
        }
        Ok(())
    }

    ignored! {
        StartOperations();
        FinishOperations(HRESULT);
        PreRenameItem(u32, Ref<'_, IShellItem>, &PCWSTR);
        PostRenameItem(u32, Ref<'_, IShellItem>, &PCWSTR, HRESULT, Ref<'_, IShellItem>);
        PreMoveItem(u32, Ref<'_, IShellItem>, Ref<'_, IShellItem>, &PCWSTR);
        PostMoveItem(u32, Ref<'_, IShellItem>, Ref<'_, IShellItem>, &PCWSTR, HRESULT, Ref<'_, IShellItem>);
        PreCopyItem(u32, Ref<'_, IShellItem>, Ref<'_, IShellItem>, &PCWSTR);
        PostCopyItem(u32, Ref<'_, IShellItem>, Ref<'_, IShellItem>, &PCWSTR, HRESULT, Ref<'_, IShellItem>);
        PreDeleteItem(u32, Ref<'_, IShellItem>);
        PreNewItem(u32, Ref<'_, IShellItem>, &PCWSTR);
        PostNewItem(u32, Ref<'_, IShellItem>, &PCWSTR, &PCWSTR, u32, HRESULT, Ref<'_, IShellItem>);
        UpdateProgress(u32, u32);
        ResetTimer();
        PauseTimer();
        ResumeTimer();
    }
}

/// Who Windows asks about a drag that starts in the app.
#[implement(IDropSource)]
struct Carrier;

impl IDropSource_Impl for Carrier_Impl {
    fn QueryContinueDrag(&self, is_escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if is_escape.as_bool() {
            DRAGDROP_S_CANCEL
        } else if keys.0 & MK_LBUTTON.0 == 0 {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }

    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// The person carries `paths` out of the interface, to wherever they let them go: the Explorer, a
/// mail, a page or the app itself. Ends when they do.
pub async fn drag(interface: &Webview, paths: Vec<PathBuf>) -> Result<()> {
    let window = main_window(interface.app_handle())?;
    let (ends, ended) = oneshot::channel();
    interface
        .run_on_main_thread(move || {
            // SAFETY: on the thread of the window, which is of the kind this needs.
            let done = unsafe { carry(HWND(window as *mut _), &paths) };
            if let Err(error) = done {
                tracing::warn!(%error, "Could not drag the files");
            }
            let _ = ends.send(());
        })
        .map_err(AppError::internal)?;
    let _ = ended.await;
    Ok(())
}

/// Always a copy: the file stays in the project. It answers when they let them go.
///
/// # Safety
/// On the thread of the window.
unsafe fn carry(window: HWND, paths: &[PathBuf]) -> windows::core::Result<()> {
    // SAFETY: each id is let go at the end, and the rest lives until the drag ends.
    unsafe {
        // They let it go before it started.
        if GetAsyncKeyState(i32::from(VK_LBUTTON.0)) >= 0 {
            return Ok(());
        }
        let ids: Vec<_> = paths
            .iter()
            .map(|path| ILCreateFromPathW(&HSTRING::from(path.as_os_str())))
            .filter(|id| !id.is_null())
            .collect();
        let known: Vec<_> = ids.iter().map(|id| id.cast_const()).collect();
        let carried = SHCreateShellItemArrayFromIDLists(&known).and_then(|items| {
            let data: IDataObject = items.BindToHandler(None, &BHID_DataObject)?;
            let source: IDropSource = Carrier.into();
            // It draws the files under the pointer.
            SHDoDragDrop(Some(window), &data, &source, DROPEFFECT_COPY)
        });
        for id in ids {
            ILFree(Some(id.cast_const()));
        }
        carried.map(drop)
    }
}
