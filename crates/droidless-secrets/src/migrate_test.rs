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
    assert!(text.contains("droidless secrets rm"), "{text}");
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
    let want = "[config] vault already has B, C — remove them there first";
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
    assert_eq!(names(&from), ["A"]);
}
