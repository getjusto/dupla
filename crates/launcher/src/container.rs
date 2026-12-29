//! Starts a program in a container of Windows, and waits for it.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString, c_void};
use std::io::{Error, Result};
use std::os::windows::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde::Deserialize;
use windows::Win32::Foundation::{
    CloseHandle, HANDLE, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, STATUS_DLL_INIT_FAILED,
    SetHandleInformation,
};
use windows::Win32::Security::Isolation::DeriveAppContainerSidFromAppContainerName;
use windows::Win32::Security::{
    DeriveCapabilitySidsFromName, PSID, SECURITY_CAPABILITIES, SID_AND_ATTRIBUTES,
};
use windows::Win32::System::Console::{
    GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetConsoleCtrlHandler,
};
use windows::Win32::System::JobObjects::{
    CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject,
};
use windows::Win32::System::Threading::{
    CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE, InitializeProcThreadAttributeList,
    LPPROC_THREAD_ATTRIBUTE_LIST, PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_JOB_LIST,
    PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, PROCESS_INFORMATION, STARTF_USESTDHANDLES,
    STARTUPINFOEXW, UpdateProcThreadAttribute, WaitForSingleObject,
};
use windows::Win32::System::WindowsProgramming::PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT;
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR};

use crate::bridge::Bridge;

/// Of `SID_AND_ATTRIBUTES`: the container has it.
const ENABLED: u32 = 4;
/// What a program can do in its container.
const CAPABILITIES: [&str; 3] = [
    "internetClient",
    // In some networks the internet itself is behind an address of the house.
    "privateNetworkClientServer",
    // Windows reads there how to connect. What other programs keep in the registry stays closed,
    // but not the variables of the person: nothing can refuse them to a container.
    "registryRead",
];
/// What it takes from who runs it. Without the first ones Windows itself fails.
const INHERITED: [&str; 14] = [
    "SystemRoot",
    "SystemDrive",
    "windir",
    "ComSpec",
    "PATHEXT",
    "OS",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "ProgramData",
    "ProgramFiles",
    "USERNAME",
    "LANG",
    "TERM",
    "TZ",
];

/// A program and the container where it runs.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Closed {
    container: String,
    node: PathBuf,
    preload: PathBuf,
    program: PathBuf,
    env: BTreeMap<String, String>,
    login_code: Option<String>,
}

/// Runs the program with the arguments of this one, and answers how it ended.
pub fn run(closed: &Closed) -> Result<ExitCode> {
    // SAFETY: the function only answers. Ctrl+C is for the program: this ends when it does.
    unsafe { SetConsoleCtrlHandler(Some(ignore), true) }?;
    // SAFETY: the name lives until it answers. The account is for as long as this runs.
    let container =
        unsafe { DeriveAppContainerSidFromAppContainerName(&HSTRING::from(&closed.container)) }?;
    let bridge = Bridge::open(container)?;
    let environment = environment(closed, &bridge);
    let line = command_line(closed);
    let process = start(&closed.node, line, &environment, container)?;
    let mut code = 1;
    // SAFETY: the process is open until the end of this one.
    unsafe {
        WaitForSingleObject(process, INFINITE);
        GetExitCodeProcess(process, &mut code)?;
    }
    // Windows ends it before it starts, and without a word.
    if code.cast_signed() == STATUS_DLL_INIT_FAILED.0 {
        return Err(Error::other(
            "it can't start inside another sandbox. Run it outside of that one.",
        ));
    }
    // A code of Windows doesn't fit in an `ExitCode`. What was left open ends with this.
    std::process::exit(code.cast_signed())
}

unsafe extern "system" fn ignore(_: u32) -> BOOL {
    true.into()
}

/// The variables as Windows takes them: each one ends in zero, and the last one in two.
fn environment(closed: &Closed, bridge: &Bridge) -> Vec<u16> {
    let quoted = |path: &Path| path.to_string_lossy().replace('\\', r"\\");
    let options = format!(
        // Without the first two Node looks for where each file really is before loading anything.
        "--preserve-symlinks --preserve-symlinks-main --require \"{}\"",
        quoted(&closed.preload)
    );
    let names = INHERITED.into_iter().chain(closed.login_code.as_deref());
    let mut all: BTreeMap<String, OsString> = names
        .filter_map(|name| Some((name.to_string(), std::env::var_os(name)?)))
        .collect();
    let own = closed.env.iter();
    all.extend(own.map(|(name, value)| (name.clone(), value.into())));
    // The programs it starts are in the container too.
    all.insert("NODE_OPTIONS".to_string(), options.into());
    all.insert("DUPLA_BRIDGE".to_string(), bridge.name().into());
    let mut block = Vec::new();
    for (name, value) in all {
        block.extend(name.encode_utf16());
        block.push(u16::from(b'='));
        block.extend(value.encode_wide());
        block.push(0);
    }
    block.push(0);
    block
}

fn command_line(closed: &Closed) -> Vec<u16> {
    let mut line = Vec::new();
    let own = [closed.node.as_os_str(), closed.program.as_os_str()];
    let given: Vec<OsString> = std::env::args_os().skip(1).collect();
    for argument in own.into_iter().chain(given.iter().map(OsString::as_os_str)) {
        if !line.is_empty() {
            line.push(u16::from(b' '));
        }
        quote(argument, &mut line);
    }
    line.push(0);
    line
}

/// Writes an argument as programs read it back: a quote is `\"`, and what is before one is twice.
fn quote(argument: &OsStr, line: &mut Vec<u16>) {
    const QUOTE: u16 = b'"' as u16;
    const BACKSLASH: u16 = b'\\' as u16;
    line.push(QUOTE);
    let mut backslashes = 0;
    for unit in argument.encode_wide() {
        match unit {
            BACKSLASH => backslashes += 1,
            QUOTE => {
                line.extend(std::iter::repeat_n(BACKSLASH, backslashes + 1));
                backslashes = 0;
            }
            _ => backslashes = 0,
        }
        line.push(unit);
    }
    line.extend(std::iter::repeat_n(BACKSLASH, backslashes));
    line.push(QUOTE);
}

/// What a process starts with, besides what every one has.
struct Attributes(Vec<usize>);

impl Attributes {
    fn new(count: u32) -> Result<Self> {
        let mut size = 0;
        // SAFETY: the first call only answers the size, as an error. The second one writes in a
        // place of that size.
        unsafe {
            let _ = InitializeProcThreadAttributeList(None, count, None, &mut size);
            let mut list = Self(vec![0; size.div_ceil(size_of::<usize>())]);
            InitializeProcThreadAttributeList(Some(list.list()), count, None, &mut size)?;
            Ok(list)
        }
    }

    fn list(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        LPPROC_THREAD_ATTRIBUTE_LIST(self.0.as_mut_ptr().cast())
    }

    /// `value` has to live as long as the list.
    fn set<T>(&mut self, attribute: u32, value: &[T]) -> Result<()> {
        // SAFETY: the list was made for as many as are set, and the size is the one of the value.
        Ok(unsafe {
            UpdateProcThreadAttribute(
                self.list(),
                0,
                attribute as usize,
                Some(value.as_ptr().cast::<c_void>()),
                size_of_val(value),
                None,
                None,
            )
        }?)
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: the list was made in `new`.
        unsafe { DeleteProcThreadAttributeList(self.list()) };
    }
}

fn start(node: &Path, mut line: Vec<u16>, environment: &[u16], container: PSID) -> Result<HANDLE> {
    let mut capabilities = CAPABILITIES
        .into_iter()
        .map(capability)
        .collect::<Result<Vec<_>>>()?;
    let security = [SECURITY_CAPABILITIES {
        AppContainerSid: container,
        Capabilities: capabilities.as_mut_ptr(),
        CapabilityCount: capabilities.len() as u32,
        Reserved: 0,
    }];
    let group = [group()?];
    let standard = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|which| {
        // SAFETY: it only answers one of this process, which stays open.
        unsafe { GetStdHandle(which) }.unwrap_or_default()
    });
    let mut inherited: Vec<HANDLE> = Vec::new();
    for handle in standard {
        let is_open = !handle.is_invalid() && handle != INVALID_HANDLE_VALUE;
        if is_open && !inherited.contains(&handle) {
            // SAFETY: the handle is open.
            unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT) }?;
            inherited.push(handle);
        }
    }

    let mut attributes = Attributes::new(4)?;
    attributes.set(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &security)?;
    // Without what every container of Windows can open.
    let strict = [PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT];
    attributes.set(
        PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY,
        &strict,
    )?;
    attributes.set(PROC_THREAD_ATTRIBUTE_JOB_LIST, &group)?;
    if !inherited.is_empty() {
        attributes.set(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &inherited)?;
    }
    let mut startup = STARTUPINFOEXW {
        lpAttributeList: attributes.list(),
        ..Default::default()
    };
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    [
        startup.StartupInfo.hStdInput,
        startup.StartupInfo.hStdOutput,
        startup.StartupInfo.hStdError,
    ] = standard;
    let node: Vec<u16> = node.as_os_str().encode_wide().chain([0]).collect();
    let mut process = PROCESS_INFORMATION::default();
    // SAFETY: everything lives until it answers. The group is never closed: what is in it ends
    // with this process.
    unsafe {
        CreateProcessW(
            PCWSTR(node.as_ptr()),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            !inherited.is_empty(),
            EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
            Some(environment.as_ptr().cast::<c_void>()),
            None,
            &startup.StartupInfo,
            &mut process,
        )?;
        CloseHandle(process.hThread)?;
    }
    Ok(process.hProcess)
}

/// Something a container can do, as an account of Windows. It is for as long as this runs.
fn capability(name: &str) -> Result<SID_AND_ATTRIBUTES> {
    let (mut groups, mut group_count) = (std::ptr::null_mut(), 0);
    let (mut ids, mut count) = (std::ptr::null_mut(), 0);
    // SAFETY: the name and the places live until it answers. It answers one or more.
    unsafe {
        DeriveCapabilitySidsFromName(
            &HSTRING::from(name),
            &mut groups,
            &mut group_count,
            &mut ids,
            &mut count,
        )?;
        Ok(SID_AND_ATTRIBUTES {
            Sid: *ids,
            Attributes: ENABLED,
        })
    }
}

/// Everything the program starts, which ends with this process.
fn group() -> Result<HANDLE> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: a group without a name, and a structure with the size it says.
    unsafe {
        let group = CreateJobObjectW(None, None)?;
        SetInformationJobObject(
            group,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        )?;
        Ok(group)
    }
}
