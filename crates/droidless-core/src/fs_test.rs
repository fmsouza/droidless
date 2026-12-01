use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;

use super::*;

#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};

#[derive(Debug, Default)]
struct Counter(AtomicU8);

impl Random for Counter {
    fn fill(&self, bytes: &mut [u8]) -> Result<()> {
        for byte in bytes {
            *byte = self.0.fetch_add(1, Ordering::SeqCst);
        }
        Ok(())
    }
}

#[cfg(unix)]
fn mode_of(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

#[cfg(unix)]
#[test]
fn write_new_private_makes_a_0600_file_when_the_umask_is_open() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("key");
    // Act
    let result = write_new_private(&path, b"secret");
    // Assert
    assert!(result.is_ok());
    assert_eq!(mode_of(&path), 0o600);
    assert_eq!(read(&path).unwrap(), b"secret");
}

#[cfg(unix)]
#[test]
fn sync_dir_is_a_config_error_naming_the_directory_when_it_is_gone() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let gone = dir.path().join("gone");
    // Act
    let error = sync_dir(&gone).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(error.to_string().contains(&gone.display().to_string()));
}

#[cfg(unix)]
#[test]
fn write_atomic_replaces_the_file_when_its_directory_can_be_synced() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    write_new_private(&path, b"old").unwrap();
    // Act
    let result = write_atomic(&path, b"new", &Counter::default());
    // Assert
    assert!(result.is_ok());
    assert_eq!(read(&path).unwrap(), b"new");
    assert_eq!(mode_of(&path), 0o600);
}

#[cfg(unix)]
#[test]
fn write_new_private_creates_the_file_when_its_directory_can_be_synced() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("key");
    // Act
    let result = write_new_private(&path, b"secret");
    // Assert
    assert!(result.is_ok());
    assert_eq!(read(&path).unwrap(), b"secret");
    assert_eq!(mode_of(&path), 0o600);
}

#[test]
fn write_new_private_is_a_config_error_and_keeps_the_file_when_the_path_exists() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("key");
    write_new_private(&path, b"old").unwrap();
    // Act
    let error = write_new_private(&path, b"new").unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(error.to_string().contains("exists — choose another path"));
    assert_eq!(read(&path).unwrap(), b"old");
}

#[cfg(unix)]
#[test]
fn write_new_private_is_a_config_error_when_the_path_is_a_dangling_symlink() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    let link = dir.path().join("link");
    symlink(&target, &link).unwrap();
    // Act
    let error = write_new_private(&link, b"secret").unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(!exists(&target));
}

#[test]
fn write_atomic_replaces_the_file_and_leaves_no_temporary_when_it_succeeds() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    write_new_private(&path, b"old").unwrap();
    // Act
    let result = write_atomic(&path, b"new", &Counter::default());
    // Assert
    assert!(result.is_ok());
    assert_eq!(read(&path).unwrap(), b"new");
    assert_eq!(list(dir.path()).unwrap(), vec![path]);
}

#[cfg(unix)]
#[test]
fn write_atomic_makes_a_0600_file_when_the_target_is_new() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    // Act
    write_atomic(&path, b"new", &Counter::default()).unwrap();
    // Assert
    assert_eq!(mode_of(&path), 0o600);
}

#[test]
fn write_atomic_removes_the_temporary_when_the_rename_fails() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("occupied");
    create_private_dir(&path).unwrap();
    write_new_private(&path.join("inner"), b"x").unwrap();
    // Act
    let error = write_atomic(&path, b"new", &Counter::default()).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert_eq!(list(dir.path()).unwrap(), vec![path]);
}

#[test]
fn read_at_returns_the_bytes_of_the_range_when_asked() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bundle.aab");
    write_new_private(&path, b"0123456789").unwrap();
    let mut file = open(&path).unwrap();
    // Act
    let middle = file.read_at(3, 4).unwrap();
    let again = file.read_at(0, 2).unwrap();
    // Assert
    assert_eq!(middle, b"3456");
    assert_eq!(again, b"01");
    assert_eq!(file.len(), 10);
    assert_eq!(file.path(), path);
}

#[test]
fn read_at_returns_fewer_bytes_when_the_range_passes_the_end() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bundle.aab");
    write_new_private(&path, b"0123456789").unwrap();
    let mut file = open(&path).unwrap();
    // Act
    let tail = file.read_at(8, 100).unwrap();
    let past = file.read_at(10, 4).unwrap();
    let far = file.read_at(500, 4).unwrap();
    // Assert
    assert_eq!(tail, b"89");
    assert!(past.is_empty());
    assert!(far.is_empty());
}

#[test]
fn open_is_a_config_error_when_the_path_is_a_directory() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    // Act
    let error = open(dir.path()).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert_eq!(
        error.to_string(),
        format!(
            "[config] {} is not a file \u{2014} name a file, not a directory",
            dir.path().display()
        )
    );
}

#[cfg(unix)]
#[test]
fn open_follows_a_symlink_when_the_path_is_one() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("real");
    write_new_private(&target, b"abc").unwrap();
    let link = dir.path().join("link");
    symlink(&target, &link).unwrap();
    // Act
    let mut file = open(&link).unwrap();
    // Assert
    assert_eq!(file.len(), 3);
    assert_eq!(file.read_at(1, 5).unwrap(), b"bc");
}

#[test]
fn write_atomic_with_writes_the_streamed_bytes_when_the_fill_succeeds() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("download.apk");
    write_new_private(&path, b"old").unwrap();
    // Act
    let result = write_atomic_with(&path, &Counter::default(), &mut |out| {
        out.write_all(b"hello ").map_err(|e| failure(&path, &e))?;
        out.write_all(b"world").map_err(|e| failure(&path, &e))
    });
    // Assert
    assert!(result.is_ok());
    assert_eq!(read(&path).unwrap(), b"hello world");
    assert_eq!(list(dir.path()).unwrap(), vec![path.clone()]);
    #[cfg(unix)]
    assert_eq!(mode_of(&path), 0o600);
}

#[test]
fn write_atomic_with_leaves_no_file_when_the_fill_fails() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("download.apk");
    // Act
    let error = write_atomic_with(&path, &Counter::default(), &mut |out| {
        out.write_all(b"partial").map_err(|e| failure(&path, &e))?;
        Err(Error::new(Stage::Config, "the stream broke").with_fix("try again"))
    })
    .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(error.to_string().contains("the stream broke"));
    assert!(list(dir.path()).unwrap().is_empty());
}

#[test]
fn read_optional_is_none_when_the_file_is_missing() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    // Act
    let value = read_optional(&dir.path().join("nothing")).unwrap();
    // Assert
    assert!(value.is_none());
}

#[test]
fn read_is_a_config_error_naming_the_path_when_the_file_is_missing() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nothing");
    // Act
    let error = read(&path).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(error.to_string().contains(&path.display().to_string()));
}

#[test]
fn list_is_sorted_and_empty_when_there_is_no_directory() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write_new_private(&dir.path().join("b"), b"").unwrap();
    write_new_private(&dir.path().join("a"), b"").unwrap();
    // Act
    let names: Vec<_> = list(dir.path()).unwrap();
    let missing = list(&dir.path().join("nothing")).unwrap();
    // Assert
    assert_eq!(names, vec![dir.path().join("a"), dir.path().join("b")]);
    assert!(missing.is_empty());
}

#[test]
fn remove_says_whether_there_was_a_file_when_called_twice() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("key");
    write_new_private(&path, b"x").unwrap();
    // Act
    let first = remove(&path).unwrap();
    let second = remove(&path).unwrap();
    // Assert
    assert!(first);
    assert!(!second);
}

#[test]
fn read_secret_holds_the_bytes_when_the_file_exists() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("key");
    write_new_private(&path, b"hunter2").unwrap();
    // Act
    let secret = read_secret(&path, 1024).unwrap();
    // Assert
    assert_eq!(secret.expose(), b"hunter2");
}

#[test]
fn read_secret_holds_every_byte_when_the_file_is_exactly_the_most_allowed() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("key");
    write_new_private(&path, b"1234").unwrap();
    // Act
    let secret = read_secret(&path, 4).unwrap();
    // Assert
    assert_eq!(secret.expose(), b"1234");
}

#[test]
fn read_secret_is_refused_when_the_file_is_one_byte_over_the_most_allowed() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("key");
    write_new_private(&path, b"12345").unwrap();
    // Act
    let error = read_secret(&path, 4).unwrap_err();
    // Assert
    let text = error.to_string();
    assert_eq!(error.exit_code(), 10);
    assert!(
        text.starts_with(&format!(
            "[config] {} is larger than 4 bytes — ",
            path.display()
        )),
        "{text}"
    );
    assert!(!text.contains("12345"));
}

#[test]
fn read_secret_file_holds_the_bytes_when_the_path_is_a_regular_file() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("token");
    write_new_private(&path, b"jwt").unwrap();
    // Act
    let secret = read_secret_file(&path, 1024).unwrap();
    // Assert
    assert_eq!(secret.expose(), b"jwt");
}

#[test]
fn read_secret_file_is_a_config_error_when_the_path_is_not_a_regular_file() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let mut paths = vec![dir.path().to_path_buf()];
    if cfg!(unix) {
        paths.push(PathBuf::from("/dev/null"));
    }
    // Act
    let errors: Vec<_> = paths
        .iter()
        .map(|path| read_secret_file(path, 1024).unwrap_err())
        .collect();
    // Assert
    for (path, error) in paths.iter().zip(&errors) {
        assert_eq!(
            error.to_string(),
            format!(
                "[config] {} is not a regular file — name a file, not a directory, a pipe or a device",
                path.display()
            )
        );
    }
}

#[test]
fn is_dir_is_true_only_for_a_directory_when_asked_about_a_directory_a_file_and_nothing() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file");
    write_new_private(&file, b"x").unwrap();
    // Act
    let answers = [
        is_dir(dir.path()),
        is_dir(&file),
        is_dir(&dir.path().join("absent")),
    ];
    // Assert
    assert_eq!(answers, [true, false, false]);
}

#[cfg(unix)]
#[test]
fn is_socket_is_true_only_for_a_socket_when_asked_about_a_socket_a_link_a_file_and_nothing() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("s.sock");
    let _listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let link = dir.path().join("link");
    symlink(&socket, &link).unwrap();
    let file = dir.path().join("file");
    write_new_private(&file, b"x").unwrap();
    // Act
    let answers = [
        is_socket(&socket),
        is_socket(&link),
        is_socket(&file),
        is_socket(&dir.path().join("absent")),
    ];
    // Assert
    assert_eq!(answers, [true, false, false, false]);
}

#[cfg(unix)]
#[test]
fn create_private_dir_makes_a_0700_directory_when_parents_are_missing() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a").join("b");
    // Act
    let result = create_private_dir(&path);
    // Assert
    assert!(result.is_ok());
    assert_eq!(mode_of(&path), 0o700);
}

#[test]
fn check_private_is_false_when_there_is_nothing_and_true_when_it_is_ours_alone() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("key");
    let user = current_user(dir.path());
    // Act
    let before = check_private(&path, user).unwrap();
    write_new_private(&path, b"x").unwrap();
    let after = check_private(&path, user).unwrap();
    // Assert
    assert!(!before);
    assert!(after);
}

#[cfg(unix)]
#[test]
fn check_private_is_a_config_error_and_repairs_nothing_when_others_can_read() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("key");
    write_new_private(&path, b"x").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
    let user = current_user(dir.path());
    // Act
    let error = check_private(&path, user).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(
        error
            .to_string()
            .contains("can be read or written by others")
    );
    assert!(
        error
            .to_string()
            .contains("chmod 700 a directory, 600 a file")
    );
    assert_eq!(mode_of(&path), 0o640);
}

#[cfg(unix)]
#[test]
fn check_private_is_a_config_error_when_the_path_is_a_symlink() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    let link = dir.path().join("link");
    write_new_private(&target, b"x").unwrap();
    symlink(&target, &link).unwrap();
    let user = current_user(dir.path());
    // Act
    let error = check_private(&link, user).unwrap_err();
    // Assert
    assert!(error.to_string().contains("is a symlink"));
}

#[cfg(unix)]
#[test]
fn check_private_is_a_config_error_when_the_file_belongs_to_another_user() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("key");
    write_new_private(&path, b"x").unwrap();
    let someone_else = current_user(dir.path()).wrapping_add(1);
    // Act
    let error = check_private(&path, someone_else).unwrap_err();
    // Assert
    assert!(error.to_string().contains("belongs to another user"));
}

#[test]
fn owner_and_mode_is_none_when_there_is_nothing() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    // Act
    let found = owner_and_mode(&dir.path().join("nothing")).unwrap();
    // Assert
    assert!(found.is_none());
}

#[test]
fn lock_exclusive_waits_for_the_other_holder_when_two_threads_lock() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.lock");
    let first = lock_exclusive(&path).unwrap();
    let released = Arc::new(AtomicBool::new(false));
    let (trying_tx, trying_rx) = mpsc::channel();
    let worker = {
        let path = path.clone();
        let released = Arc::clone(&released);
        thread::spawn(move || {
            trying_tx.send(()).unwrap();
            let second = lock_exclusive(&path).unwrap();
            let was_released = released.load(Ordering::SeqCst);
            drop(second);
            was_released
        })
    };
    // Act
    trying_rx.recv().unwrap();
    for _ in 0..1000 {
        thread::yield_now();
    }
    released.store(true, Ordering::SeqCst);
    drop(first);
    let second_got_it_after_release = worker.join().unwrap();
    // Assert
    assert!(second_got_it_after_release);
}

#[test]
fn lock_shared_is_granted_to_two_holders_when_neither_is_exclusive() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.lock");
    // Act
    let first = lock_shared(&path);
    let second = lock_shared(&path);
    // Assert
    assert!(first.is_ok());
    assert!(second.is_ok());
}

#[test]
fn lock_exclusive_creates_the_directory_when_it_is_missing() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing").join("state.lock");
    // Act
    let lock = lock_exclusive(&path);
    // Assert
    assert!(lock.is_ok());
    assert!(exists(&path));
}

#[cfg(unix)]
#[test]
fn lock_exclusive_makes_a_0600_file_when_it_creates_the_lock() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.lock");
    // Act
    let _lock = lock_exclusive(&path).unwrap();
    // Assert
    assert_eq!(mode_of(&path), 0o600);
}

/// The id of whoever owns what a test creates: the current user on Unix, anything elsewhere.
fn current_user(dir: &Path) -> u32 {
    owner_and_mode(dir).unwrap().map_or(0, |(uid, _)| uid)
}

#[test]
fn read_renders_a_fix_when_the_file_is_missing() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    // Act
    let text = read(&dir.path().join("nothing")).unwrap_err().to_string();
    // Assert
    assert!(text.starts_with("[config] "));
    assert!(text.contains(" — check the path exists"));
}

#[test]
fn write_new_with_removes_the_file_when_filling_it_fails() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("key");
    // Act
    let result = write_new_with(&path, |_| Err(io::Error::other("disk full")));
    // Assert
    assert!(result.is_err());
    assert!(!exists(&path));
    assert!(write_new_private(&path, b"retry").is_ok());
}

#[test]
fn write_new_with_keeps_the_existing_file_when_the_path_exists() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("key");
    write_new_private(&path, b"old").unwrap();
    // Act
    let result = write_new_with(&path, |_| Ok(()));
    // Assert
    assert!(result.is_err());
    assert_eq!(read(&path).unwrap(), b"old");
}

#[cfg(unix)]
#[test]
fn canonicalize_gives_the_target_when_the_path_is_a_symlink() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    write_new_private(&target, b"x").unwrap();
    let link = dir.path().join("link");
    symlink(&target, &link).unwrap();
    // Act
    let resolved = canonicalize(&link).unwrap();
    // Assert
    assert_eq!(resolved, std::fs::canonicalize(&target).unwrap());
}

#[test]
fn canonicalize_is_a_config_error_naming_the_path_when_it_does_not_exist() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("absent");
    // Act
    let error = canonicalize(&path).unwrap_err();
    // Assert
    let text = error.to_string();
    assert!(text.starts_with("[config] "), "{text}");
    assert!(text.contains(path.to_str().unwrap()), "{text}");
    assert!(text.contains(" — "), "{text}");
}

#[cfg(unix)]
#[test]
fn is_executable_file_is_true_only_when_a_regular_file_has_an_execute_bit() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let make = |name: &str, mode: u32| {
        let path = dir.path().join(name);
        write_new_private(&path, b"x").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        path
    };
    let runnable = make("runnable", 0o700);
    let plain = make("plain", 0o600);
    let link = dir.path().join("link");
    symlink(&runnable, &link).unwrap();
    let dangling = dir.path().join("dangling");
    symlink(dir.path().join("absent"), &dangling).unwrap();
    // Act
    let found = [
        is_executable_file(&runnable),
        is_executable_file(&plain),
        is_executable_file(&link),
        is_executable_file(&dangling),
        is_executable_file(dir.path()),
    ];
    // Assert
    assert_eq!(found, [true, false, true, false, false]);
}
