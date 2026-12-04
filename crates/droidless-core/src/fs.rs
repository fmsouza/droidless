//! Every file access goes through here: private modes, no symlinks, atomic writes and locks.
//!
//! Every failure is a `[config]` error that names the path and says what the system said.

use std::fs::{self as sys, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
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

/// Whether the path itself is a symlink, a dangling one included (on Windows, a symlink or a
/// junction). A caller that removes or writes under a directory checks each component it does
/// not want followed: the system follows every component of a path but the last.
#[must_use]
pub fn is_symlink(path: &Path) -> bool {
    sys::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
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

/// Creates a directory as [`create_private_dir`] does; one that already exists is made 0700 on
/// Unix, so a directory droidless keeps private is private however it came to be. A symlink is
/// refused and left as it is.
pub fn ensure_private_dir(dir: &Path) -> Result<()> {
    create_private_dir(dir)?;
    let meta = sys::symlink_metadata(dir).map_err(|e| failure(dir, &e))?;
    if meta.file_type().is_symlink() {
        return Err(make_it_yours_alone(dir, "is a symlink"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o777 != 0o700 {
            sys::set_permissions(dir, sys::Permissions::from_mode(0o700))
                .map_err(|e| failure(dir, &e))?;
        }
    }
    Ok(())
}

fn private_options() -> OpenOptions {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
}

/// Creates the file, then fills it; a file this call created is removed again when filling fails.
fn create_new_with(
    path: &Path,
    mut options: OpenOptions,
    fill: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let mut file = options.write(true).create_new(true).open(path)?;
    if let Err(e) = fill(&mut file) {
        drop(file);
        let _ = sys::remove_file(path);
        return Err(e);
    }
    Ok(())
}

/// Creates a synced file that must not exist, opened with `options`, then syncs its directory.
fn create_new(path: &Path, bytes: &[u8], options: OpenOptions) -> Result<()> {
    let written = create_new_with(path, options, |file| {
        file.write_all(bytes)?;
        file.sync_all()
    });
    match written {
        Ok(()) => sync_dir(parent_of(path)),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(Error::new(
            Stage::Config,
            format!("{} exists", path.display()),
        )
        .with_fix("choose another path")),
        Err(e) => Err(failure(path, &e)),
    }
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
    create_new(path, bytes, private_options())
}

/// Creates `dir` and its missing parents with the system's default mode (a listing is shared files).
pub fn create_dirs(dir: &Path) -> Result<()> {
    sys::create_dir_all(dir).map_err(|e| failure(dir, &e))
}

/// Creates a file that must not exist, with the default mode, never through a symlink; synced.
pub fn create_file(path: &Path, bytes: &[u8]) -> Result<()> {
    create_new(path, bytes, OpenOptions::new())
}

/// Creates a file that must not exist, for writing, never through a symlink: `mode` on Unix (the
/// umask still narrows it), ignored on Windows. The caller fills it and removes it again on failure.
pub fn create_with_mode(path: &Path, mode: u32) -> Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, mode);
    #[cfg(not(unix))]
    let _ = mode;
    options.open(path).map_err(|e| failure(path, &e))
}

/// Copies a file to a path that must not exist, streaming it in blocks, never through a symlink at
/// either end; a copy that fails is removed again. Returns the bytes copied.
pub fn copy(from: &Path, to: &Path) -> Result<u64> {
    copy_file(from, to, 0o644, false)
}

/// As [`copy`], then sets the copy's mode to `mode` on Unix, so the umask cannot narrow it (an
/// executable in a work copy stays 0755); ignored on Windows.
pub fn copy_with_mode(from: &Path, to: &Path, mode: u32) -> Result<u64> {
    copy_file(from, to, mode, true)
}

/// Copies `from` to `to`, created with `mode`; with `exact`, the open copy's mode is set to
/// `mode` before it is synced, undoing the umask.
fn copy_file(from: &Path, to: &Path, mode: u32, exact: bool) -> Result<u64> {
    let meta = sys::symlink_metadata(from).map_err(|e| failure(from, &e))?;
    if meta.file_type().is_symlink() {
        return Err(
            Error::new(Stage::Config, format!("{} is a symlink", from.display()))
                .with_fix("name the file itself; droidless does not copy through a link"),
        );
    }
    let mut source = File::open(from).map_err(|e| failure(from, &e))?;
    if !source.metadata().map_err(|e| failure(from, &e))?.is_file() {
        return Err(
            Error::new(Stage::Config, format!("{} is not a file", from.display()))
                .with_fix("name a file, not a directory"),
        );
    }
    let mut target = create_with_mode(to, mode)?;
    let copied = io::copy(&mut source, &mut target)
        .and_then(|bytes| set_exact_mode(&target, mode, exact).map(|()| bytes))
        .and_then(|bytes| target.sync_all().map(|()| bytes))
        .map_err(|e| failure(to, &e));
    drop(target);
    match copied {
        Ok(bytes) => sync_dir(parent_of(to)).map(|()| bytes),
        Err(e) => {
            let _ = sys::remove_file(to);
            Err(e)
        }
    }
}

/// Sets an open file's mode to `mode` when `exact`, on Unix; does nothing otherwise.
fn set_exact_mode(file: &File, mode: u32, exact: bool) -> io::Result<()> {
    #[cfg(unix)]
    if exact {
        use std::os::unix::fs::PermissionsExt;
        return file.set_permissions(sys::Permissions::from_mode(mode));
    }
    let _ = (file, mode, exact);
    Ok(())
}

/// Renames `from` to `to`, which must not exist (checked without following a symlink). The
/// rename itself replaces nothing either, so a target that appears after the check is refused
/// too, except where the file system cannot refuse it (see `droidless_sys::rename_noreplace`).
pub fn rename(from: &Path, to: &Path) -> Result<()> {
    if exists(to) {
        return Err(target_exists(to));
    }
    renamed(droidless_sys::rename_noreplace(from, to), from, to)?;
    sync_dir(parent_of(to))
}

fn target_exists(to: &Path) -> Error {
    Error::new(Stage::Config, format!("{} exists", to.display()))
        .with_fix("move it away, then try again")
}

/// The system's answer to renaming `from` to `to`: a target that is there is the same error as
/// the check before it; any other failure names `from`.
fn renamed(result: io::Result<()>, from: &Path, to: &Path) -> Result<()> {
    match result {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(target_exists(to)),
        Err(e) => Err(failure(from, &e)),
    }
}

/// Removes a directory tree without following symlinks inside it; an absent one is `Ok(false)`.
pub fn remove_tree(dir: &Path) -> Result<bool> {
    match sys::remove_dir_all(dir) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(failure(dir, &e)),
    }
}

fn linked(path: &Path) -> Error {
    Error::new(Stage::Config, format!("{} is a symlink", path.display()))
        .with_fix("replace it with the file itself; droidless does not follow links in play/")
}

/// Every regular file under `dir`, relative to it, sorted; empty when `dir` is absent. A symlink
/// anywhere under it is a config error naming it.
pub fn walk(dir: &Path) -> Result<Vec<PathBuf>> {
    match sys::symlink_metadata(dir) {
        Ok(meta) if meta.file_type().is_symlink() => return Err(linked(dir)),
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(failure(dir, &e)),
    }
    let mut files = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        for path in list(&current)? {
            let meta = sys::symlink_metadata(&path).map_err(|e| failure(&path, &e))?;
            let kind = meta.file_type();
            if kind.is_symlink() {
                return Err(linked(&path));
            }
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file()
                && let Ok(relative) = path.strip_prefix(dir)
            {
                files.push(relative.to_path_buf());
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Replaces a file in one step: a 0600 temporary beside it is written, synced and renamed over it,
/// then the directory is synced.
pub fn write_atomic(path: &Path, bytes: &[u8], random: &dyn Random) -> Result<()> {
    write_atomic_with(path, random, &mut |out| {
        out.write_all(bytes).map_err(|e| failure(path, &e))
    })
}

/// As [`write_atomic`], with the bytes streamed by `fill` into the temporary. When `fill` or any
/// later step fails the temporary is removed and the error returned; `path` is left as it was.
pub fn write_atomic_with(
    path: &Path,
    random: &dyn Random,
    fill: &mut dyn FnMut(&mut dyn Write) -> Result<()>,
) -> Result<()> {
    let temporary = write_temporary(path, random, fill)?;
    sys::rename(&temporary, path).map_err(|e| {
        let _ = sys::remove_file(&temporary);
        failure(path, &e)
    })?;
    sync_dir(parent_of(path))
}

/// As [`write_atomic_with`], but `path` must not exist: the temporary is hard-linked to `path`,
/// which fails when it exists, then removed. Where hard links are not supported, it checks, then
/// renames. A file that appears while `fill` runs is refused and left as it is.
pub fn write_new_with(
    path: &Path,
    random: &dyn Random,
    fill: &mut dyn FnMut(&mut dyn Write) -> Result<()>,
) -> Result<()> {
    let temporary = write_temporary(path, random, fill)?;
    let placed = place(&temporary, path, &|from, to| sys::hard_link(from, to));
    let _ = sys::remove_file(&temporary);
    placed?;
    sync_dir(parent_of(path))
}

/// Puts `temporary` at `path`, which must not exist, through `link`: a hard link, which fails when
/// `path` exists.
///
/// Only a file system that cannot link at all takes the check-then-rename fallback: `Unsupported`
/// (no hard links, as on some network shares) and `PermissionDenied` (FAT, and SMB shares, which
/// refuse the call with EPERM). Any other failure, such as a full disk or an I/O error, is
/// returned as it is: a rename after it could replace a file that appeared meanwhile.
fn place(
    temporary: &Path,
    path: &Path,
    link: &dyn Fn(&Path, &Path) -> io::Result<()>,
) -> Result<()> {
    let exists = || {
        Error::new(Stage::Config, format!("{} exists", path.display()))
            .with_fix("choose another --out, or move it away")
    };
    match link(temporary, path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(exists()),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::Unsupported | io::ErrorKind::PermissionDenied
            ) =>
        {
            match sys::symlink_metadata(path) {
                Ok(_) => Err(exists()),
                Err(missing) if missing.kind() == io::ErrorKind::NotFound => {
                    sys::rename(temporary, path).map_err(|e| failure(path, &e))
                }
                Err(other) => Err(failure(path, &other)),
            }
        }
        Err(e) => Err(failure(path, &e)),
    }
}

/// A 0600 temporary beside `path`, filled by `fill` and synced; it is removed again when any of
/// that fails.
fn write_temporary(
    path: &Path,
    random: &dyn Random,
    fill: &mut dyn FnMut(&mut dyn Write) -> Result<()>,
) -> Result<PathBuf> {
    let mut suffix = [0_u8; 4];
    random.fill(&mut suffix)?;
    let hex: String = suffix.iter().map(|b| format!("{b:02x}")).collect();
    let mut name = path.file_name().map(ToOwned::to_owned).unwrap_or_default();
    name.push(format!(".{hex}.tmp"));
    let temporary = path.with_file_name(name);
    let mut file = private_options()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|e| failure(&temporary, &e))?;
    let filled =
        fill(&mut file).and_then(|()| file.sync_all().map_err(|e| failure(&temporary, &e)));
    drop(file);
    if let Err(e) = filled {
        let _ = sys::remove_file(&temporary);
        return Err(e);
    }
    Ok(temporary)
}

/// A file opened for reading in ranges, as an upload reads its bundle chunk by chunk.
#[derive(Debug)]
pub struct OpenFile {
    path: PathBuf,
    file: File,
    len: u64,
}

/// Opens a file for [`OpenFile::read_at`], following symlinks as [`read`] does. A directory, a pipe
/// or a device is refused.
pub fn open(path: &Path) -> Result<OpenFile> {
    let not_a_file = || {
        Error::new(Stage::Config, format!("{} is not a file", path.display()))
            .with_fix("name a file, not a directory")
    };
    let meta = sys::metadata(path).map_err(|e| failure(path, &e))?;
    if !meta.is_file() {
        return Err(not_a_file());
    }
    let file = File::open(path).map_err(|e| failure(path, &e))?;
    let opened = file.metadata().map_err(|e| failure(path, &e))?;
    if !opened.is_file() {
        return Err(not_a_file());
    }
    Ok(OpenFile {
        path: path.to_path_buf(),
        file,
        len: opened.len(),
    })
}

impl OpenFile {
    /// The size of the file when it was opened.
    #[must_use]
    pub fn len(&self) -> u64 {
        self.len
    }

    /// Whether the file was empty when it was opened.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The path it was opened by.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Up to `max` bytes from `offset`: fewer at the end of the file, none past it.
    pub fn read_at(&mut self, offset: u64, max: usize) -> Result<Vec<u8>> {
        let want = u64::try_from(max)
            .unwrap_or(u64::MAX)
            .min(self.len.saturating_sub(offset));
        if want == 0 {
            return Ok(Vec::new());
        }
        let mut bytes = Vec::with_capacity(usize::try_from(want).unwrap_or(max));
        (|| {
            self.file.seek(SeekFrom::Start(offset))?;
            (&mut self.file).take(want).read_to_end(&mut bytes)
        })()
        .map_err(|e| failure(&self.path, &e))?;
        Ok(bytes)
    }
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
