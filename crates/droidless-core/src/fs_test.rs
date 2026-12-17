use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;

use super::*;

#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};

#[cfg(windows)]
use crate::ProcessRunner as _;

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
fn write_new_with_refuses_and_leaves_the_file_when_it_exists() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("download.apk");
    write_new_private(&path, b"mine").unwrap();
    // Act
    let error = write_new_with(&path, &Counter::default(), &mut |out| {
        out.write_all(b"theirs").map_err(|e| failure(&path, &e))
    })
    .unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(
        error.to_string(),
        format!(
            "[config] {} exists \u{2014} choose another --out, or move it away",
            path.display()
        )
    );
    assert_eq!(read(&path).unwrap(), b"mine");
    assert_eq!(list(dir.path()).unwrap(), vec![path.clone()]);
}

#[test]
fn write_new_with_writes_the_file_when_absent() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("download.apk");
    // Act
    let result = write_new_with(&path, &Counter::default(), &mut |out| {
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
fn place_renames_when_the_file_system_cannot_link_and_the_target_is_absent() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let (temporary, path) = (dir.path().join("t.tmp"), dir.path().join("out"));
    std::fs::write(&temporary, b"new").unwrap();
    // Act
    let results = [io::ErrorKind::Unsupported, io::ErrorKind::PermissionDenied].map(|kind| {
        let result = place(&temporary, &path, &|_, _| Err(io::Error::from(kind)));
        let there = path.exists();
        let _ = std::fs::remove_file(&path);
        std::fs::write(&temporary, b"new").unwrap();
        (result.is_ok(), there)
    });
    // Assert
    assert_eq!(results, [(true, true), (true, true)]);
}

#[test]
fn place_refuses_and_keeps_the_file_when_the_file_system_cannot_link_and_it_exists() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let (temporary, path) = (dir.path().join("t.tmp"), dir.path().join("out"));
    std::fs::write(&temporary, b"new").unwrap();
    std::fs::write(&path, b"mine").unwrap();
    // Act
    let error = place(&temporary, &path, &|_, _| {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    })
    .unwrap_err();
    // Assert
    assert!(error.cause().ends_with("out exists"), "{error}");
    assert_eq!(read(&path).unwrap(), b"mine");
    assert_eq!(read(&temporary).unwrap(), b"new");
}

#[test]
fn place_returns_the_error_and_renames_nothing_when_the_link_fails_for_another_reason() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let (temporary, path) = (dir.path().join("t.tmp"), dir.path().join("out"));
    std::fs::write(&temporary, b"new").unwrap();
    // Act
    let error = place(&temporary, &path, &|_, _| {
        Err(io::Error::from(io::ErrorKind::StorageFull))
    })
    .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(!path.exists());
    assert_eq!(read(&temporary).unwrap(), b"new");
}

#[test]
fn write_new_with_leaves_no_file_when_the_fill_fails() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("download.apk");
    // Act
    let error = write_new_with(&path, &Counter::default(), &mut |_| {
        Err(Error::new(Stage::Config, "the stream broke").with_fix("try again"))
    })
    .unwrap_err();
    // Assert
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
fn is_symlink_is_true_only_for_links_when_asked_about_links_a_directory_and_nothing() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    create_dirs(&real).unwrap();
    let link = dir.path().join("link");
    symlink(&real, &link).unwrap();
    let dangling = dir.path().join("dangling");
    symlink(dir.path().join("absent"), &dangling).unwrap();
    // Act
    let answers = [
        is_symlink(&link),
        is_symlink(&dangling),
        is_symlink(&real),
        is_symlink(&dir.path().join("absent")),
    ];
    // Assert
    assert_eq!(answers, [true, true, false, false]);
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

#[cfg(unix)]
#[test]
fn ensure_private_dir_tightens_it_to_0700_when_it_already_exists_open_to_others() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profile");
    std::fs::create_dir(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    // Act
    let result = ensure_private_dir(&path);
    // Assert
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(mode_of(&path), 0o700);
}

#[cfg(unix)]
#[test]
fn ensure_private_dir_makes_a_0700_directory_when_it_is_missing() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a").join("profile");
    // Act
    let result = ensure_private_dir(&path);
    // Assert
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(mode_of(&path), 0o700);
}

#[cfg(unix)]
#[test]
fn ensure_private_dir_refuses_and_leaves_the_target_alone_when_the_path_is_a_symlink() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("elsewhere");
    std::fs::create_dir(&target).unwrap();
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
    let link = dir.path().join("profile");
    symlink(&target, &link).unwrap();
    // Act
    let error = ensure_private_dir(&link).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(error.cause().contains("is a symlink"), "{}", error.cause());
    assert_eq!(mode_of(&target), 0o755);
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
    let result = create_new_with(&path, private_options(), |_| {
        Err(io::Error::other("disk full"))
    });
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
    let result = create_new_with(&path, private_options(), |_| Ok(()));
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

#[test]
fn walk_lists_files_relative_and_sorted_when_dirs_nest() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    create_dirs(&dir.path().join("b")).unwrap();
    create_file(&dir.path().join("b").join("c.txt"), b"c").unwrap();
    create_file(&dir.path().join("a.txt"), b"a").unwrap();
    // Act
    let files = walk(dir.path()).unwrap();
    // Assert
    assert_eq!(files, [PathBuf::from("a.txt"), PathBuf::from("b/c.txt")]);
}

#[test]
fn walk_is_empty_when_the_directory_is_absent() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    // Act
    let files = walk(&dir.path().join("absent")).unwrap();
    // Assert
    assert!(files.is_empty());
}

#[cfg(unix)]
#[test]
fn walk_refuses_a_symlink_naming_it_when_one_is_inside() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    create_file(&dir.path().join("real.txt"), b"x").unwrap();
    symlink(dir.path().join("real.txt"), dir.path().join("link.txt")).unwrap();
    // Act
    let error = walk(dir.path()).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    let text = error.to_string();
    assert!(text.contains("link.txt is a symlink — replace it with the file itself"));
    assert!(text.contains("droidless does not follow links in play/"));
}

#[test]
fn create_file_refuses_an_existing_file_when_asked_to_create_it() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("title.txt");
    create_file(&path, b"first").unwrap();
    // Act
    let error = create_file(&path, b"second").unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(error.to_string().contains("exists — choose another path"));
    assert_eq!(read(&path).unwrap(), b"first");
}

#[test]
fn rename_refuses_when_the_target_exists() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("from");
    let to = dir.path().join("to");
    create_dirs(&from).unwrap();
    create_file(&to, b"keep").unwrap();
    // Act
    let error = rename(&from, &to).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(
        error
            .to_string()
            .contains("exists — move it away, then try again")
    );
    assert!(is_dir(&from));
    assert_eq!(read(&to).unwrap(), b"keep");
}

#[test]
fn rename_moves_a_directory_when_the_target_is_free() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("from");
    let to = dir.path().join("to");
    create_dirs(&from).unwrap();
    create_file(&from.join("a.txt"), b"a").unwrap();
    // Act
    let result = rename(&from, &to);
    // Assert
    assert!(result.is_ok());
    assert!(!exists(&from));
    assert_eq!(read(&to.join("a.txt")).unwrap(), b"a");
}

#[test]
fn rename_reports_the_target_exists_when_the_system_says_already_exists() {
    // Arrange
    let from = Path::new("from");
    let to = Path::new("play").join("listings");
    let answer = Err(io::Error::from(io::ErrorKind::AlreadyExists));
    // Act
    let error = renamed(answer, from, &to).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(
        error.to_string(),
        format!(
            "[config] {} exists — move it away, then try again",
            to.display()
        )
    );
}

#[cfg(windows)]
#[test]
fn rename_refuses_when_the_target_is_a_junction() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("from");
    let target = dir.path().join("target");
    let to = dir.path().join("to");
    create_dirs(&from).unwrap();
    create_dirs(&target).unwrap();
    let process = crate::Env::from_process();
    let parent = crate::Env::from_pairs(
        ["PATH", "SystemRoot"]
            .into_iter()
            .filter_map(|name| Some((name, process.get(name)?.to_owned()))),
    );
    let made = crate::SystemProcessRunner::new(parent)
        .run(
            &crate::Command::new("cmd")
                .arg("/c")
                .arg("mklink")
                .arg("/J")
                .arg(to.display().to_string())
                .arg(target.display().to_string()),
        )
        .unwrap();
    assert_eq!(made.status, 0, "{made:?}");
    // Act
    let error = rename(&from, &to).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(error.cause().contains(&to.display().to_string()), "{error}");
    assert!(is_dir(&from));
    assert!(is_dir(&target));
}

#[test]
fn remove_tree_is_false_when_the_directory_is_absent() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    // Act
    let removed = remove_tree(&dir.path().join("absent")).unwrap();
    // Assert
    assert!(!removed);
}

#[cfg(unix)]
#[test]
fn remove_tree_removes_the_link_not_its_target_when_a_symlink_is_inside() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside");
    create_dirs(&outside).unwrap();
    create_file(&outside.join("keep.txt"), b"keep").unwrap();
    let tree = dir.path().join("tree");
    create_dirs(&tree).unwrap();
    create_file(&tree.join("a.txt"), b"a").unwrap();
    symlink(&outside, tree.join("link")).unwrap();
    // Act
    let removed = remove_tree(&tree).unwrap();
    // Assert
    assert!(removed);
    assert!(!exists(&tree));
    assert_eq!(read(&outside.join("keep.txt")).unwrap(), b"keep");
}

#[cfg(unix)]
#[test]
fn walk_refuses_the_directory_when_it_is_a_symlink() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    create_dirs(&real).unwrap();
    create_file(&real.join("a.txt"), b"a").unwrap();
    let linked = dir.path().join("play");
    symlink(&real, &linked).unwrap();
    // Act
    let error = walk(&linked).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(
        error
            .to_string()
            .contains("play is a symlink — replace it with the file itself")
    );
}

#[cfg(unix)]
#[test]
fn create_file_refuses_a_dangling_symlink_when_one_is_at_the_path() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("title.txt");
    let target = dir.path().join("missing");
    symlink(&target, &path).unwrap();
    // Act
    let error = create_file(&path, b"x").unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(!exists(&target));
}

#[cfg(unix)]
#[test]
fn rename_refuses_when_the_target_is_a_symlink() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("from");
    let to = dir.path().join("to");
    create_dirs(&from).unwrap();
    symlink(dir.path().join("missing"), &to).unwrap();
    // Act
    let error = rename(&from, &to).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(
        error
            .to_string()
            .contains("exists — move it away, then try again")
    );
    assert!(is_dir(&from));
}

#[cfg(unix)]
#[test]
fn walk_refuses_a_symlink_to_a_directory_when_it_is_nested_two_levels_down() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside");
    create_dirs(&outside).unwrap();
    let tree = dir.path().join("tree");
    create_dirs(&tree.join("a").join("b")).unwrap();
    symlink(&outside, tree.join("a").join("b").join("link")).unwrap();
    // Act
    let error = walk(&tree).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(error.to_string().contains("link is a symlink"));
}

#[test]
fn copy_refuses_an_existing_target_when_copying() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("from");
    let to = dir.path().join("to");
    std::fs::write(&from, b"new").unwrap();
    std::fs::write(&to, b"old").unwrap();

    // Act
    let result = copy(&from, &to);

    // Assert
    assert!(result.is_err());
    assert_eq!(std::fs::read(&to).unwrap(), b"old");
}

#[test]
fn copy_writes_every_byte_when_the_target_is_new() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("from");
    let to = dir.path().join("to");
    let bytes = vec![9u8; 300_000];
    std::fs::write(&from, &bytes).unwrap();

    // Act
    let copied = copy(&from, &to).unwrap();

    // Assert
    assert_eq!(copied, 300_000);
    assert_eq!(std::fs::read(&to).unwrap(), bytes);
}

#[cfg(unix)]
#[test]
fn copy_refuses_a_symlink_target_when_one_dangles_there() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("from");
    let victim = dir.path().join("victim");
    let to = dir.path().join("to");
    std::fs::write(&from, b"new").unwrap();
    symlink(&victim, &to).unwrap();

    // Act
    let result = copy(&from, &to);

    // Assert
    assert!(result.is_err());
    assert!(!victim.exists());
}

#[cfg(unix)]
#[test]
fn copy_is_a_config_error_not_naming_play_when_the_source_is_a_symlink() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real.aab");
    std::fs::write(&real, b"bundle").unwrap();
    let from = dir.path().join("link.aab");
    symlink(&real, &from).unwrap();
    // Act
    let error = copy(&from, &dir.path().join("to")).unwrap_err();
    // Assert
    let shown = error.to_string();
    assert_eq!(error.stage(), Stage::Config);
    assert!(shown.contains("link.aab is a symlink — "), "{shown}");
    assert!(!shown.contains("play/"), "{shown}");
}

#[cfg(unix)]
#[test]
fn create_with_mode_makes_the_file_with_that_mode_when_the_umask_allows_it() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("run");

    // Act
    let mut file = create_with_mode(&path, 0o755).unwrap();
    file.write_all(b"x").unwrap();
    drop(file);

    // Assert
    assert_eq!(mode_of(&path), 0o755);
}

#[test]
fn create_with_mode_refuses_an_existing_path_when_creating() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("there");
    std::fs::write(&path, b"old").unwrap();

    // Act
    let result = create_with_mode(&path, 0o644);

    // Assert
    assert!(result.is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"old");
}

#[cfg(unix)]
#[test]
fn copy_with_mode_keeps_the_mode_given_when_copying() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("from");
    let to = dir.path().join("to");
    // 0o775 is one a usual umask (022) narrows, so the second copy shows the umask is undone.
    let shared = dir.path().join("shared");
    std::fs::write(&from, b"#!/bin/sh\n").unwrap();
    let mode_of = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o7777;

    // Act
    let copied = copy_with_mode(&from, &to, 0o755).unwrap();
    copy_with_mode(&from, &shared, 0o775).unwrap();

    // Assert
    assert_eq!(copied, 10);
    assert_eq!(std::fs::read(&to).unwrap(), b"#!/bin/sh\n");
    assert_eq!(mode_of(&to), 0o755);
    assert_eq!(mode_of(&shared), 0o775);
}
