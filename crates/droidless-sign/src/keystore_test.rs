use std::path::PathBuf;

use droidless_core::{Command, Dirs, Env, ProcessRunner, Secret, Streams, SystemProcessRunner, fs};
use droidless_testkit::SequenceRandom;

use super::*;

fn dirs(root: &Path, runtime: Option<PathBuf>) -> Dirs {
    Dirs {
        config: root.join("config"),
        data: root.join("data"),
        state: root.join("state"),
        cache: root.join("cache"),
        runtime,
    }
}

/// The pid of a process that has ended and been reaped.
fn dead_pid() -> u32 {
    let runner = SystemProcessRunner::new(Env::from_process());
    let program = Env::current_program().unwrap();
    let command = Command::new(program.to_string_lossy().into_owned())
        .arg("--list")
        .streams(Streams::Null);
    let mut child = runner.spawn(&command).unwrap();
    let pid = child.id();
    assert_eq!(child.wait().unwrap(), 0);
    pid
}

#[cfg(unix)]
#[test]
fn write_keystore_makes_a_0600_file_that_is_gone_when_the_guard_drops() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let bytes = Secret::new(b"keystore bytes".to_vec());
    // Act
    let keystore = write_keystore(dir.path(), &bytes, &SequenceRandom::new()).unwrap();
    let path = keystore.path().to_path_buf();
    let mode = fs::owner_and_mode(&path).unwrap().map(|(_, mode)| mode);
    let held = std::fs::read(&path).unwrap();
    drop(keystore);
    // Assert
    assert_eq!(mode, Some(0o600));
    assert_eq!(held, b"keystore bytes");
    assert_eq!(
        path.file_name().unwrap().to_str().unwrap(),
        format!("droidless-sign-{}-0001020304050607.p12", std::process::id())
    );
    assert!(!fs::exists(&path), "{} is still there", path.display());
}

#[test]
fn reserve_keystore_creates_no_file_and_removes_the_one_a_tool_made_when_dropped() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    // Act
    let keystore = reserve_keystore(dir.path(), &SequenceRandom::new()).unwrap();
    let path = keystore.path().to_path_buf();
    let reserved_empty = !fs::exists(&path);
    std::fs::write(&path, b"what keytool wrote").unwrap();
    drop(keystore);
    // Assert
    assert!(reserved_empty, "the reserved name already had a file");
    assert_eq!(path.parent(), Some(dir.path()));
    assert!(!fs::exists(&path), "{} is still there", path.display());
}

#[test]
fn write_keystore_refuses_and_keeps_the_file_when_the_name_is_taken() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let taken = dir.path().join(format!(
        "droidless-sign-{}-0001020304050607.p12",
        std::process::id()
    ));
    std::fs::write(&taken, b"someone else's").unwrap();
    let bytes = Secret::new(b"keystore bytes".to_vec());
    // Act
    let result = write_keystore(dir.path(), &bytes, &SequenceRandom::new());
    // Assert
    let error = result.unwrap_err();
    assert_eq!(error.exit_code(), 14);
    assert!(error.to_string().contains("exists"), "{error}");
    assert_eq!(std::fs::read(&taken).unwrap(), b"someone else's");
}

#[test]
fn sweep_stale_removes_dead_pids_files_and_keeps_live_ones_when_both_are_present() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let dead = dir.path().join(format!(
        "droidless-sign-{}-00112233aabbccdd.p12",
        dead_pid()
    ));
    let live = dir.path().join(format!(
        "droidless-sign-{}-00112233aabbccdd.p12",
        std::process::id()
    ));
    let other = dir.path().join("droidless-sign-notes.txt");
    for path in [&dead, &live, &other] {
        std::fs::write(path, b"x").unwrap();
    }
    // Act
    let removed = sweep_stale(dir.path()).unwrap();
    // Assert
    assert_eq!(removed, 1);
    assert!(!fs::exists(&dead));
    assert!(fs::exists(&live));
    assert!(fs::exists(&other));
}

#[test]
fn sweep_stale_is_0_when_the_directory_does_not_exist() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    // Act
    let removed = sweep_stale(&dir.path().join("absent")).unwrap();
    // Assert
    assert_eq!(removed, 0);
}

#[test]
fn keystore_dir_is_a_private_sign_directory_in_state_when_there_is_no_runtime_directory() {
    // Arrange
    let root = tempfile::tempdir().unwrap();
    let dirs = dirs(root.path(), None);
    // Act
    let dir = keystore_dir(&dirs).unwrap();
    // Assert
    assert_eq!(dir, root.path().join("state").join("sign"));
    assert!(fs::is_dir(&dir));
    #[cfg(unix)]
    assert_eq!(
        fs::owner_and_mode(&dir).unwrap().map(|(_, mode)| mode),
        Some(0o700)
    );
}

#[cfg(unix)]
#[test]
fn keystore_dir_is_the_runtime_directory_when_it_is_private() {
    // Arrange
    let root = tempfile::tempdir().unwrap();
    let runtime = root.path().join("run");
    fs::create_private_dir(&runtime).unwrap();
    let dirs = dirs(root.path(), Some(runtime.clone()));
    // Act
    let dir = keystore_dir(&dirs).unwrap();
    // Assert
    assert_eq!(dir, runtime);
    assert!(!fs::exists(&root.path().join("state")));
}

#[cfg(unix)]
#[test]
fn keystore_dir_falls_back_to_state_when_the_runtime_directory_is_open_to_others() {
    // Arrange
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let runtime = root.path().join("run");
    std::fs::create_dir(&runtime).unwrap();
    std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o777)).unwrap();
    let dirs = dirs(root.path(), Some(runtime));
    // Act
    let dir = keystore_dir(&dirs).unwrap();
    // Assert
    assert_eq!(dir, root.path().join("state").join("sign"));
}

#[cfg(unix)]
#[test]
fn keystore_dir_is_exit_14_when_an_existing_state_sign_directory_is_open_to_others() {
    // Arrange
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let sign = root.path().join("state").join("sign");
    std::fs::create_dir_all(&sign).unwrap();
    std::fs::set_permissions(&sign, std::fs::Permissions::from_mode(0o755)).unwrap();
    let dirs = dirs(root.path(), None);
    // Act
    let error = keystore_dir(&dirs).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 14);
    assert_eq!(
        error.to_string(),
        format!(
            "[sign] the keystore directory {0} can be read or written by others — remove {0} so \
             droidless makes it again, or make it yours alone with chmod 700 {0}",
            sign.display()
        )
    );
    assert_eq!(
        fs::owner_and_mode(&sign).unwrap().map(|(_, mode)| mode),
        Some(0o755),
        "droidless changes nothing"
    );
}

#[cfg(unix)]
#[test]
fn keystore_dir_is_exit_14_when_the_state_sign_directory_is_a_symlink() {
    // Arrange
    let root = tempfile::tempdir().unwrap();
    let elsewhere = root.path().join("elsewhere");
    fs::create_private_dir(&elsewhere).unwrap();
    fs::create_private_dir(&root.path().join("state")).unwrap();
    let sign = root.path().join("state").join("sign");
    std::os::unix::fs::symlink(&elsewhere, &sign).unwrap();
    let dirs = dirs(root.path(), None);
    // Act
    let error = keystore_dir(&dirs).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 14);
    assert!(
        error.to_string().starts_with(&format!(
            "[sign] the keystore directory {} is a symlink — ",
            sign.display()
        )),
        "{error}"
    );
}
