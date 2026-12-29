//! What the core asks of the computer. Each system has a file with the same functions, and the
//! rest of the core doesn't know in which one it runs.

#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod here;
#[cfg(windows)]
#[path = "windows.rs"]
mod here;

#[cfg(target_os = "macos")]
pub use here::make_executable;
#[cfg(windows)]
pub use here::{LAUNCHER, helper};

pub use here::{
    BASIC_VARIABLES, LIST_SEPARATOR, NO_FILE, ProcessGroup, TEMPORARY_VARIABLES, arrived_at,
    as_name, can_be_name, clone_file, copy_with_marks, create_private_dir, is_own_program,
    is_same_file, link_file, longest_side, make_picture, mark_as_downloaded, move_new,
    open_private, real_path, system_folders, text_document_page, without_links, without_window,
    write_browser,
};

use std::ffi::OsString;

/// A picture as another file.
#[derive(Debug, Clone, Copy)]
pub struct NewPicture {
    pub format: PictureFormat,
    /// In pixels. A smaller one keeps its size.
    pub longest_side: Option<u32>,
}

#[derive(Debug, Clone, Copy)]
pub enum PictureFormat {
    /// With its quality, up to 100.
    Jpeg(u8),
    Png,
}

/// The `PATH` with the system's own programs.
pub fn system_path() -> OsString {
    let mut path = OsString::new();
    for folder in system_folders() {
        if !path.is_empty() {
            path.push(LIST_SEPARATOR);
        }
        path.push(folder);
    }
    path
}
