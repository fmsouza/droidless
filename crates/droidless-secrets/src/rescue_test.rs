use std::collections::BTreeMap;

use droidless_core::{Random, fs};
use tempfile::TempDir;

use super::*;
use crate::{Adapter, Kind, MemoryStore, Metadata};

#[derive(Debug)]
struct FixedRandom;

impl Random for FixedRandom {
    fn fill(&self, bytes: &mut [u8]) -> Result<()> {
        bytes.copy_from_slice(&[0xab, 0xcd, 0x01, 0x23][..bytes.len()]);
        Ok(())
    }
}

fn entry() -> Entry {
    Entry {
        name: crate::EntryName::parse("DROIDLESS_SERVICE_ACCOUNT@1").unwrap(),
        metadata: Metadata {
            kind: Kind::ServiceAccount,
            developer: Some("1".to_owned()),
            created: 1,
            expires: None,
            fields: BTreeMap::new(),
        },
    }
}

fn dirs(root: &TempDir, runtime: bool) -> Dirs {
    Dirs {
        config: root.path().join("config"),
        data: root.path().join("data"),
        state: root.path().join("state"),
        runtime: runtime.then(|| root.path().join("run")),
    }
}

fn failing_store() -> MemoryStore {
    let store = MemoryStore::new(Adapter::Vault);
    store.fail_puts(true);
    store
}

#[test]
fn store_or_rescue_saves_the_secret_to_a_private_file_and_names_it_when_the_store_fails() {
    // Arrange
    let root = TempDir::new().unwrap();
    let dirs = dirs(&root, true);
    fs::create_private_dir(dirs.runtime.as_ref().unwrap()).unwrap();
    let secret = Secret::new(b"s3cret-value".to_vec());
    let path = dirs
        .runtime
        .as_ref()
        .unwrap()
        .join("droidless-rescued-DROIDLESS_SERVICE_ACCOUNT@1-abcd0123");
    // Act
    let error =
        store_or_rescue(&failing_store(), &entry(), &secret, &dirs, &FixedRandom).unwrap_err();
    // Assert
    let text = error.to_string();
    assert_eq!(error.exit_code(), 10);
    assert_eq!(fs::read(&path).unwrap(), b"s3cret-value");
    #[cfg(unix)]
    assert_eq!(fs::owner_and_mode(&path).unwrap().unwrap().1, 0o600);
    let last = if cfg!(windows) {
        ""
    } else {
        " before you log out or restart: that directory is emptied then"
    };
    assert_eq!(
        text,
        format!(
            "[config] the memory store refuses to put; the secret was saved to {p} — run \
             droidless secrets import DROIDLESS_SERVICE_ACCOUNT@1 --file {p} --kind service-account{last}",
            p = path.display()
        )
    );
    assert!(!text.contains("s3cret-value"));
    assert!(!text.contains("turn fail_puts off"));
}

#[cfg(not(windows))]
#[test]
fn rescue_says_the_file_will_not_last_when_it_is_in_the_runtime_directory() {
    // Arrange
    let root = TempDir::new().unwrap();
    let dirs = dirs(&root, true);
    fs::create_private_dir(dirs.runtime.as_ref().unwrap()).unwrap();
    let secret = Secret::new(b"v".to_vec());
    // Act
    let error =
        store_or_rescue(&failing_store(), &entry(), &secret, &dirs, &FixedRandom).unwrap_err();
    // Assert
    let text = error.to_string();
    assert!(text.contains("before you log out or restart"), "{text}");
    assert!(text.contains("that directory is emptied then"), "{text}");
}

#[test]
fn rescue_says_nothing_of_logging_out_when_the_file_is_under_the_data_directory() {
    // Arrange
    let root = TempDir::new().unwrap();
    let dirs = dirs(&root, false);
    let secret = Secret::new(b"v".to_vec());
    // Act
    let error =
        store_or_rescue(&failing_store(), &entry(), &secret, &dirs, &FixedRandom).unwrap_err();
    // Assert
    let text = error.to_string();
    assert!(!text.contains("log out"), "{text}");
    assert!(text.ends_with("--kind service-account"), "{text}");
}

#[test]
fn store_or_rescue_writes_to_a_private_rescued_directory_when_there_is_no_runtime_directory() {
    // Arrange
    let root = TempDir::new().unwrap();
    let dirs = dirs(&root, false);
    let secret = Secret::new(b"v".to_vec());
    let rescued = dirs.data.join("rescued");
    // Act
    let error =
        store_or_rescue(&failing_store(), &entry(), &secret, &dirs, &FixedRandom).unwrap_err();
    // Assert
    let path = rescued.join("droidless-rescued-DROIDLESS_SERVICE_ACCOUNT@1-abcd0123");
    assert_eq!(fs::read(&path).unwrap(), b"v");
    assert!(error.to_string().contains(&path.display().to_string()));
    #[cfg(unix)]
    assert_eq!(fs::owner_and_mode(&rescued).unwrap().unwrap().1, 0o700);
}

#[test]
fn store_or_rescue_writes_under_the_data_directory_when_the_runtime_directory_is_missing() {
    // Arrange
    let root = TempDir::new().unwrap();
    let dirs = dirs(&root, true);
    let secret = Secret::new(b"v".to_vec());
    let path = dirs
        .data
        .join("rescued")
        .join("droidless-rescued-DROIDLESS_SERVICE_ACCOUNT@1-abcd0123");
    // Act
    let error =
        store_or_rescue(&failing_store(), &entry(), &secret, &dirs, &FixedRandom).unwrap_err();
    // Assert
    assert_eq!(fs::read(&path).unwrap(), b"v");
    assert!(error.to_string().contains(&path.display().to_string()));
    assert!(!fs::exists(dirs.runtime.as_ref().unwrap()));
}

#[test]
fn store_or_rescue_says_the_secret_is_lost_when_no_directory_can_be_made() {
    // Arrange
    let root = TempDir::new().unwrap();
    let blocker = root.path().join("blocker");
    fs::write_new_private(&blocker, b"a file, not a directory").unwrap();
    let dirs = Dirs {
        config: root.path().join("config"),
        data: blocker.join("data"),
        state: root.path().join("state"),
        runtime: Some(root.path().join("run")),
    };
    let secret = Secret::new(b"s3cret-value".to_vec());
    // Act
    let error =
        store_or_rescue(&failing_store(), &entry(), &secret, &dirs, &FixedRandom).unwrap_err();
    // Assert
    let text = error.to_string();
    assert_eq!(error.exit_code(), 10);
    assert!(
        text.starts_with(
            "[config] the memory store refuses to put; the secret could not be saved anywhere and is lost"
        ),
        "{text}"
    );
    assert!(text.ends_with(" — create a new one"), "{text}");
    assert!(!text.contains("s3cret-value"));
}

/// A directory that can be written and entered but not read: a file is made in it, then the
/// directory cannot be opened to be synced. Root ignores the mode, so the test says nothing there.
#[cfg(unix)]
#[test]
fn store_or_rescue_names_the_file_when_only_its_directory_could_not_be_synced() {
    // Arrange
    use std::os::unix::fs::PermissionsExt as _;
    let root = TempDir::new().unwrap();
    if fs::owner_and_mode(root.path()).unwrap().unwrap().0 == 0 {
        return;
    }
    let dirs = dirs(&root, true);
    let runtime = dirs.runtime.clone().unwrap();
    fs::create_private_dir(&runtime).unwrap();
    std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o300)).unwrap();
    let secret = Secret::new(b"s3cret-value".to_vec());
    let path = runtime.join("droidless-rescued-DROIDLESS_SERVICE_ACCOUNT@1-abcd0123");
    // Act
    let error =
        store_or_rescue(&failing_store(), &entry(), &secret, &dirs, &FixedRandom).unwrap_err();
    std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700)).unwrap();
    // Assert
    let text = error.to_string();
    assert_eq!(fs::read(&path).unwrap(), b"s3cret-value");
    assert!(
        text.contains(&format!("the secret was saved to {}", path.display())),
        "{text}"
    );
    assert!(!text.contains("is lost"), "{text}");
    assert!(!text.contains("s3cret-value"));
}

#[test]
fn store_or_rescue_writes_nothing_when_the_store_accepts_the_secret() {
    // Arrange
    let root = TempDir::new().unwrap();
    let dirs = dirs(&root, false);
    let store = MemoryStore::new(Adapter::Vault);
    let secret = Secret::new(b"v".to_vec());
    // Act
    store_or_rescue(&store, &entry(), &secret, &dirs, &FixedRandom).unwrap();
    // Assert
    assert_eq!(store.list().unwrap(), vec![entry()]);
    assert!(!fs::exists(&dirs.data.join("rescued")));
}
