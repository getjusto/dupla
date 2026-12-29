//! Connects the programs of a container with the rest of this same computer, which Windows doesn't.
//!
//! `node/preload.cjs` asks here for a port instead of listening in it. This listens there, only for
//! this computer, and brings each connection to a pipe of the container. It also asks here to reach
//! a port, and then the pipe where it asked is the connection.

use std::collections::HashMap;
use std::ffi::c_void;
use std::io::{ErrorKind, Result};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader, copy_bidirectional};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::AbortHandle;
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::core::{HSTRING, PWSTR};

/// Windows says that every place of a pipe is taken.
const ALL_BUSY: i32 = 231;
const BUSY_WAIT: Duration = Duration::from_millis(20);

#[derive(Deserialize)]
#[serde(untagged)]
enum Question {
    /// 0 is any port that is free.
    Listen {
        listen: u16,
        pipe: String,
    },
    Close {
        close: u16,
    },
    Connect {
        connect: u16,
    },
}

/// What the bridge listens to, by its port.
type Ports = Arc<Mutex<HashMap<u16, AbortHandle>>>;

pub struct Bridge {
    name: String,
    _runtime: tokio::runtime::Runtime,
}

impl Bridge {
    /// Opens it for the programs of `container`.
    pub fn open(container: PSID) -> Result<Self> {
        let container = text_of(container)?;
        let id = std::process::id();
        let mut session = 0;
        // SAFETY: it only writes the number.
        unsafe { ProcessIdToSessionId(id, &mut session) }?;
        // Where Windows keeps the pipes that the container calls `LOCAL`.
        let inside = format!(r"\\.\pipe\Sessions\{session}\AppContainerNamedObjects\{container}\");
        let name = format!(r"\\.\pipe\dupla-{id}");
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()?;
        let entered = runtime.enter();
        // Here, so that it is there before the program starts.
        let first = server(&name, &container, true)?;
        drop(entered);
        runtime.spawn(answer_all(first, name.clone(), container, inside));
        Ok(Self {
            name,
            _runtime: runtime,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

fn text_of(id: PSID) -> Result<String> {
    let mut text = PWSTR::null();
    // SAFETY: the account is valid. The text is let go after it is copied.
    unsafe {
        ConvertSidToStringSidW(id, &mut text)?;
        let copy = text.to_string().unwrap_or_default();
        LocalFree(Some(HLOCAL(text.0.cast())));
        Ok(copy)
    }
}

/// One place of the pipe where the container asks. Only the person and the container open it.
fn server(name: &str, container: &str, is_first: bool) -> Result<NamedPipeServer> {
    let rules = HSTRING::from(format!("D:P(A;;GA;;;OW)(A;;GRGW;;;{container})"));
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: all of it lives until each one answers, and the descriptor is let go at the end.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &rules,
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )?;
        let mut attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        };
        let server = ServerOptions::new()
            .first_pipe_instance(is_first)
            .reject_remote_clients(true)
            .create_with_security_attributes_raw(name, (&raw mut attributes).cast::<c_void>());
        LocalFree(Some(HLOCAL(descriptor.0)));
        server
    }
}

async fn answer_all(first: NamedPipeServer, name: String, container: String, inside: String) {
    let ports = Ports::default();
    let mut pipe = first;
    loop {
        if pipe.connect().await.is_err() {
            return;
        }
        let Ok(next) = server(&name, &container, false) else {
            return;
        };
        let asked = std::mem::replace(&mut pipe, next);
        let (ports, inside) = (Arc::clone(&ports), inside.clone());
        tokio::spawn(async move {
            let _ = answer(asked, ports, inside).await;
        });
    }
}

async fn answer(pipe: NamedPipeServer, ports: Ports, inside: String) -> Result<()> {
    let mut pipe = BufReader::new(pipe);
    let mut question = String::new();
    pipe.read_line(&mut question).await?;
    let answer = match serde_json::from_str(&question)? {
        Question::Listen { listen, pipe } => {
            // A name and nothing else: this can open any pipe of the person.
            let is_name = pipe.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
            if is_name {
                start_listening(listen, format!("{inside}{pipe}"), &ports).await
            } else {
                json!({"error": "EINVAL"})
            }
        }
        Question::Close { close } => {
            let port = ports
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&close);
            if let Some(port) = port {
                port.abort();
            }
            json!({})
        }
        Question::Connect { connect } => {
            let mut page = match TcpStream::connect((Ipv4Addr::LOCALHOST, connect)).await {
                Ok(page) => page,
                Err(_) => TcpStream::connect((Ipv6Addr::LOCALHOST, connect)).await?,
            };
            // What came with the question is already of the connection.
            copy_bidirectional(&mut pipe, &mut page).await?;
            return Ok(());
        }
    };
    pipe.write_all(answer.to_string().as_bytes()).await?;
    pipe.flush().await?;
    // Until it reads it: closing the pipe loses what wasn't read.
    let mut rest = String::new();
    let _ = pipe.read_line(&mut rest).await;
    Ok(())
}

async fn start_listening(port: u16, pipe: String, ports: &Ports) -> Value {
    let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await {
        Ok(listener) => listener,
        Err(error) if error.kind() == ErrorKind::AddrInUse => {
            return json!({"error": "EADDRINUSE"});
        }
        Err(_) => return json!({"error": "EACCES"}),
    };
    let Ok(address) = listener.local_addr() else {
        return json!({"error": "EACCES"});
    };
    let task = tokio::spawn(async move {
        while let Ok((connection, _)) = listener.accept().await {
            tokio::spawn(carry(connection, pipe.clone()));
        }
    });
    ports
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(address.port(), task.abort_handle());
    json!({"port": address.port()})
}

/// Brings a connection to the program, and back.
async fn carry(mut connection: TcpStream, pipe: String) -> Result<()> {
    let mut inside = loop {
        match ClientOptions::new().open(&pipe) {
            Err(error) if error.raw_os_error() == Some(ALL_BUSY) => {
                tokio::time::sleep(BUSY_WAIT).await;
            }
            opened => break opened?,
        }
    };
    copy_bidirectional(&mut connection, &mut inside).await?;
    Ok(())
}
