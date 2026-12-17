use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Stdio};

use super::*;
use crate::{harden_process, user_id};

/// Set in a child that is this test binary again: the role it plays for the test that started it.
const ROLE: &str = "DROIDLESS_SYS_TEST_ROLE";

/// The role this process was given, when a test started it as a child.
fn role() -> Option<String> {
    std::env::var(ROLE).ok()
}

/// This test binary again, running only `test` (a fn of this module) with `role`, in its own session.
fn child(test: &str, role: &str) -> Command {
    let module = module_path!().split_once("::").map_or("", |(_, rest)| rest);
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([&format!("{module}::{test}"), "--exact", "--nocapture"])
        .env(ROLE, role)
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    own_session(&mut command);
    command
}

/// The child's part when its role is a socket path: connect to it and wait for one byte.
fn connect_and_wait(path: &str) {
    let mut stream = UnixStream::connect(path).unwrap();
    let mut byte = [0u8; 1];
    let _ = stream.read(&mut byte);
}

/// The next connection on `listener`; fails if `child` ends before it connects.
fn accept_from(listener: &UnixListener, child: &mut Child) -> UnixStream {
    listener.set_nonblocking(true).unwrap();
    let stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                if let Some(status) = child.try_wait().unwrap() {
                    panic!("the child ended before it connected: {status}");
                }
                std::thread::yield_now();
            }
            Err(e) => panic!("accept failed: {e}"),
        }
    };
    stream.set_nonblocking(false).unwrap();
    stream
}

/// A listener at a fresh path, and a child started from `test` that connects to it.
fn connected_child(test: &str) -> (tempfile::TempDir, UnixListener, UnixStream, Child) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s");
    let listener = UnixListener::bind(&path).unwrap();
    let mut child = child(test, path.to_str().unwrap()).spawn().unwrap();
    let stream = accept_from(&listener, &mut child);
    (dir, listener, stream, child)
}

/// Lets the child of `connected_child` go, and waits for it.
fn release(mut stream: UnixStream, mut child: Child) {
    stream.write_all(b"x").unwrap();
    let status = child.wait().unwrap();
    assert!(status.success(), "the child failed: {status}");
}

/// Whether `alive` turns false within a bounded number of checks: a killed process takes a moment
/// to go.
fn ends(mut alive: impl FnMut() -> bool) -> bool {
    (0..200_000).any(|_| {
        let still = alive();
        if still {
            std::thread::yield_now();
        }
        !still
    })
}

/// The state and the process group of `pid`, from `/proc/<pid>/stat`.
#[cfg(target_os = "linux")]
fn state_and_group(pid: &str) -> Option<(String, i32)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let (_, fields) = stat.rsplit_once(')')?;
    let mut fields = fields.split_whitespace();
    let state = fields.next()?.to_string();
    let group = fields.nth(1)?.parse().ok()?;
    Some((state, group))
}

/// Whether `pid` is running (a zombie is not: it has ended and waits to be reaped).
fn alive(pid: i32) -> bool {
    #[cfg(target_os = "linux")]
    {
        state_and_group(&pid.to_string()).is_some_and(|(state, _)| state != "Z" && state != "X")
    }
    #[cfg(target_os = "macos")]
    {
        // SAFETY: signal 0 only checks that the process exists.
        unsafe { libc::kill(pid, 0) == 0 }
    }
}

/// Whether any process of the group `group` is running.
fn group_alive(group: i32) -> bool {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_dir("/proc").unwrap().flatten().any(|entry| {
            state_and_group(&entry.file_name().to_string_lossy())
                .is_some_and(|(state, g)| g == group && state != "Z" && state != "X")
        })
    }
    #[cfg(target_os = "macos")]
    {
        // SAFETY: signal 0 to a negative PID only checks that the group has a process.
        unsafe { libc::kill(-group, 0) == 0 }
    }
}

#[test]
fn peer_is_this_process_when_both_ends_are_ours() {
    // Arrange
    let (ours, _theirs) = UnixStream::pair().unwrap();
    // SAFETY: getsid(0) reads this process's session id and touches no memory.
    let session = unsafe { libc::getsid(0) };
    // Act
    let pinned = peer(&ours).unwrap();
    // Assert
    assert_eq!(pinned.uid(), user_id());
    assert!(pinned.still_there().unwrap());
    assert_eq!(
        pinned.terminal().unwrap().0,
        u64::try_from(session).unwrap()
    );
}

#[cfg(target_os = "linux")]
#[test]
fn peer_is_unsupported_when_the_kernel_lacks_so_peerpidfd() {
    // Arrange
    let missing = io::Error::from_raw_os_error(libc::ENOPROTOOPT);
    let other = io::Error::from_raw_os_error(libc::EBADF);
    // Act
    let missing = crate::linux::peerpidfd_error(missing);
    let other = crate::linux::peerpidfd_error(other);
    // Assert
    assert_eq!(missing.kind(), io::ErrorKind::Unsupported);
    assert_eq!(other.raw_os_error(), Some(libc::EBADF));
}

#[test]
fn peer_pid_is_unsupported_when_the_caller_is_in_another_pid_namespace() {
    // Arrange
    let outside = 0;
    let negative = -1;
    let inside = 42;
    // Act
    let outside = peer_pid(outside);
    let negative = peer_pid(negative);
    let inside = peer_pid(inside);
    // Assert
    let outside = outside.unwrap_err();
    assert_eq!(outside.kind(), io::ErrorKind::Unsupported);
    assert_eq!(
        outside.to_string(),
        "the caller is in another PID namespace"
    );
    assert_eq!(negative.unwrap_err().kind(), io::ErrorKind::Unsupported);
    assert_eq!(inside.unwrap(), 42);
}

#[test]
fn session_alive_is_true_when_the_session_is_this_one() {
    // Arrange
    let leader = libc::pid_t::try_from(std::process::id()).unwrap();
    let started = super::os::start_time(leader).unwrap();
    // Act
    let alive = session_alive(u64::from(std::process::id()), started);
    // Assert
    assert!(alive);
}

#[test]
fn session_alive_is_false_when_the_start_time_is_wrong() {
    // Arrange
    let leader = libc::pid_t::try_from(std::process::id()).unwrap();
    let started = super::os::start_time(leader).unwrap();
    // Act
    let alive = session_alive(u64::from(std::process::id()), started + 1);
    // Assert
    assert!(!alive);
}

#[test]
fn start_time_is_known_when_the_process_belongs_to_root() {
    // Arrange
    let init = 1;
    // Act
    let started = super::os::start_time(init);
    // Assert
    assert!(started.unwrap() > 0);
}

#[test]
fn terminal_is_another_one_when_a_child_starts_in_its_own_session() {
    // Arrange
    if let Some(path) = role() {
        return connect_and_wait(&path);
    }
    let (ours, _theirs) = UnixStream::pair().unwrap();
    let our_terminal = peer(&ours).unwrap().terminal().unwrap();
    let (_dir, _listener, stream, child) =
        connected_child("terminal_is_another_one_when_a_child_starts_in_its_own_session");
    let child_pid = u64::from(child.id());
    // Act
    let terminal = peer(&stream).unwrap().terminal();
    // Assert
    release(stream, child);
    let terminal = terminal.unwrap();
    assert_ne!(terminal, our_terminal);
    assert_eq!(terminal.0, child_pid, "the child leads its own session");
}

#[test]
fn still_there_is_false_when_the_peer_has_exited() {
    // Arrange
    if let Some(path) = role() {
        return connect_and_wait(&path);
    }
    let (_dir, _listener, stream, child) =
        connected_child("still_there_is_false_when_the_peer_has_exited");
    let pinned = peer(&stream).unwrap();
    assert!(pinned.still_there().unwrap(), "the child is still running");
    release(stream, child);
    // Act
    let there = pinned.still_there();
    let terminal = pinned.terminal();
    // Assert
    assert!(!there.unwrap());
    assert!(terminal.is_err(), "{terminal:?}");
}

#[cfg(target_os = "macos")]
#[test]
fn still_there_is_false_when_the_peer_has_closed_its_end() {
    // Arrange
    const TEST: &str = "still_there_is_false_when_the_peer_has_closed_its_end";
    if let Some(path) = role() {
        let mut first = UnixStream::connect(&path).unwrap();
        let _ = first.read(&mut [0u8; 1]);
        drop(first);
        return connect_and_wait(&path);
    }
    let (_dir, listener, mut closed, mut child) = connected_child(TEST);
    let pinned = peer(&closed).unwrap();
    closed.write_all(b"x").unwrap();
    let held = accept_from(&listener, &mut child);
    let mut rest = Vec::new();
    closed.read_to_end(&mut rest).unwrap();
    // Act
    let there = pinned.still_there();
    // Assert
    release(held, child);
    assert!(
        !there.unwrap(),
        "a peer that closed its end has nobody to serve"
    );
}

#[cfg(target_os = "linux")]
mod keyring {
    use std::ffi::CString;

    use super::*;

    /// Whether the kernel refused the keyring calls (Docker's default seccomp profile does).
    pub(super) fn blocked(error: &io::Error) -> bool {
        matches!(error.raw_os_error(), Some(libc::ENOSYS | libc::EPERM))
    }

    /// Adds a `user` key named `name` to this process's session keyring.
    pub(super) fn add(name: &str) -> io::Result<libc::c_long> {
        let name = CString::new(name).unwrap();
        let payload = b"secret";
        // SAFETY: the type and the name are NUL-terminated strings that outlive the call, and the
        // payload pointer and length describe one live buffer.
        let id = unsafe {
            libc::syscall(
                libc::SYS_add_key,
                c"user".as_ptr(),
                name.as_ptr(),
                payload.as_ptr(),
                payload.len(),
                libc::KEY_SPEC_SESSION_KEYRING,
            )
        };
        if id == -1 {
            Err(io::Error::last_os_error())
        } else {
            Ok(id)
        }
    }

    /// Looks for the `user` key named `name` in this process's session keyring.
    pub(super) fn search(name: &str) -> io::Result<libc::c_long> {
        let name = CString::new(name).unwrap();
        // SAFETY: the type and the name are NUL-terminated strings that outlive the call; 0 asks
        // for no keyring to link the key to.
        let id = unsafe {
            libc::syscall(
                libc::SYS_keyctl,
                libc::KEYCTL_SEARCH,
                libc::KEY_SPEC_SESSION_KEYRING,
                c"user".as_ptr(),
                name.as_ptr(),
                0,
            )
        };
        if id == -1 {
            Err(io::Error::last_os_error())
        } else {
            Ok(id)
        }
    }

    /// Revokes the key `id`.
    pub(super) fn revoke(id: libc::c_long) {
        // SAFETY: KEYCTL_REVOKE takes a key id and touches no memory of ours.
        unsafe { libc::syscall(libc::SYS_keyctl, libc::KEYCTL_REVOKE, id) };
    }
}

#[cfg(target_os = "linux")]
#[test]
fn keyring_key_is_hidden_from_a_child_when_it_starts_in_its_own_session() {
    // Arrange
    const TEST: &str = "keyring_key_is_hidden_from_a_child_when_it_starts_in_its_own_session";
    if let Some(name) = role() {
        let found = keyring::search(&name);
        assert_eq!(found.map_err(|e| e.raw_os_error()), Err(Some(libc::ENOKEY)));
        return;
    }
    let name = format!("droidless-sys-test-{}", std::process::id());
    let key = match keyring::add(&name) {
        Ok(key) => key,
        Err(e) if keyring::blocked(&e) && std::env::var_os("CI").is_none() => {
            eprintln!("skipped: the kernel refuses keyctl here ({e}); CI runs it");
            return;
        }
        Err(e) => panic!("could not add a key to the session keyring: {e}"),
    };
    assert!(
        keyring::search(&name).is_ok(),
        "the parent sees its own key"
    );
    // Act
    let output = child(TEST, &name).stderr(Stdio::piped()).output();
    // Assert
    keyring::revoke(key);
    let output = output.unwrap();
    assert!(
        output.status.success(),
        "the child found the key or failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn kill_group_ends_a_grandchild_when_the_child_is_a_shell() {
    // Arrange
    let mut command = Command::new("sh");
    command
        .args(["-c", "sleep 30 & echo $!; wait"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    own_session(&mut command);
    let mut shell = command.spawn().unwrap();
    let mut line = String::new();
    BufReader::new(shell.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let sleeper: i32 = line.trim().parse().unwrap();
    let group = i32::try_from(shell.id()).unwrap();
    // Act
    kill_group(shell.id());
    // Assert
    let status = shell.wait().unwrap();
    assert_eq!(status.signal(), Some(libc::SIGKILL));
    assert!(
        ends(|| alive(sleeper)),
        "the grandchild {sleeper} is still running"
    );
    assert!(
        ends(|| group_alive(group)),
        "the group {group} still has a process"
    );
}

#[test]
fn group_has_a_process_is_false_when_the_killed_group_has_been_reaped() {
    // Arrange
    let mut command = Command::new("sh");
    command.args(["-c", "sleep 30"]).stdin(Stdio::null());
    own_session(&mut command);
    let mut shell = command.spawn().unwrap();
    let running = group_has_a_process(shell.id());
    // Act
    kill_group(shell.id());
    shell.wait().unwrap();
    // Assert
    assert!(running, "the group was not found while it ran");
    assert!(
        ends(|| group_has_a_process(shell.id())),
        "the group still has a process"
    );
}

#[test]
fn core_dumps_are_off_when_the_process_is_hardened() {
    // Arrange: raise the soft limit as far as allowed, so the test does not pass on a default 0.
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: limit is a valid rlimit to write to.
    assert_eq!(unsafe { libc::getrlimit(libc::RLIMIT_CORE, &mut limit) }, 0);
    limit.rlim_cur = limit.rlim_max;
    // SAFETY: limit is a valid rlimit to read.
    assert_eq!(unsafe { libc::setrlimit(libc::RLIMIT_CORE, &limit) }, 0);
    // Act
    let result = harden_process();
    // Assert
    result.unwrap();
    // SAFETY: limit is a valid rlimit to write to.
    assert_eq!(unsafe { libc::getrlimit(libc::RLIMIT_CORE, &mut limit) }, 0);
    assert_eq!((limit.rlim_cur, limit.rlim_max), (0, 0));
    #[cfg(target_os = "linux")]
    // SAFETY: PR_GET_DUMPABLE takes no argument and touches no memory.
    assert_eq!(unsafe { libc::prctl(libc::PR_GET_DUMPABLE) }, 0);
}

/// A source file holding `new` in a fresh directory, and the target path beside it.
fn rename_pair() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("from");
    let to = dir.path().join("to");
    std::fs::write(&from, b"new").unwrap();
    (dir, from, to)
}

#[test]
fn check_then_rename_moves_the_file_when_the_system_cannot_and_the_target_is_absent() {
    // Arrange
    let (_dir, from, to) = rename_pair();
    let answer = Err(io::Error::from_raw_os_error(libc::ENOTSUP));
    // Act
    let result = check_then_rename_when(answer, &[libc::ENOTSUP], &from, &to);
    // Assert
    assert!(result.is_ok(), "{result:?}");
    assert!(std::fs::symlink_metadata(&from).is_err());
    assert_eq!(std::fs::read(&to).unwrap(), b"new");
}

#[test]
fn check_then_rename_is_already_exists_when_the_system_cannot_and_the_target_is_there() {
    // Arrange
    let (_dir, from, to) = rename_pair();
    std::fs::write(&to, b"keep").unwrap();
    let answer = Err(io::Error::from_raw_os_error(libc::ENOTSUP));
    // Act
    let error = check_then_rename_when(answer, &[libc::ENOTSUP], &from, &to).unwrap_err();
    // Assert
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{error}");
    assert_eq!(std::fs::read(&from).unwrap(), b"new");
    assert_eq!(std::fs::read(&to).unwrap(), b"keep");
}

#[test]
fn check_then_rename_returns_the_error_and_renames_nothing_when_the_errno_is_another() {
    // Arrange
    let (_dir, from, to) = rename_pair();
    let answer = Err(io::Error::from_raw_os_error(libc::EACCES));
    // Act
    let error = check_then_rename_when(answer, &[libc::ENOTSUP], &from, &to).unwrap_err();
    // Assert
    assert_eq!(error.raw_os_error(), Some(libc::EACCES));
    assert_eq!(std::fs::read(&from).unwrap(), b"new");
    assert!(std::fs::symlink_metadata(&to).is_err());
}

#[test]
fn rename_unsupported_names_what_this_system_says_when_it_cannot_rename_without_replacing() {
    // Arrange
    #[cfg(target_os = "linux")]
    let expected = [libc::EINVAL, libc::ENOSYS];
    #[cfg(target_os = "macos")]
    let expected = [libc::EINVAL, libc::ENOTSUP];
    // Act
    let mut unsupported = os::RENAME_UNSUPPORTED.to_vec();
    unsupported.sort_unstable();
    // Assert
    let mut expected = expected.to_vec();
    expected.sort_unstable();
    assert_eq!(unsupported, expected);
}

#[test]
fn devtools_fds_keeps_its_sources_when_they_sit_on_fd_3_or_4() {
    // Arrange
    const TEST: &str = "devtools_fds_keeps_its_sources_when_they_sit_on_fd_3_or_4";
    if role().is_none() {
        // Fds 3 and 4 are taken over below, so that part runs in a child of its own.
        let status = child(TEST, "sources").status().unwrap();
        assert!(status.success(), "the child failed: {status}");
        return;
    }
    // A pipe on the lowest free fds, 3 and 4 in a fresh process, so the pipes below land above
    // them; dup2 replaces it, so its ends are let go of without being closed.
    let (low_read, low_write) = io::pipe().unwrap();
    let low = (low_read.into_raw_fd(), low_write.into_raw_fd());
    assert_eq!(low, (3, 4), "fds 3 and 4 were free");
    let (child_reads, mut to_child) = io::pipe().unwrap();
    let (mut from_child, child_writes) = io::pipe().unwrap();
    // Each source sits where the other must go: the child's reading end on 4, its writing end on 3.
    // SAFETY: dup2 takes two descriptors and touches no memory; fds 3 and 4 of this child are not
    // used by anything else.
    unsafe {
        assert_ne!(libc::dup2(child_reads.as_raw_fd(), 4), -1);
        assert_ne!(libc::dup2(child_writes.as_raw_fd(), 3), -1);
    }
    drop((child_reads, child_writes));
    // SAFETY: fds 4 and 3 were just made by dup2 and nothing else owns them.
    let (reads_on_4, writes_on_3) = unsafe { (OwnedFd::from_raw_fd(4), OwnedFd::from_raw_fd(3)) };
    let mut command = Command::new("sh");
    command
        .args(["-c", "head -c 5 <&3 >&4"])
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    // Act
    devtools_fds(&mut command, reads_on_4, writes_on_3);
    let mut echo = command.spawn().unwrap();
    drop(command);
    to_child.write_all(b"hello").unwrap();
    drop(to_child);
    let mut echoed = Vec::new();
    from_child.read_to_end(&mut echoed).unwrap();
    // Assert
    assert_eq!(echoed, b"hello");
    assert!(echo.wait().unwrap().success());
}
