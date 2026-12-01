use std::path::Path;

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
