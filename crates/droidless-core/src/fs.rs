//! Every file access goes through here: private modes, no symlinks, atomic writes and locks.
//!
//! Every failure is a `[config]` error that names the path and says what the system said.

use std::fs::{self as sys, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use zeroize::Zeroizing;

use crate::{Error, Random, Result, Secret, Stage};

fn failure(path: &Path, cause: &io::Error) -> Error {
    let fix = match cause.kind() {
        io::ErrorKind::PermissionDenied => {
            "make it yours (chmod 700 a directory, 600 a file) or choose another path"
        }
        io::ErrorKind::NotFound => "check the path exists, then try again",
        _ => "check the path exists and is yours, then try again",
    };
    Error::new(Stage::Config, format!("{}: {cause}", path.display())).with_fix(fix)
}

fn make_it_yours_alone(path: &Path, what: &str) -> Error {
    Error::new(Stage::Config, format!("{} {what}", path.display()))
        .with_fix("make it yours alone (chmod 700 a directory, 600 a file)")
}

/// The bytes of a file.
pub fn read(path: &Path) -> Result<Vec<u8>> {
    sys::read(path).map_err(|e| failure(path, &e))
}

/// The bytes of a file, or `None` when there is no such file.
pub fn read_optional(path: &Path) -> Result<Option<Vec<u8>>> {
    match sys::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(failure(path, &e)),
    }
}

/// The bytes of a file, held as a `Secret`, at most `max` of them. The buffer is reserved whole
/// before the first read, so it never grows and no copy of the bytes is left behind unwiped; a
/// file that is larger is refused.
pub fn read_secret(path: &Path, max: usize) -> Result<Secret> {
    let file = File::open(path).map_err(|e| failure(path, &e))?;
    read_open_secret(path, file, max)
}

/// As [`read_secret`], from a regular file only: a directory, a pipe or a device is refused before
/// it is opened, so a pipe with no writer or a terminal never blocks the read; the opened file is
/// checked again.
pub fn read_secret_file(path: &Path, max: usize) -> Result<Secret> {
    let not_regular = || {
        Error::new(
            Stage::Config,
            format!("{} is not a regular file", path.display()),
        )
        .with_fix("name a file, not a directory, a pipe or a device")
    };
    let meta = sys::metadata(path).map_err(|e| failure(path, &e))?;
    if !meta.is_file() {
        return Err(not_regular());
    }
    let file = File::open(path).map_err(|e| failure(path, &e))?;
    let opened = file.metadata().map_err(|e| failure(path, &e))?;
    if !opened.is_file() {
        return Err(not_regular());
    }
    read_open_secret(path, file, max)
}

fn read_open_secret(path: &Path, file: File, max: usize) -> Result<Secret> {
    let room = max.saturating_add(1);
    let mut buffer = Zeroizing::new(Vec::with_capacity(room));
    file.take(u64::try_from(room).unwrap_or(u64::MAX))
        .read_to_end(&mut buffer)
        .map_err(|e| failure(path, &e))?;
    if buffer.len() > max {
        return Err(Error::new(
            Stage::Config,
            format!("{} is larger than {max} bytes", path.display()),
        )
        .with_fix("check that the path names the secret and not another file"));
    }
    Ok(Secret::from_zeroizing(buffer))
}

/// Whether the path, after following symlinks, is a directory.
#[must_use]
pub fn is_dir(path: &Path) -> bool {
    sys::metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// Whether anything is at the path, a dangling symlink included.
#[must_use]
pub fn exists(path: &Path) -> bool {
    sys::symlink_metadata(path).is_ok()
}

/// Whether the path itself, not followed if it is a symlink, is a Unix socket. Always false on
/// systems without them.
#[must_use]
pub fn is_socket(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        sys::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_socket())
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

/// The absolute path of `path` with every symlink resolved; it must exist.
pub fn canonicalize(path: &Path) -> Result<PathBuf> {
    sys::canonicalize(path).map_err(|e| failure(path, &e))
}

/// Whether `path`, after following symlinks, is a regular file that can be run: on Unix one with
/// an execute bit. A directory, a dangling link or an absent path is not.
#[must_use]
pub fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = sys::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

/// The entries of a directory, sorted; empty when there is no directory.
pub fn list(dir: &Path) -> Result<Vec<PathBuf>> {
    let entries = match sys::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(failure(dir, &e)),
    };
    let mut paths = Vec::new();
    for entry in entries {
        paths.push(entry.map_err(|e| failure(dir, &e))?.path());
    }
    paths.sort();
    Ok(paths)
}

/// Creates a directory and its missing parents, each 0700 on Unix.
pub fn create_private_dir(dir: &Path) -> Result<()> {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = sys::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir).map_err(|e| failure(dir, &e))
}

fn private_options() -> OpenOptions {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
}

fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_new_with(path, |file| {
        file.write_all(bytes)?;
        file.sync_all()
    })
}

/// Creates the file, then fills it; a file this call created is removed again when filling fails.
fn write_new_with(path: &Path, fill: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    let mut file = private_options().write(true).create_new(true).open(path)?;
    if let Err(e) = fill(&mut file) {
        drop(file);
        let _ = sys::remove_file(path);
        return Err(e);
    }
    Ok(())
}

/// Makes a directory's entries durable: a created or renamed file survives a crash only once the
/// directory that names it is synced. Windows cannot open a directory this way, and NTFS journals
/// the rename, so there it does nothing.
fn sync_dir(dir: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        let _ = dir;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        File::open(dir)
            .and_then(|handle| handle.sync_all())
            .map_err(|e| failure(dir, &e))
    }
}

/// The directory that holds `path`; the current one for a bare file name.
fn parent_of(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

/// Creates a file that must not exist yet, 0600 from the first instant, never through a symlink.
/// The file and its directory entry are on disk when this returns.
pub fn write_new_private(path: &Path, bytes: &[u8]) -> Result<()> {
    match write_new(path, bytes) {
        Ok(()) => sync_dir(parent_of(path)),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(Error::new(
            Stage::Config,
            format!("{} exists", path.display()),
        )
        .with_fix("choose another path")),
        Err(e) => Err(failure(path, &e)),
    }
}

/// Replaces a file in one step: a 0600 temporary beside it is written, synced and renamed over it,
/// then the directory is synced.
pub fn write_atomic(path: &Path, bytes: &[u8], random: &dyn Random) -> Result<()> {
    let mut suffix = [0_u8; 4];
    random.fill(&mut suffix)?;
    let hex: String = suffix.iter().map(|b| format!("{b:02x}")).collect();
    let mut name = path.file_name().map(ToOwned::to_owned).unwrap_or_default();
    name.push(format!(".{hex}.tmp"));
    let temporary = path.with_file_name(name);
    write_new(&temporary, bytes).map_err(|e| failure(&temporary, &e))?;
    sys::rename(&temporary, path).map_err(|e| {
        let _ = sys::remove_file(&temporary);
        failure(path, &e)
    })?;
    sync_dir(parent_of(path))
}

/// Removes a file; says whether there was one.
pub fn remove(path: &Path) -> Result<bool> {
    match sys::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(failure(path, &e)),
    }
}

/// Whether a path exists and is private to `user_id`. `Ok(false)` when it is absent; an error
/// when it is a symlink, someone else's, or open to others. It changes nothing. On Windows only
/// a reparse point is refused.
pub fn check_private(path: &Path, user_id: u32) -> Result<bool> {
    let meta = match sys::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(failure(path, &e)),
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.file_type().is_symlink() {
            return Err(make_it_yours_alone(path, "is a symlink"));
        }
        if meta.uid() != user_id {
            return Err(make_it_yours_alone(path, "belongs to another user"));
        }
        if meta.mode() & 0o077 != 0 {
            return Err(make_it_yours_alone(
                path,
                "can be read or written by others",
            ));
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        let _ = user_id;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(make_it_yours_alone(path, "is a symlink"));
        }
    }
    #[cfg(not(any(unix, windows)))]
    let _ = (meta, user_id);
    Ok(true)
}

/// The owner and permission bits of a path, without following a symlink. `None` when the path is
/// absent, and on systems without Unix modes.
pub fn owner_and_mode(path: &Path) -> Result<Option<(u32, u32)>> {
    let meta = match sys::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(failure(path, &e)),
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(Some((meta.uid(), meta.mode() & 0o7777)))
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        Ok(None)
    }
}

/// An advisory lock on a file, released when this is dropped.
#[derive(Debug)]
pub struct Lock {
    _file: File,
}

fn open_lock_file(path: &Path) -> Result<File> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        create_private_dir(parent)?;
    }
    let mut options = private_options();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NOFOLLOW);
    options.open(path).map_err(|e| failure(path, &e))
}

/// Waits for, then holds, an exclusive lock on `path`, creating the file (0600) and its directory.
pub fn lock_exclusive(path: &Path) -> Result<Lock> {
    let file = open_lock_file(path)?;
    file.lock().map_err(|e| failure(path, &e))?;
    Ok(Lock { _file: file })
}

/// Waits for, then holds, a shared lock on `path`, creating the file (0600) and its directory.
pub fn lock_shared(path: &Path) -> Result<Lock> {
    let file = open_lock_file(path)?;
    file.lock_shared().map_err(|e| failure(path, &e))?;
    Ok(Lock { _file: file })
}

#[cfg(test)]
#[path = "fs_test.rs"]
mod tests;
