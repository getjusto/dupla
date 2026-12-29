//! Lets Node start other programs inside a container of Windows.
//!
//! Node talks to the programs it starts through pipes with a name, and in a container Windows
//! only lets create the ones whose name says they are of the container. Node doesn't know it, and
//! waits without end. `libuv` fixed it in its version 1.53.0, which no Node has yet
//! (<https://github.com/nodejs/node/issues/66374>). Until then, Node loads this first, and the
//! names it asks Windows for go through here. Nothing of Node changes on the disk.
//!
//! Once `NODE_VERSION` (`crates/core/src/programs.rs`) has that `libuv`, this crate can go.

#![cfg(windows)]

use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::OnceLock;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    FILE_CREATION_DISPOSITION, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_MODE,
};
use windows::Win32::System::Diagnostics::Debug::{
    IMAGE_DIRECTORY_ENTRY_IMPORT, IMAGE_NT_HEADERS64,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{PAGE_PROTECTION_FLAGS, PAGE_READWRITE, VirtualProtect};
use windows::Win32::System::Pipes::NAMED_PIPE_MODE;
use windows::Win32::System::SystemServices::{
    IMAGE_DOS_HEADER, IMAGE_IMPORT_BY_NAME, IMAGE_IMPORT_DESCRIPTOR,
};

/// How `libuv` calls its pipes, and how they have to be called in a container.
const NAMES: &CStr = c"\\\\?\\pipe\\uv\\";
const NAMES_INSIDE: &str = r"\\.\pipe\LOCAL\uv-";

type CreateNamedPipe = unsafe extern "system" fn(
    *const c_char,
    FILE_FLAGS_AND_ATTRIBUTES,
    NAMED_PIPE_MODE,
    u32,
    u32,
    u32,
    u32,
    *const c_void,
) -> HANDLE;
type CreateFile = unsafe extern "system" fn(
    *const c_char,
    u32,
    FILE_SHARE_MODE,
    *const c_void,
    FILE_CREATION_DISPOSITION,
    FILE_FLAGS_AND_ATTRIBUTES,
    HANDLE,
) -> HANDLE;

/// The functions of Windows that took their place.
static CREATE_NAMED_PIPE: OnceLock<CreateNamedPipe> = OnceLock::new();
static CREATE_FILE: OnceLock<CreateFile> = OnceLock::new();

/// The name to ask Windows for instead of `name`. `None` when it can stay.
unsafe fn inside(name: *const c_char) -> Option<CString> {
    if name.is_null() {
        return None;
    }
    // SAFETY: who calls gives a text that ends in zero.
    let name = unsafe { CStr::from_ptr(name) }.to_str().ok()?;
    let rest = name.strip_prefix(NAMES.to_str().ok()?)?;
    CString::new(format!("{NAMES_INSIDE}{rest}")).ok()
}

unsafe extern "system" fn create_named_pipe(
    name: *const c_char,
    open: FILE_FLAGS_AND_ATTRIBUTES,
    mode: NAMED_PIPE_MODE,
    instances: u32,
    out_size: u32,
    in_size: u32,
    timeout: u32,
    security: *const c_void,
) -> HANDLE {
    let Some(create) = CREATE_NAMED_PIPE.get() else {
        return HANDLE::default();
    };
    // SAFETY: the same call that was made, with another name that lives until it answers.
    unsafe {
        let changed = inside(name);
        let name = changed.as_ref().map_or(name, |changed| changed.as_ptr());
        create(
            name, open, mode, instances, out_size, in_size, timeout, security,
        )
    }
}

unsafe extern "system" fn create_file(
    name: *const c_char,
    access: u32,
    share: FILE_SHARE_MODE,
    security: *const c_void,
    disposition: FILE_CREATION_DISPOSITION,
    flags: FILE_FLAGS_AND_ATTRIBUTES,
    template: HANDLE,
) -> HANDLE {
    let Some(create) = CREATE_FILE.get() else {
        return HANDLE::default();
    };
    // SAFETY: as above.
    unsafe {
        let changed = inside(name);
        let name = changed.as_ref().map_or(name, |changed| changed.as_ptr());
        create(name, access, share, security, disposition, flags, template)
    }
}

/// Node calls this when it loads the file. Answers what the module offers: nothing.
///
/// # Safety
/// Node gives both.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_register_module_v1(
    _: *mut c_void,
    exports: *mut c_void,
) -> *mut c_void {
    // SAFETY: Node only runs one thread when it loads its first module.
    unsafe {
        replace(
            c"CreateNamedPipeA",
            create_named_pipe as *const c_void,
            |real| {
                // SAFETY: it is the function with that name, which has that signature.
                let _ = CREATE_NAMED_PIPE
                    .set(std::mem::transmute::<*const c_void, CreateNamedPipe>(real));
            },
        );
        replace(c"CreateFileA", create_file as *const c_void, |real| {
            // SAFETY: as above.
            let _ = CREATE_FILE.set(std::mem::transmute::<*const c_void, CreateFile>(real));
        });
    }
    exports
}

/// The version of Node's interface that this uses.
#[unsafe(no_mangle)]
pub extern "C" fn node_api_module_get_api_version_v1() -> i32 {
    8
}

/// Changes, in the list of functions that Node takes from Windows, the one called `name`. `keep`
/// gets the one that was there first.
///
/// # Safety
/// `new` has to have the signature of that function, and nobody can be calling it now.
unsafe fn replace(name: &CStr, new: *const c_void, keep: impl FnOnce(*const c_void)) {
    // SAFETY: the program is in memory as its own headers say, and Windows already read them to
    // start it. Each address is relative to where the program starts.
    unsafe {
        let Ok(program) = GetModuleHandleW(None) else {
            return;
        };
        let start = program.0.cast::<u8>().cast_const();
        let dos = &*start.cast::<IMAGE_DOS_HEADER>();
        let headers = &*start
            .offset(dos.e_lfanew as isize)
            .cast::<IMAGE_NT_HEADERS64>();
        let imports = headers.OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT.0 as usize];
        let mut library = start
            .add(imports.VirtualAddress as usize)
            .cast::<IMAGE_IMPORT_DESCRIPTOR>();
        let mut keep = Some(keep);
        while (*library).Name != 0 {
            let mut asked = start
                .add((*library).Anonymous.OriginalFirstThunk as usize)
                .cast::<usize>();
            let mut found = start
                .add((*library).FirstThunk as usize)
                .cast::<*const c_void>()
                .cast_mut();
            while *asked != 0 {
                // The ones of the highest bit go by number, and not by name.
                if *asked & (1 << (usize::BITS - 1)) == 0 {
                    let function = start.add(*asked).cast::<IMAGE_IMPORT_BY_NAME>();
                    let known = CStr::from_ptr((&raw const (*function).Name).cast::<c_char>());
                    if known == name {
                        if let Some(keep) = keep.take() {
                            keep(*found);
                        }
                        write(found, new);
                    }
                }
                asked = asked.add(1);
                found = found.add(1);
            }
            library = library.add(1);
        }
    }
}

/// # Safety
/// `place` has to be one of the list.
unsafe fn write(place: *mut *const c_void, value: *const c_void) {
    let size = size_of::<*const c_void>();
    let mut before = PAGE_PROTECTION_FLAGS::default();
    // SAFETY: the place is in the program, which is only closed to writing.
    unsafe {
        if VirtualProtect(place.cast(), size, PAGE_READWRITE, &mut before).is_ok() {
            *place = value;
            let _ = VirtualProtect(place.cast(), size, before, &mut before);
        }
    }
}
