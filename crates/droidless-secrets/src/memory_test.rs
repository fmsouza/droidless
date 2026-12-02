use super::*;
use crate::VALUE_MAX;
use crate::contract;
use crate::{Kind, Metadata};

fn entry(name: &str) -> Entry {
    Entry {
        name: EntryName::parse(name).unwrap(),
        metadata: Metadata {
            kind: Kind::Generic,
            developer: None,
            created: 1,
            expires: None,
            fields: BTreeMap::new(),
        },
    }
}

#[test]
fn contract_passes_when_run_against_the_memory_store() {
    // Arrange
    let store = MemoryStore::new(Adapter::Vault);
    // Act
    contract::run(&store);
    contract::run_concurrent(&store, &store);
    // Assert
    assert!(store.list().unwrap().is_empty());
}

#[test]
fn value_max_is_1_mib_when_the_store_keeps_the_default() {
    // Arrange
    let store = MemoryStore::new(Adapter::Vault);
    // Act
    let max = store.value_max();
    // Assert
    assert_eq!(max, VALUE_MAX);
}

#[test]
fn value_max_is_the_given_most_when_the_store_is_made_to_hold_less() {
    // Arrange
    let store = MemoryStore::holding_at_most(Adapter::CredentialManager, 4);
    // Act
    let max = store.value_max();
    let refused = store
        .put(&entry("A"), &Secret::new(vec![1; 5]))
        .unwrap_err();
    // Assert
    assert_eq!(max, 4);
    assert_eq!(refused.stage(), Stage::Config);
    assert!(store.list().unwrap().is_empty());
}

#[test]
fn put_fails_with_a_config_error_when_puts_are_made_to_fail() {
    // Arrange
    let store = MemoryStore::new(Adapter::Vault);
    store.fail_puts(true);
    // Act
    let error = store.put(&entry("A"), &Secret::new(vec![1])).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(store.list().unwrap().is_empty());
}

#[test]
fn every_call_fails_when_the_store_does_not_answer() {
    // Arrange
    let store = MemoryStore::new(Adapter::Keychain);
    store.answer(false);
    // Act
    let status = store.status().unwrap();
    let list = store.list();
    // Assert
    assert!(!status.available);
    assert!(list.is_err());
    assert!(store.get(&entry("A").name).is_err());
    assert!(store.remove(&entry("A").name).is_err());
}

#[test]
fn put_is_refused_when_the_value_is_empty_or_over_a_mebibyte() {
    // Arrange
    let store = MemoryStore::new(Adapter::Vault);
    // Act
    let empty = store.put(&entry("A"), &Secret::new(vec![]));
    let huge = store.put(&entry("A"), &Secret::new(vec![0; 1024 * 1024 + 1]));
    let biggest = store.put(&entry("A"), &Secret::new(vec![0; 1024 * 1024]));
    // Assert
    assert_eq!(empty.unwrap_err().stage(), Stage::Config);
    assert_eq!(huge.unwrap_err().stage(), Stage::Config);
    assert!(biggest.is_ok());
    assert_eq!(store.list().unwrap().len(), 1);
}

#[test]
fn contract_passes_when_run_and_run_concurrent_share_one_store_at_once() {
    // Arrange
    let store = MemoryStore::new(Adapter::Vault);
    // Act
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| contract::run(&store));
            scope.spawn(|| contract::run_concurrent(&store, &store));
        }
    });
    // Assert
    assert!(store.list().unwrap().is_empty());
}

#[test]
fn probe_is_a_config_error_naming_the_adapter_when_the_store_does_not_answer() {
    // Arrange
    let store = MemoryStore::new(Adapter::Keychain);
    let answered = store.probe();
    store.answer(false);
    // Act
    let silent = store.probe();
    // Assert
    assert!(answered.is_ok());
    let error = silent.unwrap_err();
    assert_eq!(error.stage(), Stage::Config);
    assert_eq!(error.cause(), "the keychain store does not answer");
}

#[test]
fn remove_fails_with_a_config_error_and_keeps_the_entry_when_removes_are_made_to_fail() {
    // Arrange
    let store = MemoryStore::new(Adapter::Vault);
    store.put(&entry("A"), &Secret::new(vec![1])).unwrap();
    store.fail_removes(true);
    // Act
    let error = store.remove(&EntryName::parse("A").unwrap()).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert_eq!(store.list().unwrap().len(), 1);
}

#[test]
fn gets_counts_the_values_read_when_get_finds_them() {
    // Arrange
    let store = MemoryStore::new(Adapter::Vault);
    store.put(&entry("A"), &Secret::new(vec![1])).unwrap();
    let before = store.gets();
    // Act
    store.get(&EntryName::parse("A").unwrap()).unwrap();
    store.get(&EntryName::parse("B").unwrap()).unwrap();
    store.list().unwrap();
    // Assert
    assert_eq!(before, 0);
    assert_eq!(store.gets(), 1);
}
