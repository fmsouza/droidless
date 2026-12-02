//! Linux: the dumpable flag, pidfds, `/proc`, the session keyring and `renameat2`.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::Path;

use crate::cleanup::native;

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

/// Pins the peer of `stream` with `SO_PEERPIDFD` (Linux 6.5): a pidfd for the process that
/// connected, taken from the socket itself. A kernel without that option cannot pin a peer against
/// PID reuse (`SO_PEERCRED` only gives the PID cached at connect), so it is refused.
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
        return Err(peerpidfd_error(io::Error::last_os_error()));
    }
    // SAFETY: the kernel just opened `pidfd` for us and nothing else owns it.
    let pidfd = unsafe { OwnedFd::from_raw_fd(pidfd) };
    Ok((credentials.uid, credentials.pid, Process { pidfd }))
}

/// What a failed `SO_PEERPIDFD` read means: `ENOPROTOOPT` is a kernel older than 6.5, which
/// cannot pin a peer, so `Unsupported`; any other error is returned as it is.
pub(crate) fn peerpidfd_error(error: io::Error) -> io::Error {
    if error.raw_os_error() == Some(libc::ENOPROTOOPT) {
        io::Error::new(
            io::ErrorKind::Unsupported,
            "this kernel cannot pin the process at the other end of a socket: SO_PEERPIDFD needs \
             Linux 6.5 or later",
        )
    } else {
        error
    }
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

/// `renameat2(AT_FDCWD, from, AT_FDCWD, to, RENAME_NOREPLACE)`: an existing `to` is `EEXIST`,
/// which is `AlreadyExists`. A file system that cannot do it (`EINVAL`) or a kernel without the
/// call (`ENOSYS`) gets a check, then a plain rename.
pub(crate) fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
    let (source, target) = (native(from)?, native(to)?);
    // SAFETY: both paths are NUL-terminated strings that live across the call; AT_FDCWD makes
    // them relative to the working directory, as `rename` does; the flag is a plain integer.
    let renamed = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            source.as_ptr(),
            libc::AT_FDCWD,
            target.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if renamed == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if !matches!(error.raw_os_error(), Some(libc::EINVAL | libc::ENOSYS)) {
        return Err(error);
    }
    match std::fs::symlink_metadata(to) {
        Ok(_) => Err(io::Error::from(io::ErrorKind::AlreadyExists)),
        Err(absent) if absent.kind() == io::ErrorKind::NotFound => std::fs::rename(from, to),
        Err(other) => Err(other),
    }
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
