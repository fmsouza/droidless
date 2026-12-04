//! Unix: the process at the other end of a local socket, sessions and process groups, and a
//! child's DevTools pipe on its fds 3 and 4.

use std::io;
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

#[cfg(target_os = "linux")]
use crate::linux as os;
#[cfg(target_os = "macos")]
use crate::macos as os;

/// The process at the other end of a socket, held so that a later check names that very process
/// even if its PID has been reused: on Linux by a pidfd, on macOS by an audit token (PID and PID
/// version) checked against the socket again on each use.
#[derive(Debug)]
pub struct PinnedPeer {
    uid: u32,
    pid: libc::pid_t,
    process: os::Process,
}

/// Pins the process at the other end of `stream`: its user, its PID, and what holds that process.
///
/// On Linux before 6.5 (no `SO_PEERPIDFD`) this is [`io::ErrorKind::Unsupported`]: such a kernel
/// gives only a PID, which cannot be pinned against reuse. So is a Linux peer in another PID
/// namespace, whose PID the kernel gives as 0.
///
/// On macOS the socket names the last process that used the other end, read live, not the one
/// that connected; pin after reading the first request, so the pin is the sender of that request.
pub fn peer(stream: &UnixStream) -> io::Result<PinnedPeer> {
    let (uid, pid, process) = os::pin(stream)?;
    Ok(PinnedPeer { uid, pid, process })
}

impl PinnedPeer {
    /// The peer's effective user id when it connected.
    #[must_use]
    pub fn uid(&self) -> u32 {
        self.uid
    }

    /// The peer's session: the PID of its leader and that leader's start time. Fails when the
    /// peer has gone, since the session read could then be another process's.
    ///
    /// On macOS call it after the request has been read: the socket is checked again to still
    /// name the pinned process, and it names whichever process last used the other end.
    pub fn terminal(&self) -> io::Result<(u64, u64)> {
        let pid = peer_pid(self.pid)?;
        // SAFETY: getsid takes a PID and touches no memory.
        let leader = unsafe { libc::getsid(pid) };
        if leader == -1 {
            return Err(io::Error::last_os_error());
        }
        let started = os::start_time(leader)?;
        if !self.still_there()? {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "the process at the other end of the socket has exited",
            ));
        }
        let leader = u64::try_from(leader).map_err(io::Error::other)?;
        Ok((leader, started))
    }

    /// Whether the pinned process is still running (and, on macOS, still the one at the other end
    /// of the socket). A macOS peer that has closed its end is not there.
    pub fn still_there(&self) -> io::Result<bool> {
        self.process.still_there()
    }
}

/// The peer's PID as the kernel gave it. A PID of 0 or less is a peer outside this process's PID
/// namespace (Linux gives 0), and `getsid(0)` would then read the agent's own session, so every
/// such peer would pass for one terminal: it is refused.
pub(crate) fn peer_pid(pid: libc::pid_t) -> io::Result<libc::pid_t> {
    if pid <= 0 {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "the caller is in another PID namespace",
        ));
    }
    Ok(pid)
}

/// Whether the session led by the process `leader` still has that leader, started at `started`
/// (as [`PinnedPeer::terminal`] read it). A leader that is gone, or whose PID another process now
/// has, is not alive.
#[must_use]
pub fn session_alive(leader: u64, started: u64) -> bool {
    let Ok(pid) = libc::pid_t::try_from(leader) else {
        return false;
    };
    pid > 0 && os::start_time(pid).is_ok_and(|now| now == started)
}

/// Starts the child in a new session, with no controlling terminal and its own process group
/// (which [`kill_group`] ends). On Linux it also gets a new, empty session keyring, so it cannot
/// read a key droidless put in its own; where the kernel refuses keyctl (Docker's default seccomp
/// profile), the child keeps the inherited keyring rather than failing to start.
pub fn own_session(command: &mut Command) {
    let start = || {
        // SAFETY: setsid touches no memory; it is async-signal-safe, so it may run between fork
        // and exec.
        if unsafe { libc::setsid() } == -1 {
            return Err(io::Error::last_os_error());
        }
        #[cfg(target_os = "linux")]
        os::join_new_session_keyring()?;
        Ok(())
    };
    // SAFETY: the closure only makes system calls that are async-signal-safe and allocates
    // nothing (an `io::Error` from an errno is not boxed), which is what `pre_exec` requires of
    // code run in the forked child.
    unsafe { command.pre_exec(start) };
}

/// Gives the child `child_reads` as its fd 3 and `child_writes` as its fd 4, kept open across
/// `exec`: the pipe a browser started with `--remote-debugging-pipe` reads DevTools commands from
/// and writes its answers to. The sources stay open in this process until `command` is dropped.
///
/// In the child both sources are first copied above fd 4, so a source that sits on 3 or 4 is not
/// replaced by the other before it is placed; the copies close at `exec`.
pub fn devtools_fds(command: &mut Command, child_reads: OwnedFd, child_writes: OwnedFd) {
    let place = move || {
        let reads = above_4(child_reads.as_raw_fd())?;
        let writes = above_4(child_writes.as_raw_fd())?;
        onto(reads, 3)?;
        onto(writes, 4)?;
        Ok(())
    };
    // SAFETY: the closure only calls dup2 and fcntl, which are async-signal-safe, and allocates
    // nothing (an `io::Error` from an errno is not boxed), which is what `pre_exec` requires of
    // code run in the forked child.
    unsafe { command.pre_exec(place) };
}

/// A copy of `fd` on the lowest free descriptor above 4, closed at `exec`.
fn above_4(fd: RawFd) -> io::Result<RawFd> {
    // SAFETY: fcntl with F_DUPFD_CLOEXEC takes a descriptor and an int, and touches no memory.
    let copy = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 5) };
    if copy == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(copy)
    }
}

/// Makes `target` a copy of `fd` that is kept open across `exec`.
fn onto(fd: RawFd, target: RawFd) -> io::Result<()> {
    // SAFETY: dup2 takes two descriptors and touches no memory.
    if unsafe { libc::dup2(fd, target) } == -1 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: fcntl with F_GETFD takes a descriptor and touches no memory.
    let flags = unsafe { libc::fcntl(target, libc::F_GETFD) };
    if flags == -1 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: fcntl with F_SETFD takes a descriptor and an int, and touches no memory.
    if unsafe { libc::fcntl(target, libc::F_SETFD, flags & !libc::FD_CLOEXEC) } == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Puts this process in a new session of its own. For the agent, so it outlives the terminal
/// that started it.
pub fn leave_session() -> io::Result<()> {
    // SAFETY: setsid touches no memory.
    if unsafe { libc::setsid() } == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Sends `SIGKILL` to the process group led by `pid`, as started with [`own_session`]. A PID of 0
/// or 1 does nothing: it would name this process's own group, or every process.
pub fn kill_group(pid: u32) {
    let Ok(group) = libc::pid_t::try_from(pid) else {
        return;
    };
    if group <= 1 {
        return;
    }
    // SAFETY: kill takes a PID and a signal and touches no memory.
    unsafe { libc::kill(-group, libc::SIGKILL) };
}

/// Whether the process group led by `pid` still has a process: signal 0 to the group is not
/// refused with `ESRCH`. A process that has ended but is not yet reaped still counts. A PID of 0
/// or 1 names no group droidless started: false.
#[must_use]
pub fn group_has_a_process(pid: u32) -> bool {
    let Ok(group) = libc::pid_t::try_from(pid) else {
        return false;
    };
    if group <= 1 {
        return false;
    }
    // SAFETY: kill with signal 0 sends nothing and touches no memory; it only checks the group.
    if unsafe { libc::kill(-group, 0) } == 0 {
        return true;
    }
    io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
}

/// Sets the core file size limit, soft and hard, to 0.
pub(crate) fn disable_core_dumps() -> io::Result<()> {
    let none = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `none` is a valid rlimit that outlives the call.
    if unsafe { libc::setrlimit(libc::RLIMIT_CORE, &none) } == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

pub(crate) fn lock_memory(bytes: &[u8]) -> io::Result<()> {
    if bytes.is_empty() {
        return Ok(());
    }
    // SAFETY: the pointer and length describe one live allocation; mlock reads no byte of it.
    if unsafe { libc::mlock(bytes.as_ptr().cast(), bytes.len()) } == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

pub(crate) fn user_id() -> u32 {
    // SAFETY: getuid touches no memory and cannot fail.
    unsafe { libc::getuid() }
}

pub(crate) fn group_id() -> u32 {
    // SAFETY: getgid touches no memory and cannot fail.
    unsafe { libc::getgid() }
}

/// The time on `clock`; zero if it cannot be read.
pub(crate) fn clock_time(clock: libc::clockid_t) -> Duration {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `now` is a valid timespec to write to.
    if unsafe { libc::clock_gettime(clock, &mut now) } == -1 {
        return Duration::ZERO;
    }
    match (u64::try_from(now.tv_sec), u64::try_from(now.tv_nsec)) {
        (Ok(secs), Ok(nanos)) => Duration::from_secs(secs)
            .checked_add(Duration::from_nanos(nanos))
            .unwrap_or(Duration::ZERO),
        _ => Duration::ZERO,
    }
}

/// The one-step rename's answer `renamed`, unless it failed with an errno in `unsupported` (a file
/// system or kernel that cannot rename without replacing): then `to` is checked and `from` renamed
/// with a plain rename, which replaces a target that appears between the two.
pub(crate) fn check_then_rename_when(
    renamed: io::Result<()>,
    unsupported: &[libc::c_int],
    from: &Path,
    to: &Path,
) -> io::Result<()> {
    match renamed {
        Err(error)
            if error
                .raw_os_error()
                .is_some_and(|code| unsupported.contains(&code)) =>
        {
            match std::fs::symlink_metadata(to) {
                Ok(_) => Err(io::Error::from(io::ErrorKind::AlreadyExists)),
                Err(absent) if absent.kind() == io::ErrorKind::NotFound => {
                    std::fs::rename(from, to)
                }
                Err(other) => Err(other),
            }
        }
        answer => answer,
    }
}

#[cfg(test)]
#[path = "unix_test.rs"]
mod tests;
