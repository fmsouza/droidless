//! The operating-system calls droidless makes that need `unsafe`: hardening the process, pinning
//! the process at the other end of a local socket, children in their own session, locked memory,
//! the time the machine has been awake, whether the screen is locked, the Windows Credential
//! Manager, Windows named pipes, removing secret files when droidless is killed, a rename that
//! replaces nothing, and a child's DevTools pipe on its fds 3 and 4.
//!
//! This is the only crate allowed `unsafe`; every block says why it is sound.

use std::io;
use std::path::Path;
use std::time::Duration;

#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
compile_error!("droidless-sys supports Linux, macOS and Windows");

pub mod cleanup;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(unix)]
pub mod unix;
#[cfg(windows)]
pub mod windows;

/// Makes the process hard to read from outside: no core dumps, and on Linux not dumpable (which
/// also refuses `ptrace` and `/proc/<pid>/mem` to other processes of the same user). On Windows,
/// no error dialog that would hold a crashed process open.
pub fn harden_process() -> io::Result<()> {
    #[cfg(unix)]
    unix::disable_core_dumps()?;
    #[cfg(target_os = "linux")]
    linux::set_non_dumpable()?;
    #[cfg(windows)]
    windows::harden_process()?;
    Ok(())
}

/// Refuses debuggers for the rest of the process's life (macOS `PT_DENY_ATTACH`); does nothing
/// elsewhere. For the agent only: it would break a debugger on droidless itself.
pub fn deny_attach() -> io::Result<()> {
    #[cfg(target_os = "macos")]
    macos::deny_attach()?;
    Ok(())
}

/// Keeps the pages that hold `bytes` out of swap. Fails when a limit on locked memory is reached.
pub fn lock_memory(bytes: &[u8]) -> io::Result<()> {
    #[cfg(unix)]
    return unix::lock_memory(bytes);
    #[cfg(windows)]
    return windows::lock_memory(bytes);
}

/// The real user id of this process; 0 on Windows.
#[must_use]
pub fn user_id() -> u32 {
    #[cfg(unix)]
    return unix::user_id();
    #[cfg(windows)]
    return 0;
}

/// The real group id of this process; 0 on Windows.
#[must_use]
pub fn group_id() -> u32 {
    #[cfg(unix)]
    return unix::group_id();
    #[cfg(windows)]
    return 0;
}

/// How long the machine has been awake: a clock that does not go back and does not count sleep.
#[must_use]
pub fn awake_time() -> Duration {
    #[cfg(target_os = "linux")]
    return unix::clock_time(linux::AWAKE_CLOCK);
    #[cfg(target_os = "macos")]
    return unix::clock_time(macos::AWAKE_CLOCK);
    #[cfg(windows)]
    return windows::awake_time();
}

/// Whether the screen is locked. macOS only; `None` elsewhere. Without a window session (as over
/// SSH) it is `Some(false)`.
#[must_use]
pub fn screen_locked() -> Option<bool> {
    #[cfg(target_os = "macos")]
    return Some(macos::screen_locked());
    #[cfg(not(target_os = "macos"))]
    return None;
}

/// Whether the process `pid` exists (one that has ended but is not yet reaped still does). A pid
/// of 0 names no process: false.
#[must_use]
pub fn process_alive(pid: u32) -> bool {
    cleanup::process_alive(pid)
}

/// Renames `from` to `to` unless something is at `to`, a file, a directory, a symlink (dangling
/// or not) or a junction, which is [`io::ErrorKind::AlreadyExists`] and left as it was. The check
/// and the rename are one step on Linux (`renameat2` with `RENAME_NOREPLACE`), macOS
/// (`renamex_np` with `RENAME_EXCL`) and Windows (`MoveFileExW` without
/// `MOVEFILE_REPLACE_EXISTING`), so nothing that appears at `to` meanwhile is replaced.
///
/// Where the system cannot do that, `to` is checked, then renamed, so a target that appears
/// between the two is replaced: a Linux file system or kernel without `RENAME_NOREPLACE`, and a
/// macOS volume without `RENAME_EXCL` (exFAT, FAT, some network shares).
pub fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    return linux::rename_noreplace(from, to);
    #[cfg(target_os = "macos")]
    return macos::rename_noreplace(from, to);
    #[cfg(windows)]
    return windows::rename_noreplace(from, to);
    // Other Unix systems rename after the caller's check.
    #[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
    return std::fs::rename(from, to);
}

#[cfg(test)]
#[path = "lib_test.rs"]
mod tests;
