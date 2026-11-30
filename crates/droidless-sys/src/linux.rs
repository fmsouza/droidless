//! Linux: the dumpable flag, pidfds, `/proc` and the session keyring.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;

/// The clock that counts the time the machine has been awake (it stops during suspend).
pub(crate) const AWAKE_CLOCK: libc::clockid_t = libc::CLOCK_MONOTONIC;

/// What holds the peer: a pidfd, which names that very process even once its PID is reused.
#[derive(Debug)]
pub(crate) struct Process {
    pidfd: OwnedFd,
}

impl Process {
    /// A pidfd becomes readable when its process exits.
    pub(crate) fn still_there(&self) -> io::Result<bool> {
        let mut poll = libc::pollfd {
            fd: self.pidfd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        loop {
            // SAFETY: `poll` is one valid pollfd, the count says one, and 0 does not wait.
            let ready = unsafe { libc::poll(&mut poll, 1, 0) };
            if ready == -1 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
            return Ok(ready == 0);
        }
    }
}

/// Turns off the dumpable flag: no core dump, and no `ptrace` or `/proc/<pid>/mem` for other
/// processes of the same user.
pub(crate) fn set_non_dumpable() -> io::Result<()> {
    // SAFETY: PR_SET_DUMPABLE takes one integer argument and touches no memory of ours.
    if unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0 as libc::c_ulong) } == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Pins the peer of `stream` with `SO_PEERPIDFD` (Linux 6.5), or by its PID where the kernel lacks
/// that option.
pub(crate) fn pin(stream: &UnixStream) -> io::Result<(u32, libc::pid_t, Process)> {
    let socket = stream.as_raw_fd();
    let credentials = peer_credentials(socket)?;
    let mut pidfd: libc::c_int = -1;
    let mut len = socklen::<libc::c_int>()?;
    // SAFETY: `pidfd` and `len` are valid to write to and `len` holds `pidfd`'s size.
    let got = unsafe {
        libc::getsockopt(
            socket,
            libc::SOL_SOCKET,
            libc::SO_PEERPIDFD,
            (&raw mut pidfd).cast(),
            &mut len,
        )
    };
    if got == -1 {
        let error = io::Error::last_os_error();
        return match error.raw_os_error() {
            Some(libc::ENOPROTOOPT) => pin_by_pidfd_open(stream),
            _ => Err(error),
        };
    }
    // SAFETY: the kernel just opened `pidfd` for us and nothing else owns it.
    let pidfd = unsafe { OwnedFd::from_raw_fd(pidfd) };
    Ok((credentials.uid, credentials.pid, Process { pidfd }))
}

/// Pins the peer of `stream` by its PID: `SO_PEERCRED`, then `pidfd_open` on that PID, then
/// `SO_PEERCRED` again, which must name the same PID.
pub(crate) fn pin_by_pidfd_open(stream: &UnixStream) -> io::Result<(u32, libc::pid_t, Process)> {
    let socket = stream.as_raw_fd();
    let before = peer_credentials(socket)?;
    // SAFETY: pidfd_open takes a PID and flags and touches no memory.
    let opened = unsafe { libc::syscall(libc::SYS_pidfd_open, before.pid, 0) };
    if opened == -1 {
        let error = io::Error::last_os_error();
        return Err(match error.raw_os_error() {
            Some(libc::ENOSYS | libc::EPERM) => io::Error::new(
                io::ErrorKind::Unsupported,
                "this kernel cannot pin a process: pidfd_open needs Linux 5.3 or later, and must \
                 not be blocked",
            ),
            _ => error,
        });
    }
    let opened = RawFd::try_from(opened).map_err(io::Error::other)?;
    // SAFETY: the kernel just opened `opened` for us and nothing else owns it.
    let pidfd = unsafe { OwnedFd::from_raw_fd(opened) };
    let after = peer_credentials(socket)?;
    if after.pid != before.pid {
        return Err(io::Error::other(
            "the process at the other end of the socket changed while it was pinned",
        ));
    }
    Ok((before.uid, before.pid, Process { pidfd }))
}

/// The start time of `pid`, in clock ticks after boot: field 22 of `/proc/<pid>/stat`.
pub(crate) fn start_time(pid: libc::pid_t) -> io::Result<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat"))?;
    // The command name, field 2, is in parentheses and may hold spaces or parentheses itself;
    // the fields after the last `)` start at field 3.
    stat.rsplit_once(')')
        .and_then(|(_, fields)| fields.split_whitespace().nth(22 - 3))
        .and_then(|field| field.parse().ok())
        .ok_or_else(|| io::Error::other(format!("/proc/{pid}/stat has no start time")))
}

/// Joins a new, empty session keyring. Runs between fork and exec, so it only makes a system
/// call. A kernel that refuses keyctl (`ENOSYS`, or `EPERM` from a seccomp filter such as
/// Docker's default) is not an error: the child keeps the inherited keyring.
pub(crate) fn join_new_session_keyring() -> io::Result<()> {
    // SAFETY: KEYCTL_JOIN_SESSION_KEYRING with a null name reads no memory; it is a raw system
    // call, so it may run between fork and exec.
    let joined = unsafe {
        libc::syscall(
            libc::SYS_keyctl,
            libc::KEYCTL_JOIN_SESSION_KEYRING,
            std::ptr::null::<libc::c_char>(),
        )
    };
    if joined == -1 {
        let error = io::Error::last_os_error();
        if !matches!(error.raw_os_error(), Some(libc::ENOSYS | libc::EPERM)) {
            return Err(error);
        }
    }
    Ok(())
}

fn peer_credentials(socket: RawFd) -> io::Result<libc::ucred> {
    let mut credentials = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = socklen::<libc::ucred>()?;
    // SAFETY: `credentials` and `len` are valid to write to and `len` holds its size.
    let got = unsafe {
        libc::getsockopt(
            socket,
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut credentials).cast(),
            &mut len,
        )
    };
    if got == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(credentials)
    }
}

fn socklen<T>() -> io::Result<libc::socklen_t> {
    libc::socklen_t::try_from(size_of::<T>()).map_err(io::Error::other)
}
