//! One session for two Codex: a link, which Codex follows when it renews it.

use std::path::Path;

use crate::error::Result;
use crate::system;

/// Makes `ours` the same session as `theirs`, with the same lock.
pub fn share_session(theirs: &Path, ours: &Path, locks: (&Path, &Path)) -> Result<()> {
    system::link_file(theirs, ours)?;
    system::link_file(locks.0, locks.1)?;
    Ok(())
}
