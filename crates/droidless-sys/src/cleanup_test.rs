use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::*;

/// The slots are one table for the whole process: tests that fill or count them take turns.
static TABLE: Mutex<()> = Mutex::new(());

fn take_turn() -> MutexGuard<'static, ()> {
    TABLE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether a slot holds `path`, ready for the handler.
fn holds(path: &Path) -> bool {
    let wanted = os::native(&std::path::absolute(path).unwrap()).unwrap();
    FILES.iter().any(|slot| {
        slot.state.load(Ordering::Acquire) == READY
            // SAFETY: the tests take turns, so no other thread writes the slot while it is read.
            && unsafe { (*slot.path.get()).as_ref() } == Some(&wanted)
    })
}

/// How many group slots hold a pid.
fn groups_held() -> usize {
    GROUPS
        .iter()
        .filter(|group| group.load(Ordering::Acquire) != 0)
        .count()
}

/// A path that is only registered, never created: no handler runs in these tests' process.
fn scratch(name: &str) -> PathBuf {
    PathBuf::from(format!("droidless-cleanup-{name}"))
}

#[cfg(unix)]
mod on_signal {
    use std::os::unix::process::ExitStatusExt;
    use std::process::{Command, Stdio};

    use super::super::*;

    /// Set in a child that is this test binary again: the file it registers.
    const ROLE: &str = "DROIDLESS_SYS_CLEANUP_ROLE";

    /// This test binary again, running only `test` (a fn of this module) with `role`.
    fn child(test: &str, role: &str) -> Command {
        let module = module_path!().split_once("::").map_or("", |(_, rest)| rest);
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args([&format!("{module}::{test}"), "--exact", "--nocapture"])
            .env(ROLE, role)
            .stdin(Stdio::null())
            .stdout(Stdio::null());
        command
    }

    #[test]
    fn remove_on_signal_unlinks_the_file_when_the_process_gets_sigterm() {
        // Arrange
        const TEST: &str = "remove_on_signal_unlinks_the_file_when_the_process_gets_sigterm";
        if let Ok(path) = std::env::var(ROLE) {
            install();
            let _guard = remove_on_signal(Path::new(&path)).unwrap();
            // SAFETY: raise sends a signal to this thread and touches no memory.
            unsafe { libc::raise(libc::SIGTERM) };
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("droidless-sign-1-0123456789abcdef.p12");
        std::fs::write(&path, b"keystore").unwrap();
        // Act
        let status = child(TEST, path.to_str().unwrap()).status().unwrap();
        // Assert
        assert_eq!(status.signal(), Some(libc::SIGTERM), "{status}");
        assert!(!path.exists(), "the file is still there");
        assert!(dir.path().exists(), "only the file is removed");
    }

    #[test]
    fn signal_leaves_the_file_when_its_guard_was_dropped() {
        // Arrange
        const TEST: &str = "signal_leaves_the_file_when_its_guard_was_dropped";
        if let Ok(path) = std::env::var(ROLE) {
            install();
            drop(remove_on_signal(Path::new(&path)).unwrap());
            // SAFETY: raise sends a signal to this thread and touches no memory.
            unsafe { libc::raise(libc::SIGTERM) };
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kept.p12");
        std::fs::write(&path, b"keystore").unwrap();
        // Act
        let status = child(TEST, path.to_str().unwrap()).status().unwrap();
        // Assert
        assert_eq!(status.signal(), Some(libc::SIGTERM), "{status}");
        assert!(path.exists(), "an unregistered file was removed");
    }

    #[test]
    fn sigint_ends_the_watched_group_when_the_process_is_killed() {
        // Arrange
        const TEST: &str = "sigint_ends_the_watched_group_when_the_process_is_killed";
        if let Ok(pid) = std::env::var(ROLE) {
            install();
            watch_group(pid.parse().unwrap());
            // SAFETY: raise sends a signal to this thread and touches no memory.
            unsafe { libc::raise(libc::SIGINT) };
            return;
        }
        let mut sleeper = Command::new("sleep");
        sleeper.arg("30").stdin(Stdio::null());
        crate::unix::own_session(&mut sleeper);
        let mut sleeper = sleeper.spawn().unwrap();
        // Act
        let status = child(TEST, &sleeper.id().to_string()).status().unwrap();
        // Assert
        assert_eq!(status.signal(), Some(libc::SIGINT), "{status}");
        let ended = sleeper.wait().unwrap();
        assert_eq!(ended.signal(), Some(libc::SIGTERM), "{ended}");
    }
}

#[test]
fn guard_drop_unregisters_the_file_when_dropped() {
    // Arrange
    let _turn = take_turn();
    let path = scratch("dropped.p12");
    let guard = remove_on_signal(&path).unwrap();
    assert!(holds(&path), "the file was not registered");
    // Act
    drop(guard);
    // Assert
    assert!(!holds(&path), "the file is still registered");
}

#[test]
fn is_registered_is_true_only_when_the_guard_lives() {
    // Arrange
    let _turn = take_turn();
    let path = scratch("lock");
    let before = is_registered(&path);
    let guard = remove_on_signal(&path).unwrap();
    // Act
    let held = is_registered(&path);
    let ready = holds(&path);
    drop(guard);
    let after = is_registered(&path);
    // Assert
    assert!(!before, "registered before remove_on_signal");
    assert!(held, "not registered while the guard lives");
    assert!(ready, "the slot was not left ready for the handler");
    assert!(!after, "still registered after the guard dropped");
}

#[test]
fn remove_on_signal_is_an_error_when_sixteen_are_held() {
    // Arrange
    let _turn = take_turn();
    let held: Vec<FileGuard> = (0..16)
        .map(|n| remove_on_signal(&scratch(&format!("held-{n}.p12"))).unwrap())
        .collect();
    // Act
    let seventeenth = remove_on_signal(&scratch("seventeenth.p12"));
    // Assert
    assert_eq!(held.len(), 16);
    let error = seventeenth.unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::QuotaExceeded, "{error}");
    drop(held);
    assert!(remove_on_signal(&scratch("after.p12")).is_ok());
}

#[test]
fn remove_on_signal_is_an_error_when_the_path_holds_a_nul() {
    // Arrange
    let _turn = take_turn();
    let path = scratch("a\0b.p12");
    // Act
    let result = remove_on_signal(&path);
    // Assert
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidInput);
    assert!(remove_on_signal(&scratch("plain.p12")).is_ok());
}

#[test]
fn watch_group_holds_no_slot_when_the_pid_is_0_or_1() {
    // Arrange
    let _turn = take_turn();
    let before = groups_held();
    // Act
    watch_group(0);
    watch_group(1);
    // Assert
    assert_eq!(groups_held(), before);
    watch_group(4_000_001);
    assert_eq!(groups_held(), before + 1, "a real pid takes a slot");
    forget_group(4_000_001);
    assert_eq!(groups_held(), before, "forgetting frees the slot");
}
