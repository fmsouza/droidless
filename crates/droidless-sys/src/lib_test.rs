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
