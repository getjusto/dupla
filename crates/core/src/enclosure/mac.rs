//! With `sandbox-exec` of macOS, the one Codex uses too. The launcher is a script.

use std::path::PathBuf;

use super::{CONFIGURATION, Enclosure, launcher};
use crate::error::Result;
use crate::files;
use crate::system;

const SANDBOX: &str = "/usr/bin/sandbox-exec";
/// What the program can do, in the language of macOS's sandbox.
const RULES: &str = include_str!("../program.sb");

/// Writes the launcher. Answers the files it has.
pub fn write_launcher(enclosure: &Enclosure<'_>) -> Result<Vec<PathBuf>> {
    let Enclosure {
        person,
        private,
        folder,
        env,
        ..
    } = enclosure;
    let paths = [
        ("PERSON", person.clone()),
        ("DATA", enclosure.data.clone()),
        ("RUNTIME", enclosure.runtime.clone()),
        ("PACKAGE", enclosure.package.clone()),
        ("PRIVATE", private.clone()),
        ("FOLDER", folder.clone()),
    ];
    let paths = paths
        .into_iter()
        .chain(CONFIGURATION.map(|(name, file)| (name, folder.join(file))));

    let quoted = |text: &str| format!("'{}'", text.replace('\'', r"'\''"));
    let mut script = String::from(
        "#!/bin/sh\n# Dupla writes this file. Runs the program closed in its project.\n",
    );
    script.push_str("exec /usr/bin/env -i");
    let fixed = [
        ("HOME", person.to_string_lossy()),
        ("TMPDIR", private.to_string_lossy()),
        ("PATH", enclosure.path.to_string_lossy()),
    ];
    for (name, value) in &fixed {
        script.push_str(&format!(" {name}={}", quoted(value)));
    }
    for name in ["USER", "LANG", "TERM", "TZ"] {
        script.push_str(&format!(" {name}=\"${name}\""));
    }
    for (name, value) in *env {
        script.push_str(&format!(" {name}={}", quoted(value)));
    }
    // Only the sign-in has it.
    if let Some(name) = enclosure.login_code {
        script.push_str(&format!(" ${{{name}:+{name}=\"${name}\"}}"));
    }
    script.push_str(&format!(" {SANDBOX}"));
    for (name, path) in paths {
        script.push_str(&format!(" -D {name}={}", quoted(&path.to_string_lossy())));
    }
    files::write_private(&enclosure.rules, RULES.as_bytes())?;
    script.push_str(&format!(
        " -f {} {} {} \"$@\"\n",
        quoted(&enclosure.rules.to_string_lossy()),
        quoted(&enclosure.node.to_string_lossy()),
        quoted(&enclosure.program.to_string_lossy()),
    ));

    let launcher = launcher(enclosure.launchers, enclosure.command);
    files::write_private(&launcher, script.as_bytes())?;
    system::make_executable(&launcher)?;
    Ok(vec![launcher])
}
