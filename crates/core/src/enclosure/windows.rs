//! With an AppContainer, where Windows runs the apps of its store: a program inside can open
//! nothing, unless what it wants to open says that this container can. So this gives it the
//! folders it uses, and the rest of the computer stays closed without naming it.
//!
//! The launcher is a program of the app with the name of the command (`crates/launcher`), which
//! reads what to run from the file beside it.

use std::ffi::c_void;
use std::io::{Error, Result as IoResult};
use std::os::windows::ffi::OsStrExt as _;
use std::os::windows::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

use serde_json::json;
use sha2::{Digest as _, Sha256};
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
    ConvertStringSidToSidW, EXPLICIT_ACCESS_W, GRANT_ACCESS, GetExplicitEntriesFromAclW,
    GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT, SetEntriesInAclW,
    SetNamedSecurityInfoW, TRUSTEE_IS_SID, TRUSTEE_W,
};
use windows::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeleteAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
};
use windows::Win32::Security::{
    ACL, ACL_REVISION, DACL_SECURITY_INFORMATION, EqualSid, FreeSid, GetSecurityDescriptorDacl,
    GetTokenInformation, InitializeAcl, OBJECT_INHERIT_ACE, PROTECTED_DACL_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR, PSID, SUB_CONTAINERS_AND_OBJECTS_INHERIT, TOKEN_QUERY, TOKEN_USER,
    TokenUser, UNPROTECTED_DACL_SECURITY_INFORMATION,
};
use windows::Win32::Storage::FileSystem::{
    DELETE, FILE_ATTRIBUTE_HIDDEN, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
    SetFileAttributesW,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{HSTRING, PWSTR};

use super::{CONFIGURATION, Enclosure, launcher};
use crate::error::Result;
use crate::files;
use crate::system::{self, LAUNCHER};

/// Every container, also the strict ones, which are the launcher's. What it opens is the same for
/// all: Node and the packages of the projects.
const EVERY_CONTAINER: &str = "S-1-15-2-2";
const READS: u32 = FILE_GENERIC_READ.0 | FILE_GENERIC_EXECUTE.0;
/// Without deleting what is inside a folder by the right of the folder: what is closed there
/// could be taken away.
const CHANGES: u32 = READS | FILE_GENERIC_WRITE.0 | DELETE.0;

/// What Node loads first in a container (`crates/launcher/node`).
const PRELOAD: &str = include_str!("../../../launcher/node/preload.cjs");
const PIPES: &str = "dupla_pipes.dll";

/// Writes the launcher, and opens to its container what it uses. Answers the files it has.
pub fn write_launcher(enclosure: &Enclosure<'_>) -> Result<Vec<PathBuf>> {
    let Enclosure {
        person,
        private,
        folder,
        ..
    } = enclosure;
    let container = container_name(private);
    let id = create_container(&container)?;
    let everyone = Sid::parse(EVERY_CONTAINER)?;
    let preload = write_preload(&enclosure.runtime)?;
    allow(&enclosure.runtime, &everyone, READS)?;
    allow(&enclosure.package, &everyone, READS)?;
    allow(private, &id, CHANGES)?;
    close_configuration(folder)?;
    allow(folder, &id, CHANGES)?;

    let mut env: serde_json::Map<_, _> = enclosure
        .env
        .iter()
        .map(|(name, value)| (name.clone(), json!(value)))
        .collect();
    env.insert("PATH".into(), json!(enclosure.path.to_string_lossy()));
    env.insert("USERPROFILE".into(), json!(person));
    for name in ["TEMP", "TMP", "APPDATA", "LOCALAPPDATA"] {
        env.insert(name.into(), json!(private));
    }
    let settings = json!({
        "container": container,
        "node": enclosure.node,
        "preload": preload,
        "program": enclosure.program,
        "env": env,
        "loginCode": enclosure.login_code,
    });
    let launcher = launcher(enclosure.launchers, enclosure.command);
    let settings_file = enclosure
        .launchers
        .join(format!("{}.json", enclosure.command));
    files::write_private(&settings_file, settings.to_string().as_bytes())?;
    place(&std::fs::read(system::helper(LAUNCHER)?)?, &launcher)?;
    Ok(vec![launcher, settings_file])
}

/// Each project has a container of its own, which can't open what is of another.
fn container_name(private: &Path) -> String {
    let digest = Sha256::digest(private.as_os_str().as_encoded_bytes());
    let digest: String = digest[..16].iter().map(|b| format!("{b:02x}")).collect();
    format!("Dupla.{digest}")
}

/// Windows only starts programs in a container that the account of the person has.
fn create_container(name: &str) -> IoResult<Sid> {
    let title = HSTRING::from("Dupla");
    // SAFETY: the texts live until it answers.
    match unsafe { CreateAppContainerProfile(&HSTRING::from(name), &title, &title, None) } {
        Ok(id) => Ok(Sid {
            id,
            is_container: true,
        }),
        Err(error) if error.code() == ERROR_ALREADY_EXISTS.to_hresult() => Sid::of_container(name),
        Err(error) => Err(error.into()),
    }
}

/// Takes away from the account the container of a project that is deleted.
pub fn forget(private: &Path) {
    let name = HSTRING::from(container_name(private));
    // SAFETY: the name lives until it answers. It answers the same when there isn't one.
    if let Err(error) = unsafe { DeleteAppContainerProfile(&name) } {
        tracing::warn!(%error, "Could not delete the container of a project");
    }
}

/// Leaves `bytes` in `target`, which can be running: Windows lets it change its name, but not
/// what it has.
fn place(bytes: &[u8], target: &Path) -> Result<()> {
    if std::fs::read(target).is_ok_and(|current| current == bytes) {
        return Ok(());
    }
    if target.exists() {
        let old = target.with_extension(format!("{}.old", uuid::Uuid::new_v4()));
        std::fs::rename(target, old)?;
    }
    Ok(std::fs::write(target, bytes)?)
}

/// Leaves beside Node what it loads first. The names change with what they have, because one that
/// is in use can't change.
fn write_preload(runtime: &Path) -> Result<PathBuf> {
    let folder = runtime.join("dupla");
    files::create_private_dir(&folder)?;
    let write = |bytes: &[u8], kind: &str| -> Result<PathBuf> {
        let digest = Sha256::digest(bytes);
        let digest: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
        let file = folder.join(format!("{digest}.{kind}"));
        if !file.exists() {
            files::write_private(&file, bytes)?;
        }
        Ok(file)
    };
    let pipes = write(&std::fs::read(system::helper(PIPES)?)?, "node")?;
    let pipes = pipes.file_name().unwrap_or_default().to_string_lossy();
    write(PRELOAD.replace("{pipes}", &pipes).as_bytes(), "cjs")
}

/// What configures other assistants isn't of the program. In a container nothing can be refused by
/// its name, only what exists: what isn't there is created empty and hidden, so that the program
/// can't be the one who creates it.
fn close_configuration(folder: &Path) -> Result<()> {
    for (_, name) in CONFIGURATION {
        let path = folder.join(name);
        if path.symlink_metadata().is_err() {
            if Path::new(name).extension().is_some() {
                std::fs::write(&path, r#"{"mcpServers": {}}"#)?;
            } else {
                std::fs::create_dir(&path)?;
            }
            hide(&path)?;
        }
        close(&path)?;
    }
    Ok(())
}

fn hide(path: &Path) -> IoResult<()> {
    let attributes = path.symlink_metadata()?.file_attributes() | FILE_ATTRIBUTE_HIDDEN.0;
    let attributes = windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(attributes);
    // SAFETY: the name lives until it answers.
    Ok(unsafe { SetFileAttributesW(&HSTRING::from(path.as_os_str()), attributes) }?)
}

/// An account of Windows: a person or a container.
struct Sid {
    id: PSID,
    /// Each function that gives one has its own way to let it go.
    is_container: bool,
}

impl Sid {
    fn of_container(name: &str) -> IoResult<Self> {
        // SAFETY: the name lives until it answers.
        let id = unsafe { DeriveAppContainerSidFromAppContainerName(&HSTRING::from(name)) }?;
        Ok(Self {
            id,
            is_container: true,
        })
    }

    fn parse(text: &str) -> IoResult<Self> {
        let mut id = PSID::default();
        // SAFETY: the text and the place live until it answers.
        unsafe { ConvertStringSidToSidW(&HSTRING::from(text), &mut id) }?;
        Ok(Self {
            id,
            is_container: false,
        })
    }
}

impl Drop for Sid {
    fn drop(&mut self) {
        // SAFETY: it is what the function that made it says, and nobody else has it.
        unsafe {
            if self.is_container {
                FreeSid(self.id);
            } else {
                LocalFree(Some(HLOCAL(self.id.0)));
            }
        }
    }
}

/// Who can open a file, as Windows gives it.
struct Access {
    list: *mut ACL,
    descriptor: PSECURITY_DESCRIPTOR,
}

impl Access {
    fn of(path: &Path) -> IoResult<Self> {
        let mut access = Self {
            list: std::ptr::null_mut(),
            descriptor: PSECURITY_DESCRIPTOR::default(),
        };
        // SAFETY: the name and the places live until it answers.
        let answer = unsafe {
            GetNamedSecurityInfoW(
                &HSTRING::from(path.as_os_str()),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                None,
                None,
                Some(&mut access.list),
                None,
                &mut access.descriptor,
            )
        };
        answer.ok()?;
        Ok(access)
    }

    /// Whether `who` already has at least these `rights`, also for what is created inside.
    fn has(&self, who: &Sid, rights: u32) -> IoResult<bool> {
        let mut count = 0;
        let mut entries: *mut EXPLICIT_ACCESS_W = std::ptr::null_mut();
        // SAFETY: the list is alive. What it answers is an array of that length, which is let go
        // after reading it.
        unsafe {
            GetExplicitEntriesFromAclW(self.list, &mut count, &mut entries).ok()?;
            let known = std::slice::from_raw_parts(entries, count as usize);
            let found = known.iter().any(|entry| {
                entry.grfAccessMode == GRANT_ACCESS
                    && entry.grfAccessPermissions & rights == rights
                    && entry.grfInheritance.contains(OBJECT_INHERIT_ACE)
                    && entry.Trustee.TrusteeForm == TRUSTEE_IS_SID
                    && EqualSid(PSID(entry.Trustee.ptstrName.0.cast()), who.id).is_ok()
            });
            LocalFree(Some(HLOCAL(entries.cast())));
            Ok(found)
        }
    }
}

impl Drop for Access {
    fn drop(&mut self) {
        // SAFETY: the list is inside it, and nobody else has it.
        unsafe { LocalFree(Some(HLOCAL(self.descriptor.0))) };
    }
}

/// Lets `who` do `rights` in `path` and in what is inside, besides who already could.
fn allow(path: &Path, who: &Sid, rights: u32) -> IoResult<()> {
    let known = Access::of(path)?;
    // It takes a while in a folder with many files.
    if known.has(who, rights)? {
        return Ok(());
    }
    let entry = EXPLICIT_ACCESS_W {
        grfAccessPermissions: rights,
        grfAccessMode: GRANT_ACCESS,
        grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
        Trustee: TRUSTEE_W {
            TrusteeForm: TRUSTEE_IS_SID,
            ptstrName: PWSTR(who.id.0.cast()),
            ..Default::default()
        },
    };
    let mut list = std::ptr::null_mut();
    // SAFETY: all of it lives until it answers, and the new list is let go after it is set.
    unsafe {
        SetEntriesInAclW(Some(&[entry]), Some(known.list), &mut list).ok()?;
        let answer = set_access(path, list, false);
        LocalFree(Some(HLOCAL(list.cast())));
        answer
    }
}

/// # Safety
/// `list` has to be a valid one.
unsafe fn set_access(path: &Path, list: *const ACL, is_apart: bool) -> IoResult<()> {
    let parent = if is_apart {
        PROTECTED_DACL_SECURITY_INFORMATION
    } else {
        UNPROTECTED_DACL_SECURITY_INFORMATION
    };
    let mut name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: the name lives until it answers, and who calls gives a valid list.
    let answer = unsafe {
        SetNamedSecurityInfoW(
            PWSTR(name.as_mut_ptr()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | parent,
            None,
            None,
            Some(list),
            None,
        )
    };
    Ok(answer.ok()?)
}

/// Lets only the person and the system open `path`, whatever the folder that has it says.
fn close(path: &Path) -> IoResult<()> {
    let person = person()?;
    let rules = format!("D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;{person})");
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    let (mut list, mut is_there, mut is_default) =
        (std::ptr::null_mut(), false.into(), false.into());
    // SAFETY: all of it lives until each one answers. The list is inside the descriptor, which is
    // let go at the end.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &HSTRING::from(rules),
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )?;
        let answer =
            GetSecurityDescriptorDacl(descriptor, &mut is_there, &mut list, &mut is_default)
                .map_err(Error::from)
                .and_then(|()| set_access(path, list, true));
        LocalFree(Some(HLOCAL(descriptor.0)));
        answer
    }
}

/// The account that runs the app.
fn person() -> IoResult<String> {
    let mut token = HANDLE::default();
    // The structure and the account it points to, which is after it.
    let mut user = [0_u64; 32];
    let mut length = 0;
    let mut text = PWSTR::null();
    // SAFETY: the buffer is bigger than any account, and it is aligned for the structure. The text
    // is let go after it is copied.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let answer = GetTokenInformation(
            token,
            TokenUser,
            Some(user.as_mut_ptr().cast::<c_void>()),
            size_of_val(&user) as u32,
            &mut length,
        );
        CloseHandle(token)?;
        answer?;
        let user = &*user.as_ptr().cast::<TOKEN_USER>();
        ConvertSidToStringSidW(user.User.Sid, &mut text)?;
        let person = text.to_string().unwrap_or_default();
        LocalFree(Some(HLOCAL(text.0.cast())));
        Ok(person)
    }
}

/// Lets open `path`, and what is inside, only who can open the folder where it is now.
pub fn inherit_access(path: &Path) -> IoResult<()> {
    let mut list = ACL::default();
    // SAFETY: a list without entries fits in its header.
    unsafe {
        InitializeAcl(&mut list, size_of::<ACL>() as u32, ACL_REVISION)?;
        set_access(path, &list, false)
    }
}
