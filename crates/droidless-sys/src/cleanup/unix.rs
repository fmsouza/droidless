//! Unix: the signal handler, and whether a pid is alive.

use std::ffi::CString;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// A path as `unlink` takes it.
pub(super) type Native = CString;

/// The signals that end droidless with its files removed.
const SIGNALS: [libc::c_int; 3] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP];

pub(super) fn native(path: &Path) -> io::Result<Native> {
    CString::new(path.as_os_str().as_bytes())
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))
}

pub(super) fn install() {
    for signal in SIGNALS {
        // SAFETY: an all-zero sigaction is a valid value of the C struct (no handler, no flags,
        // an empty mask); sigaction only writes it.
        let mut current: libc::sigaction = unsafe { std::mem::zeroed() };
        // SAFETY: a null new action only reads the current one into `current`, valid to write.
        let read = unsafe { libc::sigaction(signal, std::ptr::null(), &mut current) };
        if read == -1 || current.sa_sigaction == libc::SIG_IGN {
            continue;
        }
        // SAFETY: as above, all-zero is a valid sigaction.
        let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
        action.sa_sigaction = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
        action.sa_flags = libc::SA_RESTART;
        for blocked in SIGNALS {
            // SAFETY: `action.sa_mask` is a valid sigset_t to write; the signal number is valid.
            unsafe { libc::sigaddset(&mut action.sa_mask, blocked) };
        }
        // SAFETY: `action` is a complete sigaction whose handler is async-signal-safe (see
        // `on_signal`); the old action is not wanted.
        unsafe { libc::sigaction(signal, &action, std::ptr::null_mut()) };
    }
}

/// Removes the files, sends SIGTERM to the groups, then restores the default action and raises
/// the signal again. The signal is blocked while this runs, so it is delivered with the default
/// action as soon as the handler returns, and the process ends killed by it. Only
/// async-signal-safe calls: `unlink`, `kill`, `sigaction`, `raise`; no allocation and no lock.
extern "C" fn on_signal(signal: libc::c_int) {
    super::clean_up(
        // SAFETY: the path is a NUL-terminated string that stays alive: its slot is claimed.
        |path| unsafe {
            libc::unlink(path.as_ptr());
        },
        |pid| {
            if let Ok(group) = libc::pid_t::try_from(pid) {
                // SAFETY: kill takes a pid and a signal and touches no memory; the group is above
                // 1, as `watch_group` holds no other.
                unsafe { libc::kill(-group, libc::SIGTERM) };
            }
        },
    );
    // SAFETY: as in `install`, all-zero is a valid sigaction: the default action, no flags.
    let mut default: libc::sigaction = unsafe { std::mem::zeroed() };
    default.sa_sigaction = libc::SIG_DFL;
    // SAFETY: `default` is a complete sigaction; sigaction and raise are async-signal-safe.
    unsafe {
        libc::sigaction(signal, &default, std::ptr::null_mut());
        libc::raise(signal);
    }
}

/// `kill(pid, 0)` succeeds, or is refused only for permission: the process exists.
pub(crate) fn process_alive(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    if pid <= 0 {
        return false;
    }
    // SAFETY: kill with signal 0 sends nothing and touches no memory; it only checks the pid.
    if unsafe { libc::kill(pid, 0) } == 0 {
        return true;
    }
    io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}
