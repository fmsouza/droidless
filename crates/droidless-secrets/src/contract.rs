//! The suite every `SecretStore` adapter must pass. It is test support: plain asserts, so it
//! allows the panicking lints that application code denies.
//!
//! Each function removes everything it made, even when an assert fails, and looks only at the
//! names it made, so `run` and `run_concurrent` may share one store at the same time. That no
//! foreign item (another program's) is ever listed is each adapter's own test: it seeds one.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::Barrier;
use std::thread;

use droidless_core::{OsRandom, Random, Secret, Stage};

use crate::{Entry, EntryName, Kind, Metadata, SecretStore};

const PREFIX: &str = "DROIDLESS_CONTRACT_";
const MIB: usize = 1024 * 1024;

fn fresh_name() -> EntryName {
    let mut bytes = [0u8; 8];
    OsRandom.fill(&mut bytes).unwrap();
    let mut hex = String::new();
    for byte in bytes {
        write!(hex, "{byte:02X}").unwrap();
    }
    EntryName::parse(&format!("{PREFIX}{hex}@1")).unwrap()
}

/// Remembers every name a run made and removes them all when dropped, failed assert or not.
struct Cleanup<'a> {
    store: &'a dyn SecretStore,
    names: Vec<EntryName>,
}

impl<'a> Cleanup<'a> {
    fn new(store: &'a dyn SecretStore) -> Self {
        Self {
            store,
            names: Vec::new(),
        }
    }

    /// A new name, registered before anything is put under it.
    fn name(&mut self) -> EntryName {
        let name = fresh_name();
        self.names.push(name.clone());
        name
    }

    fn assert_none_left(&self) {
        let listed = self.store.list().unwrap();
        let left: Vec<_> = listed
            .iter()
            .filter(|e| self.names.contains(&e.name))
            .collect();
        assert!(left.is_empty(), "contract entries left behind: {left:?}");
    }
}

impl Drop for Cleanup<'_> {
    fn drop(&mut self) {
        for name in &self.names {
            let _ = self.store.remove(name);
        }
    }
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

fn same_bytes(found: &[u8], wanted: &[u8]) {
    assert!(
        found == wanted,
        "the value differs: {} bytes found, {} wanted",
        found.len(),
        wanted.len()
    );
}

fn assert_same_entry(found: &Entry, wanted: &Entry) {
    assert_eq!(found, wanted);
    assert_eq!(found.metadata.describe(), wanted.metadata.describe());
}

fn get_bytes(store: &dyn SecretStore, wanted: &Entry) -> Vec<u8> {
    let (found, secret) = store.get(&wanted.name).unwrap().unwrap();
    assert_same_entry(&found, wanted);
    secret.expose().to_vec()
}

fn listed(store: &dyn SecretStore, name: &EntryName) -> Vec<Entry> {
    let all = store.list().unwrap();
    all.into_iter().filter(|e| &e.name == name).collect()
}

/// Runs the whole contract against one store.
pub fn run(store: &dyn SecretStore) {
    let mut cleanup = Cleanup::new(store);

    // 1. An unknown name.
    let unknown = cleanup.name();
    assert!(store.get(&unknown).unwrap().is_none());
    assert!(!store.remove(&unknown).unwrap());

    // 2. Round trips: one byte, every byte, a trailing blank line.
    let all_bytes: Vec<u8> = (0..65_536u32)
        .map(|i| u8::try_from(i % 256).unwrap())
        .collect();
    let values: [Vec<u8>; 3] = [vec![7], all_bytes, b"line\n\n".to_vec()];
    let mut made = Vec::new();
    for (i, value) in values.iter().enumerate() {
        let e = entry(&cleanup.name(), 100 + i as u64);
        store.put(&e, &Secret::new(value.clone())).unwrap();
        same_bytes(&get_bytes(store, &e), value);
        made.push(e);
    }

    // 3. Put replaces value and metadata, and the name is listed once.
    let mut replaced = made[0].clone();
    replaced.metadata.kind = Kind::Password;
    replaced.metadata.created = 999;
    replaced.metadata.expires = Some(1_000);
    store.put(&replaced, &Secret::new(vec![9, 9])).unwrap();
    same_bytes(&get_bytes(store, &replaced), &[9, 9]);
    assert_eq!(listed(store, &replaced.name).len(), 1);
    // The same bytes under other metadata replace the metadata alone.
    replaced.metadata.developer = None;
    replaced.metadata.fields = BTreeMap::from([("only".to_string(), "meta".to_string())]);
    store.put(&replaced, &Secret::new(vec![9, 9])).unwrap();
    same_bytes(&get_bytes(store, &replaced), &[9, 9]);
    assert_eq!(listed(store, &replaced.name).len(), 1);
    made[0] = replaced;

    // 4. The list is sorted and holds what was put with equal metadata.
    let all = store.list().unwrap();
    assert!(all.windows(2).all(|pair| pair[0].name < pair[1].name));
    for e in &made {
        let found = all.iter().find(|l| l.name == e.name);
        assert_same_entry(found.unwrap(), e);
    }

    // 5. Awkward metadata comes back equal, byte for byte through `describe`.
    let mut awkward = entry(&cleanup.name(), 5);
    awkward.metadata.expires = Some(2_000_000_000);
    awkward.metadata.fields = BTreeMap::from([
        ("a".to_string(), "say \"hi\"\nthen é".to_string()),
        ("b".to_string(), "plain".to_string()),
    ]);
    store.put(&awkward, &Secret::new(vec![1, 2, 3])).unwrap();
    same_bytes(&get_bytes(store, &awkward), &[1, 2, 3]);
    assert_same_entry(listed(store, &awkward.name).first().unwrap(), &awkward);
    made.push(awkward);

    // 6. Remove.
    for e in &made {
        assert!(store.remove(&e.name).unwrap());
        assert!(!store.remove(&e.name).unwrap());
        assert!(store.get(&e.name).unwrap().is_none());
        assert!(listed(store, &e.name).is_empty());
    }

    // 7. Status agrees with the list. Other programs may write too, so only what this run holds
    // is compared: it holds one entry now, and both must count it.
    let held = entry(&cleanup.name(), 7);
    store.put(&held, &Secret::new(vec![7])).unwrap();
    let status = store.status().unwrap();
    assert!(status.entries >= 1);
    assert!(!store.list().unwrap().is_empty());
    assert_eq!(status.adapter, store.adapter());
    assert!(store.remove(&held.name).unwrap());

    // Sizes: the store's most (1 MiB unless it holds less) is kept whole; empty and one byte
    // more are refused and leave nothing.
    let max = store.value_max();
    assert!(max <= MIB);
    let big = entry(&cleanup.name(), 8);
    let big_bytes: Vec<u8> = (0..max).map(|i| u8::try_from(i % 251).unwrap()).collect();
    store.put(&big, &Secret::new(big_bytes.clone())).unwrap();
    same_bytes(&get_bytes(store, &big), &big_bytes);
    for refused in [Vec::new(), vec![0; max + 1]] {
        let e = entry(&cleanup.name(), 9);
        let error = store.put(&e, &Secret::new(refused)).unwrap_err();
        assert_eq!(error.stage(), Stage::Config);
        assert!(store.get(&e.name).unwrap().is_none());
    }
    assert!(store.remove(&big.name).unwrap());

    cleanup.assert_none_left();
}

/// Runs the concurrency contract against two handles on one store.
pub fn run_concurrent(a: &dyn SecretStore, b: &dyn SecretStore) {
    const WRITERS: usize = 16;
    let mut cleanup = Cleanup::new(a);

    // Distinct names: all writers start together, a few rounds over.
    for _round in 0..3 {
        let made: Vec<Vec<(Entry, u8)>> = (0..WRITERS)
            .map(|w| {
                (0..4)
                    .map(|slot| {
                        let tag = u8::try_from(w * 4 + slot).unwrap();
                        (entry(&cleanup.name(), u64::from(tag)), tag)
                    })
                    .collect()
            })
            .collect();
        let start = Barrier::new(WRITERS);
        thread::scope(|scope| {
            for (w, chunk) in made.iter().enumerate() {
                let store = if w < WRITERS / 2 { a } else { b };
                let start = &start;
                scope.spawn(move || {
                    start.wait();
                    for (e, tag) in chunk {
                        store.put(e, &Secret::new(vec![*tag; 3])).unwrap();
                    }
                });
            }
        });
        let all = a.list().unwrap();
        for (e, tag) in made.iter().flatten() {
            assert_eq!(all.iter().filter(|l| l.name == e.name).count(), 1);
            same_bytes(&get_bytes(a, e), &[*tag; 3]);
            same_bytes(&get_bytes(b, e), &[*tag; 3]);
        }
        for (e, _) in made.iter().flatten() {
            assert!(a.remove(&e.name).unwrap());
        }
    }

    // The same names from both handles: the last write wins, whole and consistent.
    let shared: Vec<EntryName> = (0..4).map(|_| cleanup.name()).collect();
    let start = Barrier::new(WRITERS);
    thread::scope(|scope| {
        for w in 0..WRITERS {
            let store = if w < WRITERS / 2 { a } else { b };
            let (start, shared) = (&start, &shared);
            scope.spawn(move || {
                let tag = u8::try_from(w).unwrap();
                start.wait();
                for name in shared {
                    let e = entry(name, u64::from(tag));
                    store.put(&e, &Secret::new(vec![tag; 64 + w])).unwrap();
                }
            });
        }
    });
    for name in &shared {
        assert_eq!(listed(a, name).len(), 1);
        let (found, secret) = a.get(name).unwrap().unwrap();
        let tag = u8::try_from(found.metadata.created).unwrap();
        assert!(usize::from(tag) < WRITERS);
        same_bytes(secret.expose(), &vec![tag; 64 + usize::from(tag)]);
        assert_same_entry(&found, &entry(name, u64::from(tag)));
        assert!(a.remove(name).unwrap());
    }

    cleanup.assert_none_left();
}
