//! The keystore file a JDK tool reads: short-lived, private, and removed on every way out (D18).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use droidless_core::{Dirs, Error, Random, Result, Secret, Stage, fs};
use droidless_sys::cleanup::{FileGuard, remove_on_signal};

/// Every keystore file is `droidless-sign-<pid>-<16 hex>.p12`.
const PREFIX: &str = "droidless-sign-";
const SUFFIX: &str = ".p12";
/// The random part of the name: 8 bytes, 16 hex digits.
const RANDOM_BYTES: usize = 8;

/// Where the keystore files go: the runtime directory when it exists and is this user's alone,
/// else `<state>/sign`, created 0700 when absent and refused when it is not this user's alone.
/// It is the only protection of the files `keytool` creates with its own mode.
///
/// # Errors
///
/// `[sign]` when `<state>/sign` cannot be created, or exists and is a symlink, another user's,
/// or open to others. droidless changes nothing of an existing directory.
pub fn keystore_dir(dirs: &Dirs) -> Result<PathBuf> {
    let user = droidless_sys::user_id();
    if let Some(runtime) = &dirs.runtime {
        // A runtime directory open to others, or a symlink, is not used: the state one is.
        if fs::check_private(runtime, user).unwrap_or(false) {
            return Ok(runtime.clone());
        }
    }
    let dir = dirs.state.join("sign");
    let not_private = |cause: &str| {
        Error::new(Stage::Sign, format!("the keystore directory {cause}")).with_fix(format!(
            "remove {0} so droidless makes it again, or make it yours alone with chmod 700 {0}",
            dir.display()
        ))
    };
    // An existing directory, or a symlink to one, keeps its mode here: the check below decides.
    fs::create_private_dir(&dir).map_err(|e| e.restaged(Stage::Config, Stage::Sign))?;
    // On Unix: no symlink, this user's, no group or other bits. On Windows `check_private`
    // refuses only a reparse point: there is no mode to check, and the directory sits under the
    // user's own profile.
    match fs::check_private(&dir, user) {
        Ok(true) => Ok(dir),
        Ok(false) => Err(not_private(&format!("{} vanished", dir.display()))),
        Err(error) => Err(not_private(error.cause())),
    }
}

/// Removes the keystore files in `dir` whose process is no longer alive, left by a droidless that
/// was killed with SIGKILL or lost its power; says how many it removed. Other files are left.
///
/// # Errors
///
/// Fails when `dir` cannot be listed or a stale file cannot be removed.
pub fn sweep_stale(dir: &Path) -> Result<usize> {
    let mut removed = 0;
    for path in fs::list(dir)? {
        let Some(pid) = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(owner_pid)
        else {
            continue;
        };
        if !droidless_sys::process_alive(pid) && fs::remove(&path)? {
            removed += 1;
        }
    }
    Ok(removed)
}

/// The pid in a keystore file's name, when it is one.
fn owner_pid(name: &str) -> Option<u32> {
    let rest = name.strip_prefix(PREFIX)?.strip_suffix(SUFFIX)?;
    let (pid, random) = rest.split_once('-')?;
    let hex = random.len() == RANDOM_BYTES * 2
        && random
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    let digits = !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit());
    (hex && digits).then(|| pid.parse().ok()).flatten()
}

/// A keystore file's path, removed when this is dropped and, through the signal cleanup, when
/// droidless is killed.
#[derive(Debug)]
pub struct TempKeystore {
    path: PathBuf,
    /// Dropped after `drop` has removed the file, so a signal between the two finds it gone.
    _guard: FileGuard,
}

impl TempKeystore {
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempKeystore {
    fn drop(&mut self) {
        // Nothing can be done about a file that will not go; the next sweep tries again.
        let _ = fs::remove(&self.path);
    }
}

/// Writes `bytes` to a fresh keystore file in `dir`, 0600 from its first instant. For `sign` and
/// `export`, which hold the keystore already.
///
/// # Errors
///
/// `[sign]` when the signal cleanup holds too many files, or the file cannot be created.
pub fn write_keystore(dir: &Path, bytes: &Secret, random: &dyn Random) -> Result<TempKeystore> {
    let (path, guard) = reserve(dir, random)?;
    fs::write_new_private(&path, bytes.expose())
        .map_err(|e| e.restaged(Stage::Config, Stage::Sign))?;
    Ok(TempKeystore {
        path,
        _guard: guard,
    })
}

/// A fresh keystore name in `dir`, registered with the signal cleanup, with no file: `keytool`
/// creates it (it refuses an existing empty file). For `create` and `import`.
///
/// # Errors
///
/// Fails when the signal cleanup holds too many files.
pub fn reserve_keystore(dir: &Path, random: &dyn Random) -> Result<TempKeystore> {
    let (path, guard) = reserve(dir, random)?;
    Ok(TempKeystore {
        path,
        _guard: guard,
    })
}

/// A fresh name in `dir`, registered before anything is written to it.
fn reserve(dir: &Path, random: &dyn Random) -> Result<(PathBuf, FileGuard)> {
    let mut bytes = [0u8; RANDOM_BYTES];
    random.fill(&mut bytes)?;
    let mut name = format!("{PREFIX}{}-", std::process::id());
    for byte in bytes {
        let _ = write!(name, "{byte:02x}");
    }
    name.push_str(SUFFIX);
    let path = dir.join(name);
    let guard = remove_on_signal(&path).map_err(|_| {
        Error::new(Stage::Sign, "too many keystore files at once").with_fix("report this as a bug")
    })?;
    Ok((path, guard))
}

#[cfg(test)]
#[path = "keystore_test.rs"]
mod tests;
