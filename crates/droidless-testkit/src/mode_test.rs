use std::os::unix::fs::PermissionsExt;
use std::panic::{AssertUnwindSafe, catch_unwind};

use super::*;

fn mode_of(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

#[test]
fn mode_guard_restores_the_mode_when_the_test_panics() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    // Act
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let _guard = ModeGuard::set(dir.path(), 0o500);
        panic!("the test failed while the directory was locked");
    }));
    // Assert
    assert!(outcome.is_err());
    assert_eq!(mode_of(dir.path()), 0o700);
}

#[test]
fn mode_guard_sets_the_mode_while_it_lives_when_asked() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    // Act
    let guard = ModeGuard::set(dir.path(), 0o500);
    let locked = mode_of(dir.path());
    drop(guard);
    // Assert
    assert_eq!(locked, 0o500);
    assert_eq!(mode_of(dir.path()), 0o700);
}

#[test]
fn mode_guard_restores_the_new_path_when_the_directory_was_moved() {
    // Arrange
    // The parent moves, as in pull's swap: macOS refuses to rename a directory its owner
    // cannot write, because the rename rewrites the directory's `..` entry.
    let root = tempfile::tempdir().unwrap();
    let before = root.path().join("a").join("locked");
    let after = root.path().join("b").join("locked");
    std::fs::create_dir_all(&before).unwrap();
    let original = mode_of(&before);
    let mut guard = ModeGuard::set(&before, 0o500);
    std::fs::rename(root.path().join("a"), root.path().join("b")).unwrap();
    // Act
    guard.moved_to(&after);
    drop(guard);
    // Assert
    assert_eq!(mode_of(&after), original);
}
