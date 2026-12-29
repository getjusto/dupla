//! What the assistants run on Windows when they call the program of a project by its name. It has
//! that name, and starts the real one closed in a container. What to run is in the file beside it,
//! which `crates/core/src/enclosure/windows.rs` writes.

#[cfg(windows)]
mod bridge;
#[cfg(windows)]
mod container;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    match windows::run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("Dupla could not start this program: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Only for Windows.");
}

#[cfg(windows)]
mod windows {
    use std::io::Result;
    use std::path::PathBuf;
    use std::process::ExitCode;

    use serde::Deserialize;

    use crate::container::{self, Closed};

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Settings {
        Closed(Closed),
        /// It stands in for the browser of an assistant that signs in.
        #[serde(rename_all = "camelCase")]
        Browser {
            saves_address_in: PathBuf,
        },
    }

    pub fn run() -> Result<ExitCode> {
        let me = std::env::current_exe()?;
        let settings = std::fs::read(me.with_extension("json"))?;
        match serde_json::from_slice(&settings)? {
            Settings::Closed(program) => container::run(&program),
            Settings::Browser { saves_address_in } => {
                let address = std::env::args().nth(1).unwrap_or_default();
                // In one step: the app reads it as soon as it is there.
                let new = saves_address_in.with_extension("new");
                std::fs::write(&new, address.trim_matches('"'))?;
                std::fs::rename(new, saves_address_in)?;
                Ok(ExitCode::SUCCESS)
            }
        }
    }
}
