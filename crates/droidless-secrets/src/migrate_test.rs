use std::collections::BTreeMap;

use droidless_core::Secret;

use super::*;
use crate::{Adapter, EntryName, Kind, MemoryStore, Metadata, StoreStatus};

fn entry(name: &str) -> Entry {
    Entry {
        name: EntryName::parse(name).unwrap(),
        metadata: Metadata {
            kind: Kind::Generic,
            developer: None,
            created: 7,
            expires: Some(99),
            fields: BTreeMap::from([("note".to_owned(), name.to_owned())]),
        },
    }
}

fn filled(adapter: Adapter, names: &[&str]) -> MemoryStore {
    let store = MemoryStore::new(adapter);
    for name in names {
        let value = Secret::new(format!("value of {name}").into_bytes());
        store.put(&entry(name), &value).unwrap();
    }
    store
}

fn names(store: &dyn SecretStore) -> Vec<String> {
    let list = store.list().unwrap();
    list.iter().map(|e| e.name.as_str().to_owned()).collect()
}

fn texts(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

/// A store that refuses to put one named entry and otherwise behaves like a memory store.
#[derive(Debug)]
struct RefusesOne {
    inner: MemoryStore,
    refused: &'static str,
}

impl SecretStore for RefusesOne {
    fn adapter(&self) -> Adapter {
        self.inner.adapter()
    }
    fn get(&self, name: &EntryName) -> Result<Option<(Entry, Secret)>> {
        self.inner.get(name)
    }
    fn put(&self, entry: &Entry, secret: &Secret) -> Result<()> {
        if entry.name.as_str() == self.refused {
            return Err(Error::new(Stage::Config, "the target is full").with_fix("empty it"));
        }
        self.inner.put(entry, secret)
    }
    fn remove(&self, name: &EntryName) -> Result<bool> {
        self.inner.remove(name)
    }
    fn list(&self) -> Result<Vec<Entry>> {
        self.inner.list()
    }
    fn status(&self) -> Result<StoreStatus> {
        self.inner.status()
    }
    fn value_max(&self) -> usize {
        self.inner.value_max()
    }
}

#[test]
fn migrate_copies_verifies_then_removes_when_confirmed() {
    // Arrange
    let from = filled(Adapter::Keychain, &["A", "B@1"]);
    let to = MemoryStore::new(Adapter::Vault);
    let mut asked = Vec::new();
    let mut confirm = |copied: &[Entry]| {
        asked = copied.iter().map(|e| e.name.as_str().to_owned()).collect();
        Ok(true)
    };
    // Act
    let report = migrate(&from, &to, false, &mut confirm).unwrap();
    // Assert
    assert_eq!(
        report,
        MigrateReport {
            from: "keychain".to_owned(),
            to: "vault".to_owned(),
            copied: texts(&["A", "B@1"]),
            removed: texts(&["A", "B@1"]),
            kept: Vec::new(),
        }
    );
    assert_eq!(asked, texts(&["A", "B@1"]));
    assert!(names(&from).is_empty());
    let (found, secret) = to.get(&entry("B@1").name).unwrap().unwrap();
    assert_eq!(found, entry("B@1"));
    assert_eq!(secret.expose(), b"value of B@1");
}

#[test]
fn migrate_removes_nothing_when_a_copy_fails() {
    // Arrange
    let from = filled(Adapter::Keychain, &["A", "B", "C"]);
    let to = RefusesOne {
        inner: MemoryStore::new(Adapter::Vault),
        refused: "B",
    };
    let mut confirm = |_: &[Entry]| -> Result<bool> { panic!("nothing may be confirmed") };
    // Act
    let error = migrate(&from, &to, false, &mut confirm).unwrap_err();
    // Assert
    let text = error.to_string();
    assert_eq!(error.exit_code(), 10);
    assert!(text.contains("B"), "{text}");
    assert!(text.contains("the target is full"), "{text}");
    assert!(text.contains("vault"), "{text}");
    assert!(
        text.contains("droidless secrets rm NAME --store vault"),
        "{text}"
    );
    assert_eq!(names(&from), ["A", "B", "C"]);
    assert_eq!(names(&to), ["A"]);
}

#[test]
fn migrate_keeps_the_originals_when_removal_is_declined() {
    // Arrange
    let from = filled(Adapter::Keychain, &["A", "B"]);
    let to = MemoryStore::new(Adapter::Vault);
    let mut confirm = |_: &[Entry]| Ok(false);
    // Act
    let report = migrate(&from, &to, false, &mut confirm).unwrap();
    // Assert
    assert_eq!(report.copied, texts(&["A", "B"]));
    assert!(report.removed.is_empty());
    assert_eq!(report.kept, texts(&["A", "B"]));
    assert_eq!(names(&from), ["A", "B"]);
    assert_eq!(names(&to), ["A", "B"]);
}

#[test]
fn migrate_changes_nothing_when_it_is_a_dry_run() {
    // Arrange
    let from = filled(Adapter::Keychain, &["A", "B"]);
    let to = MemoryStore::new(Adapter::Vault);
    let mut confirm = |_: &[Entry]| -> Result<bool> { panic!("a dry run asks nothing") };
    // Act
    let report = migrate(&from, &to, true, &mut confirm).unwrap();
    // Assert
    assert!(report.copied.is_empty());
    assert!(report.removed.is_empty());
    assert_eq!(report.kept, texts(&["A", "B"]));
    assert_eq!(names(&from), ["A", "B"]);
    assert!(names(&to).is_empty());
}

/// A Keychain holding `A` and `B` of 5 bytes and `C` of 6, beside the Credential Manager that
/// holds 4 bytes at most.
fn over_the_targets_most() -> (MemoryStore, MemoryStore) {
    let from = MemoryStore::new(Adapter::Keychain);
    for (name, size) in [("A", 5), ("B", 5), ("C", 6)] {
        from.put(&entry(name), &Secret::new(vec![1; size])).unwrap();
    }
    let to = MemoryStore::holding_at_most(Adapter::CredentialManager, 5);
    (from, to)
}

const OVER_THE_MOST: &str = "[config] credential-manager holds a secret of at most 5 bytes: C is \
                             6 bytes — nothing was copied; set secrets.backend: vault in \
                             config.yml, as the vault holds up to 1 MiB, or remove C from keychain \
                             first";

#[test]
fn migrate_is_a_config_error_and_copies_nothing_when_an_entry_is_over_the_targets_most() {
    // Arrange
    let (from, to) = over_the_targets_most();
    let mut confirm = |_: &[Entry]| -> Result<bool> { panic!("nothing may be confirmed") };
    // Act
    let error = migrate(&from, &to, false, &mut confirm).unwrap_err();
    // Assert
    assert_eq!(error.to_string(), OVER_THE_MOST);
    assert!(names(&to).is_empty());
    assert_eq!(names(&from), ["A", "B", "C"]);
}

#[test]
fn migrate_is_a_config_error_when_a_dry_run_finds_an_entry_over_the_targets_most() {
    // Arrange
    let (from, to) = over_the_targets_most();
    let mut confirm = |_: &[Entry]| -> Result<bool> { panic!("a dry run asks nothing") };
    // Act
    let error = migrate(&from, &to, true, &mut confirm).unwrap_err();
    // Assert
    assert_eq!(error.to_string(), OVER_THE_MOST);
    assert!(names(&to).is_empty());
    assert_eq!(names(&from), ["A", "B", "C"]);
}

#[test]
fn migrate_is_a_config_error_when_the_target_has_the_name() {
    // Arrange
    let from = filled(Adapter::Keychain, &["A", "B", "C"]);
    let to = filled(Adapter::Vault, &["B", "C", "D"]);
    let mut confirm = |_: &[Entry]| -> Result<bool> { panic!("nothing may be confirmed") };
    // Act
    let dry = migrate(&from, &to, true, &mut confirm).unwrap_err();
    let wet = migrate(&from, &to, false, &mut confirm).unwrap_err();
    // Assert
    let want = "[config] vault already has B, C — remove each from vault with droidless secrets \
                rm NAME --store vault, then try again";
    assert_eq!(dry.to_string(), want);
    assert_eq!(wet.to_string(), want);
    assert_eq!(names(&to), ["B", "C", "D"]);
}

#[test]
fn migrate_stops_and_names_the_entry_when_the_copy_differs_from_the_original() {
    // Arrange
    #[derive(Debug)]
    struct Garbles(MemoryStore);
    impl SecretStore for Garbles {
        fn adapter(&self) -> Adapter {
            self.0.adapter()
        }
        fn get(&self, name: &EntryName) -> Result<Option<(Entry, Secret)>> {
            Ok(self
                .0
                .get(name)?
                .map(|(entry, _)| (entry, Secret::new(b"garbled".to_vec()))))
        }
        fn put(&self, entry: &Entry, secret: &Secret) -> Result<()> {
            self.0.put(entry, secret)
        }
        fn remove(&self, name: &EntryName) -> Result<bool> {
            self.0.remove(name)
        }
        fn list(&self) -> Result<Vec<Entry>> {
            self.0.list()
        }
        fn status(&self) -> Result<StoreStatus> {
            self.0.status()
        }
        fn value_max(&self) -> usize {
            self.0.value_max()
        }
    }
    let from = filled(Adapter::Keychain, &["A"]);
    let to = Garbles(MemoryStore::new(Adapter::Vault));
    let mut confirm = |_: &[Entry]| -> Result<bool> { panic!("nothing may be confirmed") };
    // Act
    let error = migrate(&from, &to, false, &mut confirm).unwrap_err();
    // Assert
    let text = error.to_string();
    assert!(text.contains("A"), "{text}");
    assert!(text.contains("differs"), "{text}");
    assert!(!text.contains("garbled"), "{text}");
    assert!(text.contains("the copies in vault (A)"), "{text}");
    assert!(!text.contains("nothing was copied"), "{text}");
    assert_eq!(names(&from), ["A"]);
    assert_eq!(names(&to.0), ["A"]);
}

#[test]
fn migrate_names_the_copy_it_left_when_the_read_back_fails() {
    // Arrange
    #[derive(Debug)]
    struct Unreadable(MemoryStore);
    impl SecretStore for Unreadable {
        fn adapter(&self) -> Adapter {
            self.0.adapter()
        }
        fn get(&self, _: &EntryName) -> Result<Option<(Entry, Secret)>> {
            Err(Error::new(Stage::Config, "the target went away").with_fix("wake it"))
        }
        fn put(&self, entry: &Entry, secret: &Secret) -> Result<()> {
            self.0.put(entry, secret)
        }
        fn remove(&self, name: &EntryName) -> Result<bool> {
            self.0.remove(name)
        }
        fn list(&self) -> Result<Vec<Entry>> {
            self.0.list()
        }
        fn status(&self) -> Result<StoreStatus> {
            self.0.status()
        }
        fn value_max(&self) -> usize {
            self.0.value_max()
        }
    }
    let from = filled(Adapter::Keychain, &["A", "B"]);
    let to = Unreadable(MemoryStore::new(Adapter::Vault));
    let mut confirm = |_: &[Entry]| -> Result<bool> { panic!("nothing may be confirmed") };
    // Act
    let error = migrate(&from, &to, false, &mut confirm).unwrap_err();
    // Assert
    let text = error.to_string();
    assert!(
        text.contains("could not copy A to vault: the target went away"),
        "{text}"
    );
    assert!(text.contains("the copies in vault (A)"), "{text}");
    assert!(!text.contains("nothing was copied"), "{text}");
    assert_eq!(names(&from), ["A", "B"]);
    assert_eq!(names(&to.0), ["A"]);
}

/// A source whose `remove` fails for one entry and reports "nothing removed" for another.
#[derive(Debug)]
struct FlakyRemoval {
    inner: MemoryStore,
    fails: &'static str,
    vanished: &'static str,
}

impl SecretStore for FlakyRemoval {
    fn adapter(&self) -> Adapter {
        self.inner.adapter()
    }
    fn get(&self, name: &EntryName) -> Result<Option<(Entry, Secret)>> {
        self.inner.get(name)
    }
    fn put(&self, entry: &Entry, secret: &Secret) -> Result<()> {
        self.inner.put(entry, secret)
    }
    fn remove(&self, name: &EntryName) -> Result<bool> {
        if name.as_str() == self.fails {
            return Err(Error::new(Stage::Config, "the keychain is locked").with_fix("unlock it"));
        }
        let removed = self.inner.remove(name)?;
        Ok(removed && name.as_str() != self.vanished)
    }
    fn list(&self) -> Result<Vec<Entry>> {
        self.inner.list()
    }
    fn status(&self) -> Result<StoreStatus> {
        self.inner.status()
    }
    fn value_max(&self) -> usize {
        self.inner.value_max()
    }
}

fn flaky(names: &[&str], fails: &'static str, vanished: &'static str) -> FlakyRemoval {
    let inner = filled(Adapter::Keychain, names);
    FlakyRemoval {
        inner,
        fails,
        vanished,
    }
}

#[test]
fn migrate_names_what_was_removed_and_what_is_left_when_a_removal_fails_part_way() {
    // Arrange
    let from = flaky(&["A", "B", "C"], "B", "");
    let to = MemoryStore::new(Adapter::Vault);
    let mut confirm = |_: &[Entry]| Ok(true);
    // Act
    let error = migrate(&from, &to, false, &mut confirm).unwrap_err();
    // Assert
    let text = error.to_string();
    assert!(
        text.starts_with("[config] could not remove B from keychain"),
        "{text}"
    );
    assert!(text.contains("already removed: A"), "{text}");
    assert!(text.contains("still in keychain: B, C"), "{text}");
    assert!(
        text.contains("droidless secrets rm NAME --store keychain"),
        "{text}"
    );
    assert_eq!(names(&from), ["B", "C"]);
    assert_eq!(names(&to), ["A", "B", "C"]);
}

#[test]
fn migrate_does_not_count_an_entry_as_removed_when_remove_reports_nothing_removed() {
    // Arrange
    let from = flaky(&["A", "B"], "", "A");
    let to = MemoryStore::new(Adapter::Vault);
    let mut confirm = |_: &[Entry]| Ok(true);
    // Act
    let report = migrate(&from, &to, false, &mut confirm).unwrap();
    // Assert
    assert_eq!(report.removed, texts(&["B"]));
    assert_eq!(report.copied, texts(&["A", "B"]));
}
