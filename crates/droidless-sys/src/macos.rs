//! macOS: audit tokens, `proc_pidinfo`, `PT_DENY_ATTACH` and the screen lock.

use std::ffi::{c_char, c_void};
use std::io;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;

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

/// What holds the peer: the socket, and the audit token it had when pinned. The token names the
/// process by PID and PID version, which together are never reused.
#[derive(Debug)]
pub(crate) struct Process {
    socket: UnixStream,
    identity: AuditToken,
}

impl Process {
    /// The socket's token read again is the same, and the process that has the token's PID now
    /// has the token's PID version: it is the process that connected, and it has not exited.
    /// Once the peer has closed its end the socket has no token to read again; the pinned one
    /// then answers alone, as a pidfd does on Linux.
    pub(crate) fn still_there(&self) -> io::Result<bool> {
        match peer_token(self.socket.as_raw_fd()) {
            Ok(token) if token != self.identity => return Ok(false),
            Ok(_) => {}
            Err(error) if error.raw_os_error() == Some(libc::ENOTCONN) => {}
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

/// Pins the peer of `stream` by the whole audit token of its socket (`LOCAL_PEERTOKEN`).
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

/// The start time of `pid`, in microseconds since the epoch, from `proc_pidinfo`.
pub(crate) fn start_time(pid: libc::pid_t) -> io::Result<u64> {
    let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::zeroed();
    let size = libc::c_int::try_from(size_of::<libc::proc_bsdinfo>()).map_err(io::Error::other)?;
    // SAFETY: `info` is valid for `size` bytes of writes.
    let got = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        )
    };
    if got != size {
        let error = io::Error::last_os_error();
        return Err(if error.raw_os_error() == Some(0) {
            io::Error::other(format!("no information on process {pid}"))
        } else {
            error
        });
    }
    // SAFETY: proc_pidinfo filled all `size` bytes, and every bit pattern is a valid proc_bsdinfo.
    let info = unsafe { info.assume_init() };
    info.pbi_start_tvsec
        .checked_mul(1_000_000)
        .and_then(|micros| micros.checked_add(info.pbi_start_tvusec))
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
