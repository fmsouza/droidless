use super::*;

/// Whether `error` says a limit on locked memory was reached, rather than that locking failed.
fn is_limit_error(error: &io::Error) -> bool {
    #[cfg(unix)]
    let limits = [libc::ENOMEM, libc::EPERM, libc::EAGAIN];
    // ERROR_WORKING_SET_QUOTA, ERROR_NOT_ENOUGH_QUOTA, ERROR_PRIVILEGE_NOT_HELD.
    #[cfg(windows)]
    let limits = [1453, 1816, 1314];
    error
        .raw_os_error()
        .is_some_and(|code| limits.contains(&code))
}

#[test]
fn awake_time_does_not_go_back_when_read_twice() {
    // Arrange
    let first = awake_time();
    // Act
    let second = awake_time();
    // Assert
    assert!(
        first > Duration::ZERO,
        "the machine has been awake for {first:?}"
    );
    assert!(second >= first, "{second:?} is before {first:?}");
}

#[test]
fn lock_memory_is_ok_or_a_limit_error_when_given_a_page() {
    // Arrange
    let page = vec![7u8; 4096];
    // Act
    let result = lock_memory(&page);
    // Assert
    if let Err(error) = result {
        assert!(is_limit_error(&error), "locking a page failed: {error}");
    }
}

#[cfg(unix)]
#[test]
fn user_id_is_the_real_user_id_when_on_unix() {
    // Arrange
    // SAFETY: getuid reads this process's real user id and cannot fail.
    let real = unsafe { libc::getuid() };
    // Act
    let id = user_id();
    // Assert
    assert_eq!(id, real);
}

#[cfg(unix)]
#[test]
fn group_id_is_the_real_group_id_when_on_unix() {
    // Arrange
    // SAFETY: getgid reads this process's real group id and cannot fail.
    let real = unsafe { libc::getgid() };
    // Act
    let id = group_id();
    // Assert
    assert_eq!(id, real);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn deny_attach_is_ok_when_not_on_macos() {
    // Arrange / Act
    let result = deny_attach();
    // Assert
    assert!(result.is_ok(), "{result:?}");
}

#[cfg(target_os = "macos")]
#[test]
fn screen_locked_is_known_when_on_macos() {
    // Arrange / Act
    let locked = screen_locked();
    // Assert
    assert!(locked.is_some());
}

#[cfg(not(target_os = "macos"))]
#[test]
fn screen_locked_is_none_when_not_on_macos() {
    // Arrange / Act
    let locked = screen_locked();
    // Assert
    assert_eq!(locked, None);
}

#[test]
fn process_alive_is_true_when_asked_for_itself() {
    // Arrange
    let pid = std::process::id();
    // Act
    let alive = process_alive(pid);
    // Assert
    assert!(alive);
}

#[test]
fn process_alive_is_false_when_the_pid_has_ended() {
    // Arrange
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--list")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    assert!(child.wait().unwrap().success());
    // Act
    let alive = process_alive(pid);
    // Assert
    assert!(!alive, "the reaped child {pid} is alive");
    assert!(process_alive(std::process::id()), "this process is alive");
}

#[test]
fn process_alive_is_false_when_the_pid_is_0() {
    // Arrange
    let pid = 0;
    // Act
    let alive = process_alive(pid);
    // Assert
    assert!(!alive);
    assert!(process_alive(std::process::id()));
}

#[test]
fn rename_noreplace_moves_the_file_when_the_target_is_absent() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("from");
    let to = dir.path().join("to");
    std::fs::write(&from, b"moved").unwrap();
    // Act
    let result = rename_noreplace(&from, &to);
    // Assert
    assert!(result.is_ok(), "{result:?}");
    assert!(std::fs::symlink_metadata(&from).is_err());
    assert_eq!(std::fs::read(&to).unwrap(), b"moved");
}

#[test]
fn rename_noreplace_is_already_exists_when_the_target_is_a_file() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("from");
    let to = dir.path().join("to");
    std::fs::write(&from, b"new").unwrap();
    std::fs::write(&to, b"keep").unwrap();
    // Act
    let error = rename_noreplace(&from, &to).unwrap_err();
    // Assert
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{error}");
    assert_eq!(std::fs::read(&from).unwrap(), b"new");
    assert_eq!(std::fs::read(&to).unwrap(), b"keep");
}

#[test]
fn rename_noreplace_is_already_exists_when_the_target_is_a_directory() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("from");
    let to = dir.path().join("to");
    std::fs::create_dir(&from).unwrap();
    std::fs::create_dir(&to).unwrap();
    std::fs::write(to.join("keep.txt"), b"keep").unwrap();
    // Act
    let error = rename_noreplace(&from, &to).unwrap_err();
    // Assert
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{error}");
    assert!(std::fs::metadata(&from).unwrap().is_dir());
    assert_eq!(std::fs::read(to.join("keep.txt")).unwrap(), b"keep");
}

#[cfg(unix)]
#[test]
fn rename_noreplace_is_already_exists_when_the_target_is_a_dangling_symlink() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("from");
    let to = dir.path().join("to");
    let missing = dir.path().join("missing");
    std::fs::write(&from, b"new").unwrap();
    std::os::unix::fs::symlink(&missing, &to).unwrap();
    // Act
    let error = rename_noreplace(&from, &to).unwrap_err();
    // Assert
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{error}");
    assert_eq!(std::fs::read_link(&to).unwrap(), missing);
    assert!(std::fs::symlink_metadata(&missing).is_err());
    assert_eq!(std::fs::read(&from).unwrap(), b"new");
}

#[cfg(windows)]
#[test]
fn rename_noreplace_is_already_exists_when_the_target_is_a_junction() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("from");
    let to = dir.path().join("to");
    let target = dir.path().join("target");
    std::fs::create_dir(&from).unwrap();
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("keep.txt"), b"keep").unwrap();
    let made = std::process::Command::new("cmd")
        .arg("/c")
        .arg("mklink")
        .arg("/J")
        .arg(&to)
        .arg(&target)
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    // Act
    let error = rename_noreplace(&from, &to).unwrap_err();
    // Assert
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{error}");
    assert!(
        std::fs::symlink_metadata(&to)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(std::fs::read(to.join("keep.txt")).unwrap(), b"keep");
    assert_eq!(std::fs::read(target.join("keep.txt")).unwrap(), b"keep");
    assert!(std::fs::metadata(&from).unwrap().is_dir());
}
