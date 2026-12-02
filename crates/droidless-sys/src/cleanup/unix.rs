//! Unix: the signal handler, and whether a pid is alive.

use std::ffi::CString;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// A path as `unlink` and `rename` take it.
pub(crate) type Native = CString;

/// The signals that end droidless with its files removed.
const SIGNALS: [libc::c_int; 3] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP];

pub(crate) fn native(path: &Path) -> io::Result<Native> {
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

/// Removes the files, sends SIGTERM to the groups, then restores the default action, raises the
/// signal again and unblocks it (it is blocked while the handler runs), so it is delivered at once
/// with the default action and the process ends killed by it. As the init of a PID namespace (a
/// container's PID 1) the kernel drops a signal whose action is the default, so the process would
/// run on half torn down: there it ends with `_exit(128 + signal)`, the status a shell gives a
/// process killed by that signal. Only async-signal-safe calls: `unlink`, `kill`, `sigaction`,
/// `raise`, `sigemptyset`, `sigaddset`, `pthread_sigmask`, `_exit`; no allocation and no lock.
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
    // SAFETY: as in `install`, an all-zero sigset_t is a valid value; sigemptyset then sets it.
    let mut pending: libc::sigset_t = unsafe { std::mem::zeroed() };
    // SAFETY: `pending` is a valid sigset_t to write and the signal number is the one delivered;
    // pthread_sigmask only reads the set, and the old mask is not wanted. All three are
    // async-signal-safe. Unblocking delivers the raised signal before pthread_sigmask returns.
    unsafe {
        libc::sigemptyset(&mut pending);
        libc::sigaddset(&mut pending, signal);
        libc::pthread_sigmask(libc::SIG_UNBLOCK, &pending, std::ptr::null_mut());
    }
    // Still running: the signal was dropped, as it is for a namespace's init.
    // SAFETY: _exit is async-signal-safe and ends the process at once, running no destructor or
    // atexit handler; the files are already removed and the groups told to end.
    unsafe { libc::_exit(128 + signal) }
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
