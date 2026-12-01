use std::path::Path;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use droidless_testkit::SequenceRandom;

use super::*;

fn names(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect()
}

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn leftovers_lists_partial_and_old_siblings_when_named_with_eight_hex_digits() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    for name in [
        "play",
        "play.0a0b0c0d.partial",
        "play.0a0b0c0d.old",
        "play.0a0b0c.partial",
        "play.0a0b0c0d.bak",
        "play.notes",
        "other.0a0b0c0d.partial",
    ] {
        std::fs::create_dir(dir.path().join(name)).unwrap();
    }
    // Act
    let found = leftovers(&root).unwrap();
    // Assert
    assert_eq!(
        names(&found),
        vec!["play.0a0b0c0d.old", "play.0a0b0c0d.partial"]
    );
}

#[test]
fn swap_in_renames_the_partial_when_root_is_absent() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    let partial = dir.path().join("play.00010203.partial");
    put(&partial.join("title.txt"), b"new");
    // Act
    swap_in(&root, &partial, &SequenceRandom::new()).unwrap();
    // Assert
    assert_eq!(std::fs::read(root.join("title.txt")).unwrap(), b"new");
    assert!(!partial.exists());
}

#[test]
fn swap_in_replaces_root_and_removes_the_old_tree_when_both_renames_succeed() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    let partial = dir.path().join("play.0a0b0c0d.partial");
    put(&root.join("old.txt"), b"old");
    put(&partial.join("new.txt"), b"new");
    // Act
    swap_in(&root, &partial, &SequenceRandom::new()).unwrap();
    // Assert
    assert_eq!(std::fs::read(root.join("new.txt")).unwrap(), b"new");
    assert!(!root.join("old.txt").exists());
    let mut left: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, vec!["play"]);
}

#[cfg(unix)]
#[test]
fn swap_in_puts_the_old_tree_back_when_the_second_rename_fails() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("play");
    let partial = dir.path().join("play.0a0b0c0d.partial");
    put(&root.join("old.txt"), b"old");
    // Act
    let error = swap_in(&root, &partial, &SequenceRandom::new()).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(std::fs::read(root.join("old.txt")).unwrap(), b"old");
    let mut left: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, vec!["play"]);
}

#[test]
fn not_read_names_the_stem_path_when_the_image_is_a_single_one() {
    // Arrange
    let dir = "listings/de-DE";
    // Act
    let warning = not_read(dir, ImageKind::Icon, 1);
    // Assert
    assert_eq!(
        warning,
        "Play sent an image for play/listings/de-DE/icon (position 1) in a format droidless does not read; it was not pulled"
    );
}

#[cfg(unix)]
#[test]
fn swap_in_says_root_holds_the_listing_when_the_old_tree_cannot_be_removed() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    if crate::fixture_test::runs_as_root(dir.path()) {
        return;
    }
    let root = dir.path().join("play");
    let partial = dir.path().join("play.0a0b0c0d.partial");
    put(&root.join("locked/old.txt"), b"old");
    put(&partial.join("new.txt"), b"new");
    let locked = root.join("locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o500)).unwrap();
    // Act
    let result = swap_in(&root, &partial, &SequenceRandom::new());
    // Assert
    let old = dir.path().join("play.00010203.old");
    std::fs::set_permissions(old.join("locked"), std::fs::Permissions::from_mode(0o700)).unwrap();
    let error = result.unwrap_err();
    assert_eq!(std::fs::read(root.join("new.txt")).unwrap(), b"new");
    assert!(
        error.cause().contains("now holds Play's listing"),
        "{error}"
    );
    assert!(error.cause().contains("play.00010203.old"), "{error}");
    assert!(error.fix().unwrap().contains("delete"), "{error}");
    assert_eq!(error.to_string().matches(" — ").count(), 1);
}

#[test]
fn listing_in_old_names_where_the_listing_is_when_the_undo_failed() {
    // Arrange
    let root = Path::new("play");
    let old = Path::new("play.0a0b0c0d.old");
    let renamed = Error::new(Stage::Config, "play.0a0b0c0d.partial is missing");
    // Act
    let error = listing_in_old(root, old, &renamed);
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(error.cause().contains("play.0a0b0c0d.partial is missing"));
    assert!(
        error
            .cause()
            .contains("your listing is in play.0a0b0c0d.old")
    );
    assert_eq!(error.fix(), Some("rename play.0a0b0c0d.old back to play"));
    assert_eq!(error.to_string().matches(" — ").count(), 1);
}
