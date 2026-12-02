//! Windows: the console control handler, and whether a pid is alive.

use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, STILL_ACTIVE};
use windows_sys::Win32::Storage::FileSystem::DeleteFileW;
use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::core::BOOL;

/// A path as `DeleteFileW` and `MoveFileExW` take it: UTF-16, NUL-terminated.
pub(crate) type Native = Vec<u16>;

pub(crate) fn native(path: &Path) -> io::Result<Native> {
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the path holds a NUL",
        ));
    }
    wide.push(0);
    Ok(wide)
}

pub(super) fn install() {
    // SAFETY: `on_control` matches PHANDLER_ROUTINE and stays valid for the life of the process.
    unsafe { SetConsoleCtrlHandler(Some(on_control), 1) };
}

/// Deletes the files and returns FALSE, so the next handler (the default one) ends the process.
/// Windows has no process groups: no child is killed here. It runs on a thread of its own while
/// the others go on; the slots' atomics keep it apart from them, and it allocates nothing.
extern "system" fn on_control(_event: u32) -> BOOL {
    super::clean_up(
        // SAFETY: the path is NUL-terminated UTF-16 that stays alive: its slot is claimed.
        |path| unsafe {
            DeleteFileW(path.as_ptr());
        },
        |_| {},
    );
    0
}

/// The process opens and its exit code is still `STILL_ACTIVE`; or it exists but may not be
/// opened by this user.
pub(crate) fn process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    // SAFETY: OpenProcess takes flags and a pid and touches no memory of ours.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return io::Error::last_os_error().raw_os_error()
            == i32::try_from(ERROR_ACCESS_DENIED).ok();
    }
    let mut code: u32 = 0;
    // SAFETY: `process` is a handle opened above with query rights; `code` is valid to write.
    let read = unsafe { GetExitCodeProcess(process, &mut code) };
    // SAFETY: `process` is a handle this function opened and closes once.
    unsafe { CloseHandle(process) };
    read != 0 && code == STILL_ACTIVE.cast_unsigned()
}
