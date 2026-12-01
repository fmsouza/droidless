//! A directory's mode, changed for one test and put back when the test ends, panic or not.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// Holds a path at a mode until it is dropped, then restores the mode it had. A failure to set
/// or to restore is ignored: a test helper must not panic, and a test whose directory was not
/// locked fails on its own assertions.
#[derive(Debug)]
pub struct ModeGuard {
    path: PathBuf,
    old: Option<u32>,
}

impl ModeGuard {
    /// Sets `path` to `mode`, remembering the mode it had.
    #[must_use]
    pub fn set(path: &Path, mode: u32) -> Self {
        let old = std::fs::metadata(path)
            .ok()
            .map(|metadata| metadata.permissions().mode() & 0o7777);
        let _ignored = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
        Self {
            path: path.to_path_buf(),
            old,
        }
    }

    /// Restores the old mode at `path` instead, for a directory the test moved meanwhile.
    pub fn moved_to(&mut self, path: &Path) {
        self.path = path.to_path_buf();
    }
}

impl Drop for ModeGuard {
    fn drop(&mut self) {
        if let Some(old) = self.old {
            let _ignored =
                std::fs::set_permissions(&self.path, std::fs::Permissions::from_mode(old));
        }
    }
}

#[cfg(test)]
#[path = "mode_test.rs"]
mod tests;
