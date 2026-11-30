//! The suite every `SecretStore` adapter must pass. It is test support: plain asserts, so it
//! allows the panicking lints that application code denies.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::thread;

use droidless_core::{OsRandom, Random, Secret};

use crate::{Entry, EntryName, Kind, Metadata, SecretStore};

const PREFIX: &str = "DROIDLESS_CONTRACT_";

fn fresh_name() -> EntryName {
    let mut bytes = [0u8; 8];
    OsRandom.fill(&mut bytes).unwrap();
    let mut hex = String::new();
    for byte in bytes {
        write!(hex, "{byte:02X}").unwrap();
    }
    EntryName::parse(&format!("{PREFIX}{hex}@1")).unwrap()
}

fn entry(name: &EntryName, created: u64) -> Entry {
    Entry {
        name: name.clone(),
        metadata: Metadata {
            kind: Kind::Generic,
            developer: Some("1".to_string()),
            created,
            expires: None,
            fields: BTreeMap::new(),
        },
    }
}

fn get_bytes(store: &dyn SecretStore, entry: &Entry) -> Vec<u8> {
    let (found, secret) = store.get(&entry.name).unwrap().unwrap();
    assert_eq!(&found, entry);
    secret.expose().to_vec()
}

fn assert_nothing_left(store: &dyn SecretStore) {
    let left: Vec<_> = store
        .list()
        .unwrap()
        .into_iter()
        .filter(|e| e.name.as_str().starts_with(PREFIX))
        .collect();
    assert!(left.is_empty(), "contract entries left behind: {left:?}");
}

/// Runs the whole contract against one store.
pub fn run(store: &dyn SecretStore) {
    // 1. An unknown name.
    let unknown = fresh_name();
    assert!(store.get(&unknown).unwrap().is_none());
    assert!(!store.remove(&unknown).unwrap());

    // 2. Round trips: one byte, every byte, a trailing blank line.
    let all_bytes: Vec<u8> = (0..65_536u32)
        .map(|i| u8::try_from(i % 256).unwrap())
        .collect();
    let values: [Vec<u8>; 3] = [vec![7], all_bytes, b"line\n\n".to_vec()];
    let mut made = Vec::new();
    for (i, value) in values.iter().enumerate() {
        let e = entry(&fresh_name(), 100 + i as u64);
        store.put(&e, &Secret::new(value.clone())).unwrap();
        assert_eq!(&get_bytes(store, &e), value);
        made.push(e);
    }

    // 3. Put replaces value and metadata, and the name is listed once.
    let mut replaced = made[0].clone();
    replaced.metadata.kind = Kind::Password;
    replaced.metadata.created = 999;
    replaced.metadata.expires = Some(1_000);
    store.put(&replaced, &Secret::new(vec![9, 9])).unwrap();
    assert_eq!(get_bytes(store, &replaced), vec![9, 9]);
    let once = store
        .list()
        .unwrap()
        .iter()
        .filter(|e| e.name == replaced.name)
        .count();
    assert_eq!(once, 1);
    made[0] = replaced;

    // 4. The list is sorted, holds what was put with equal metadata, and only droidless entries.
    let listed = store.list().unwrap();
    assert!(listed.windows(2).all(|pair| pair[0].name < pair[1].name));
    for e in &made {
        assert!(
            listed.contains(e),
            "{} missing from the list",
            e.name.as_str()
        );
    }
    assert!(
        listed
            .iter()
            .all(|e| EntryName::parse(e.name.as_str()).is_ok_and(|n| n == e.name))
    );

    // 5. Awkward metadata comes back equal.
    let mut awkward = entry(&fresh_name(), 5);
    awkward.metadata.expires = Some(2_000_000_000);
    awkward.metadata.fields = BTreeMap::from([
        ("a".to_string(), "say \"hi\"\nthen é".to_string()),
        ("b".to_string(), "plain".to_string()),
    ]);
    store.put(&awkward, &Secret::new(vec![1, 2, 3])).unwrap();
    assert_eq!(get_bytes(store, &awkward), vec![1, 2, 3]);
    made.push(awkward);

    // 6. Remove.
    for e in &made {
        assert!(store.remove(&e.name).unwrap());
        assert!(store.get(&e.name).unwrap().is_none());
        assert!(store.list().unwrap().iter().all(|l| l.name != e.name));
    }

    // 7. Status agrees with the list.
    let status = store.status().unwrap();
    assert_eq!(status.entries, store.list().unwrap().len());
    assert_eq!(status.adapter, store.adapter());

    assert_nothing_left(store);
}

/// Runs the concurrency contract against two handles on one store.
pub fn run_concurrent(a: &dyn SecretStore, b: &dyn SecretStore) {
    let mut made: Vec<(Entry, u8)> = Vec::new();
    for handle in 0..16u8 {
        for slot in 0..4u8 {
            made.push((
                entry(&fresh_name(), u64::from(handle) * 10 + u64::from(slot)),
                handle * 4 + slot,
            ));
        }
    }
    thread::scope(|scope| {
        for (index, chunk) in made.chunks(4).enumerate() {
            let store = if index < 8 { a } else { b };
            scope.spawn(move || {
                for (e, byte) in chunk {
                    store.put(e, &Secret::new(vec![*byte; 3])).unwrap();
                }
            });
        }
    });
    let listed = a.list().unwrap();
    for (e, byte) in &made {
        assert!(listed.contains(e), "{} missing", e.name.as_str());
        assert_eq!(get_bytes(a, e), vec![*byte; 3]);
    }
    for (e, _) in &made {
        assert!(a.remove(&e.name).unwrap());
    }
    assert_nothing_left(a);
}
