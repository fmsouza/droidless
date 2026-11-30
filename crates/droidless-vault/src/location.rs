//! Where the vault lives: `<data>/vault`, holding `secrets.vault` and its `lock`.

use std::path::PathBuf;

use droidless_core::{Dirs, Result, fs};

/// The vault's directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultLocation {
    pub dir: PathBuf,
}

impl VaultLocation {
    #[must_use]
    pub fn from_dirs(dirs: &Dirs) -> Self {
        Self {
            dir: dirs.data.join("vault"),
        }
    }

    /// The vault file.
    #[must_use]
    pub fn file(&self) -> PathBuf {
        self.dir.join("secrets.vault")
    }

    /// The file every reader and writer locks.
    #[must_use]
    pub fn lock(&self) -> PathBuf {
        self.dir.join("lock")
    }

    /// Whether the vault file exists, once the directory, the file and the lock have each been
    /// found private to `user_id`. `Ok(false)` when there is no file; an error, and nothing
    /// changed, when any of them is a symlink, someone else's or open to others.
    pub fn check(&self, user_id: u32) -> Result<bool> {
        if !fs::check_private(&self.dir, user_id)? {
            return Ok(false);
        }
        let file = fs::check_private(&self.file(), user_id)?;
        fs::check_private(&self.lock(), user_id)?;
        Ok(file)
    }
}
