//! macOS: audit tokens, `proc_pidinfo`, `PT_DENY_ATTACH`, the screen lock and `renamex_np`.

use std::ffi::{c_char, c_void};
use std::io;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::Path;

use crate::cleanup::native;
use crate::unix;

/// The clock that counts the time the machine has been awake (it stops during sleep).
pub(crate) const AWAKE_CLOCK: libc::clockid_t = libc::CLOCK_UPTIME_RAW;

/// An `audit_token_t`: eight words, of which these name the process.
type AuditToken = [u32; 8];
const TOKEN_EUID: usize = 1;
const TOKEN_PID: usize = 5;
/// Changes each time a PID is given to a new process (and on exec).
const TOKEN_PID_VERSION: usize = 7;

/// `TASK_AUDIT_TOKEN` and its size in `natural_t`s, from `<mach/task_info.h>`.
const TASK_AUDIT_TOKEN: libc::task_flavor_t = 15;
const TASK_AUDIT_TOKEN_COUNT: libc::mach_msg_type_number_t = 8;

/// `kCFStringEncodingUTF8`.
const UTF8: u32 = 0x0800_0100;

unsafe extern "C" {
    /// This task's port, set before `main` and never changed.
    static mach_task_self_: libc::mach_port_t;
    fn task_name_for_pid(
        target: libc::mach_port_t,
        pid: libc::pid_t,
        name: *mut libc::mach_port_t,
    ) -> libc::kern_return_t;
    fn mach_port_deallocate(
        task: libc::mach_port_t,
        name: libc::mach_port_t,
    ) -> libc::kern_return_t;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGSessionCopyCurrentDictionary() -> *const c_void;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCString(
        alloc: *const c_void,
        text: *const c_char,
        encoding: u32,
    ) -> *const c_void;
    fn CFDictionaryGetValue(dictionary: *const c_void, key: *const c_void) -> *const c_void;
    fn CFGetTypeID(object: *const c_void) -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFBooleanGetValue(boolean: *const c_void) -> u8;
    fn CFRelease(object: *const c_void);
}

/// What holds the peer: the socket, and the audit token it gave when pinned. `LOCAL_PEERTOKEN` is
/// not saved at connect: each read names the process that last used the other end, live. The
/// token names a process by PID and PID version, which together are never reused.
#[derive(Debug)]
pub(crate) struct Process {
    socket: UnixStream,
    identity: AuditToken,
}

impl Process {
    /// The socket's token read again is the same, and the process that has the token's PID now
    /// has the token's PID version: the pinned process still holds the other end, and it has not
    /// exited. A token that cannot be read again means nobody is there to serve: `ENOTCONN` (the
    /// other end is closed), `EINVAL` (the last process to use it has exited) or `ESRCH`.
    pub(crate) fn still_there(&self) -> io::Result<bool> {
        match peer_token(self.socket.as_raw_fd()) {
            Ok(token) if token != self.identity => return Ok(false),
            Ok(_) => {}
            Err(error)
                if matches!(
                    error.raw_os_error(),
                    Some(libc::ENOTCONN | libc::EINVAL | libc::ESRCH)
                ) =>
            {
                return Ok(false);
            }
            Err(error) => return Err(error),
        }
        let pid = token_word(&self.identity, TOKEN_PID)?;
        let live = live_token(libc::pid_t::try_from(pid).map_err(io::Error::other)?);
        Ok(live.is_some_and(|live| {
            live.get(TOKEN_PID) == Some(&pid)
                && live.get(TOKEN_PID_VERSION) == self.identity.get(TOKEN_PID_VERSION)
        }))
    }
}

/// Pins the process that last used the other end of `stream`, by the whole audit token
/// `LOCAL_PEERTOKEN` gives now.
pub(crate) fn pin(stream: &UnixStream) -> io::Result<(u32, libc::pid_t, Process)> {
    let token = peer_token(stream.as_raw_fd())?;
    let uid = token_word(&token, TOKEN_EUID)?;
    let pid = libc::pid_t::try_from(token_word(&token, TOKEN_PID)?).map_err(io::Error::other)?;
    let socket = stream.try_clone()?;
    Ok((
        uid,
        pid,
        Process {
            socket,
            identity: token,
        },
    ))
}

/// `struct kinfo_proc` from `<sys/sysctl.h>`, as bytes: only `kp_proc.p_starttime` is read, a
/// `struct timeval` at offset 0 (`tv_sec` an `i64` at 0, `tv_usec` an `i32` at 8).
#[repr(C, align(8))]
struct KinfoProc([u8; 648]);

/// The start time of `pid`, in microseconds since the epoch, from `sysctl` `KERN_PROC_PID`. Unlike
/// `proc_pidinfo`, it answers for a process of another user, such as the root `login` that leads
/// a Terminal session.
pub(crate) fn start_time(pid: libc::pid_t) -> io::Result<u64> {
    let mut name = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_PID, pid];
    let mut info = KinfoProc([0; 648]);
    let mut len = size_of::<KinfoProc>();
    // SAFETY: `name` holds the 4 integers the count says; `info` is valid for `len` bytes of
    // writes and `len` is valid to write to; no new value is set.
    let got = unsafe {
        libc::sysctl(
            name.as_mut_ptr(),
            4,
            (&raw mut info).cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    if got == -1 {
        return Err(io::Error::last_os_error());
    }
    if len != size_of::<KinfoProc>() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("there is no process {pid}"),
        ));
    }
    let field = |range: std::ops::Range<usize>| {
        info.0
            .get(range)
            .ok_or_else(|| io::Error::other("short kinfo_proc"))
    };
    let secs = i64::from_ne_bytes(field(0..8)?.try_into().map_err(io::Error::other)?);
    let micros = i32::from_ne_bytes(field(8..12)?.try_into().map_err(io::Error::other)?);
    u64::try_from(secs)
        .ok()
        .zip(u64::try_from(micros).ok())
        .and_then(|(secs, micros)| secs.checked_mul(1_000_000)?.checked_add(micros))
        .ok_or_else(|| io::Error::other(format!("process {pid} has no valid start time")))
}

/// Refuses debuggers for the rest of the process's life.
pub(crate) fn deny_attach() -> io::Result<()> {
    // SAFETY: PT_DENY_ATTACH takes no address or data and touches no memory.
    if unsafe { libc::ptrace(libc::PT_DENY_ATTACH, 0, std::ptr::null_mut(), 0) } == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// `CGSSessionScreenIsLocked` in the current session's dictionary. No dictionary (no window
/// session, as over SSH) or no such key is unlocked.
pub(crate) fn screen_locked() -> bool {
    // SAFETY: takes no arguments; the result is null or a dictionary we own.
    let session = unsafe { CGSessionCopyCurrentDictionary() };
    if session.is_null() {
        return false;
    }
    // SAFETY: the text is NUL-terminated and outlives the call; the result is null or a string
    // we own.
    let key = unsafe {
        CFStringCreateWithCString(std::ptr::null(), c"CGSSessionScreenIsLocked".as_ptr(), UTF8)
    };
    let mut locked = false;
    if !key.is_null() {
        // SAFETY: `session` is a live dictionary and `key` a live string; the value is borrowed
        // from the dictionary, which outlives its use here.
        let value = unsafe { CFDictionaryGetValue(session, key) };
        if !value.is_null() {
            // SAFETY: `value` is a live CF object; it is read as a CFBoolean only once its type
            // says it is one.
            locked = unsafe {
                CFGetTypeID(value) == CFBooleanGetTypeID() && CFBooleanGetValue(value) != 0
            };
        }
        // SAFETY: `key` was created above and is released once.
        unsafe { CFRelease(key) };
    }
    // SAFETY: `session` was copied above and is released once.
    unsafe { CFRelease(session) };
    locked
}

fn peer_token(socket: RawFd) -> io::Result<AuditToken> {
    let mut token: AuditToken = [0; 8];
    let mut len = libc::socklen_t::try_from(size_of::<AuditToken>()).map_err(io::Error::other)?;
    // SAFETY: `token` and `len` are valid to write to and `len` holds the token's size.
    let got = unsafe {
        libc::getsockopt(
            socket,
            libc::SOL_LOCAL,
            libc::LOCAL_PEERTOKEN,
            (&raw mut token).cast(),
            &mut len,
        )
    };
    if got == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(token)
    }
}

/// The audit token of the process that has `pid` now, if it is running and of this user.
fn live_token(pid: libc::pid_t) -> Option<AuditToken> {
    let mut name: libc::mach_port_t = 0;
    // SAFETY: mach_task_self_ is set before `main` and never written again; `name` is valid to
    // write to.
    let found = unsafe { task_name_for_pid(mach_task_self_, pid, &mut name) };
    if found != libc::KERN_SUCCESS {
        return None;
    }
    let mut token: AuditToken = [0; 8];
    let mut count = TASK_AUDIT_TOKEN_COUNT;
    // SAFETY: `token` is valid for `count` natural_t's of writes and `count` is valid to write to.
    let read = unsafe {
        libc::task_info(
            name,
            TASK_AUDIT_TOKEN,
            token.as_mut_ptr().cast(),
            &mut count,
        )
    };
    // SAFETY: `name` is a send right task_name_for_pid gave us, released once; mach_task_self_ is
    // as above.
    unsafe { mach_port_deallocate(mach_task_self_, name) };
    (read == libc::KERN_SUCCESS && count == TASK_AUDIT_TOKEN_COUNT).then_some(token)
}

fn token_word(token: &AuditToken, word: usize) -> io::Result<u32> {
    token
        .get(word)
        .copied()
        .ok_or_else(|| io::Error::other("short audit token"))
}

/// What `renamex_np` says when it cannot rename without replacing: a volume without
/// `VOL_CAP_INT_RENAME_EXCL`, such as exFAT or FAT (`ENOTSUP`, `man 2 rename`), and `EINVAL` in
/// case another refuses the flag that way.
pub(crate) const RENAME_UNSUPPORTED: [libc::c_int; 2] = [libc::ENOTSUP, libc::EINVAL];

/// `renamex_np(from, to, RENAME_EXCL)`: an existing `to` is `EEXIST`, which is `AlreadyExists`.
/// Where it is unsupported, `to` is checked, then renamed.
pub(crate) fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
    let (source, target) = (native(from)?, native(to)?);
    // SAFETY: both paths are NUL-terminated strings that live across the call; the flag is a
    // plain integer.
    let renamed =
        if unsafe { libc::renamex_np(source.as_ptr(), target.as_ptr(), libc::RENAME_EXCL) } == -1 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        };
    unix::check_then_rename_when(renamed, &RENAME_UNSUPPORTED, from, to)
}
