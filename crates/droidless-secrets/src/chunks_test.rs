use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;

use droidless_core::OsRandom;

use super::*;
use crate::contract;
use crate::{Kind, Metadata};

/// An in-memory Credential Manager: it refuses blobs over `LIMIT` and, given a room, a write that
/// would hold more bytes than that in all; it can fail the n-th write from now, or every delete.
/// Clones share one store.
#[derive(Debug, Clone, Default)]
struct FakeCredentials {
    state: Arc<Mutex<FakeState>>,
}

#[derive(Debug, Default)]
struct FakeState {
    blobs: BTreeMap<String, Vec<u8>>,
    /// The most blob bytes it holds in all, when it is not endless.
    room: Option<usize>,
    writes_before_failure: Option<usize>,
    deletes_fail: bool,
    /// Told each time this target is read.
    watched: Option<(String, Sender<()>)>,
}

fn refused(what: &str) -> Error {
    Error::new(Stage::Config, format!("the fake refused {what}")).with_fix("let it")
}

/// The room of the real Credential Manager, which Windows does not document: one user's
/// credentials share it with every program they run. Programs have reported it full near 450 KB,
/// and the CI runner refused a 1 MiB entry's chunks; the fake takes less, to be safe.
const ROOM: usize = 256 * 1024;

impl FakeCredentials {
    /// A Credential Manager that holds `room` blob bytes in all.
    fn with_room(room: usize) -> Self {
        let fake = Self::default();
        fake.state().room = Some(room);
        fake
    }

    fn state(&self) -> MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The `n`-th write from now fails (0 is the next one); the writes after it succeed.
    fn fail_write(&self, n: usize) {
        self.state().writes_before_failure = Some(n);
    }

    fn fail_deletes(&self) {
        self.state().deletes_fail = true;
    }

    /// A receiver told each time `target` is read.
    fn watch(&self, target: &str) -> Receiver<()> {
        let (tell, told) = mpsc::channel();
        self.state().watched = Some((target.to_string(), tell));
        told
    }

    fn remove(&self, target: &str) -> Option<Vec<u8>> {
        self.state().blobs.remove(target)
    }

    fn targets(&self) -> Vec<String> {
        self.state().blobs.keys().cloned().collect()
    }

    fn seed(&self, target: &str, blob: &[u8]) {
        self.state().blobs.insert(target.to_string(), blob.to_vec());
    }

    fn blobs(&self) -> Vec<Vec<u8>> {
        self.state().blobs.values().cloned().collect()
    }
}

impl Credentials for FakeCredentials {
    fn write(&self, target: &str, blob: &[u8]) -> Result<()> {
        let mut state = self.state();
        if blob.len() > LIMIT {
            return Err(refused("a blob over the limit"));
        }
        if let Some(room) = state.room {
            let others: usize = state
                .blobs
                .iter()
                .filter(|(held, _)| *held != target)
                .map(|(_, held)| held.len())
                .sum();
            if others + blob.len() > room {
                return Err(refused("a write it has no room for"));
            }
        }
        match state.writes_before_failure {
            Some(0) => {
                state.writes_before_failure = None;
                return Err(refused("a write"));
            }
            Some(n) => state.writes_before_failure = Some(n - 1),
            None => {}
        }
        state.blobs.insert(target.to_string(), blob.to_vec());
        Ok(())
    }

    fn read(&self, target: &str) -> Result<Option<Secret>> {
        let state = self.state();
        if let Some((watched, tell)) = &state.watched
            && watched == target
        {
            let _ = tell.send(());
        }
        Ok(state.blobs.get(target).cloned().map(Secret::new))
    }

    fn delete(&self, target: &str) -> Result<bool> {
        let mut state = self.state();
        if state.deletes_fail {
            return Err(refused("a delete"));
        }
        Ok(state.blobs.remove(target).is_some())
    }

    fn enumerate(&self, prefix: &str) -> Result<Vec<String>> {
        Ok(self
            .state()
            .blobs
            .keys()
            .filter(|target| target.starts_with(prefix))
            .cloned()
            .collect())
    }
}

fn chunked(fake: &FakeCredentials, dir: &Path) -> ChunkedStore<FakeCredentials> {
    ChunkedStore::new(
        fake.clone(),
        Arc::new(OsRandom),
        dir.join("credential-manager.lock"),
    )
}

fn name(text: &str) -> EntryName {
    EntryName::parse(text).unwrap()
}

fn entry(text: &str) -> Entry {
    Entry {
        name: name(text),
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
fn put_writes_one_credential_when_the_value_is_small() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeCredentials::default();
    let store = chunked(&fake, dir.path());
    // Act
    store
        .put(&entry("A@1"), &Secret::new(vec![5; 1024]))
        .unwrap();
    // Assert
    assert_eq!(fake.targets(), ["droidless:A@1"]);
    let (found, value) = store.get(&name("A@1")).unwrap().unwrap();
    assert_eq!(found, entry("A@1"));
    assert_eq!(value.expose(), [5; 1024]);
}

#[test]
fn put_leaves_no_old_chunks_when_a_value_is_replaced() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeCredentials::default();
    let store = chunked(&fake, dir.path());
    store
        .put(&entry("A@1"), &Secret::new(vec![1; 5000]))
        .unwrap();
    // Act
    store
        .put(&entry("A@1"), &Secret::new(vec![2; 5000]))
        .unwrap();
    // Assert
    let targets = fake.targets();
    assert_eq!(targets.len(), 4);
    let generations: BTreeSet<&str> = targets
        .iter()
        .filter_map(|t| t.split_once('#'))
        .map(|(_, piece)| piece.split_once('.').unwrap().0)
        .collect();
    assert_eq!(generations.len(), 1);
    assert_eq!(
        store.get(&name("A@1")).unwrap().unwrap().1.expose(),
        [2; 5000]
    );
}

#[test]
fn get_returns_the_old_value_whole_when_a_write_stops_at_any_point() {
    // Arrange: a 5000-byte value needs 3 chunks and a head, so a put is 4 writes.
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (vec![1u8; 5000], vec![2u8; 5000]);
    // Act
    let outcomes: Vec<_> = (0..4)
        .map(|failing_write| {
            let fake = FakeCredentials::default();
            let store = chunked(&fake, dir.path());
            store.put(&entry("A@1"), &Secret::new(old.clone())).unwrap();
            fake.fail_write(failing_write);
            let put = store.put(&entry("A@1"), &Secret::new(new.clone()));
            (
                put.is_err(),
                store
                    .get(&name("A@1"))
                    .unwrap()
                    .unwrap()
                    .1
                    .expose()
                    .to_vec(),
            )
        })
        .collect();
    // Assert
    for (failed, read) in outcomes {
        assert!(failed);
        assert_eq!(read, old);
    }
}

#[test]
fn get_is_a_config_error_when_a_chunk_was_swapped() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeCredentials::default();
    let store = chunked(&fake, dir.path());
    store
        .put(&entry("A@1"), &Secret::new(vec![1; 5000]))
        .unwrap();
    let second = fake
        .targets()
        .into_iter()
        .find(|t| t.ends_with(".1"))
        .unwrap();
    fake.seed(&second, &[9; CHUNK]);
    // Act
    let error = store.get(&name("A@1")).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert_eq!(
        error.to_string(),
        "[config] the entry A@1 is incomplete in the Credential Manager — import it again"
    );
}

#[test]
fn put_is_a_config_error_when_the_details_do_not_fit_in_the_head() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeCredentials::default();
    let store = chunked(&fake, dir.path());
    let mut big = entry("A@1");
    big.metadata.fields = BTreeMap::from([("note".to_string(), "x".repeat(LIMIT))]);
    // Act
    let error = store.put(&big, &Secret::new(vec![1; 5000])).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[config] the entry's details are too large for the Credential Manager — store fewer or shorter fields with the entry"
    );
    assert!(fake.targets().is_empty());
}

#[test]
fn no_blob_is_over_2560_bytes_when_a_64_kib_value_is_put() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeCredentials::default();
    let store = chunked(&fake, dir.path());
    let value: Vec<u8> = (0..65_536u32).map(|i| (i % 256) as u8).collect();
    // Act
    store
        .put(&entry("A@1"), &Secret::new(value.clone()))
        .unwrap();
    // Assert
    assert_eq!(fake.targets().len(), 33);
    assert!(fake.blobs().iter().all(|blob| blob.len() <= LIMIT));
    assert_eq!(store.get(&name("A@1")).unwrap().unwrap().1.expose(), value);
}

#[test]
fn put_is_a_config_error_and_writes_nothing_when_the_value_is_over_64_kib() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeCredentials::default();
    let store = chunked(&fake, dir.path());
    // Act
    let error = store
        .put(&entry("A@1"), &Secret::new(vec![1; 64 * 1024 + 1]))
        .unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[config] the Credential Manager holds a secret of at most 65536 bytes, this one is \
         65537 bytes — set secrets.backend in config.yml to vault, which holds up to 1 MiB"
    );
    assert!(fake.targets().is_empty());
}

#[test]
fn value_max_is_64_kib_when_the_store_is_the_credential_manager() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let store = chunked(&FakeCredentials::default(), dir.path());
    // Act
    let max = store.value_max();
    // Assert
    assert_eq!(max, 64 * 1024);
}

#[test]
fn get_reads_again_under_the_lock_when_a_writer_is_part_way() {
    // Arrange: a writer holds the lock and has not written chunk 1 yet.
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeCredentials::default();
    let store = chunked(&fake, dir.path());
    store
        .put(&entry("A@1"), &Secret::new(vec![1; 5000]))
        .unwrap();
    let second = fake
        .targets()
        .into_iter()
        .find(|t| t.ends_with(".1"))
        .unwrap();
    let held = fake.remove(&second).unwrap();
    let read_second = fake.watch(&second);
    let writer =
        droidless_core::fs::lock_exclusive(&dir.path().join("credential-manager.lock")).unwrap();
    // Act
    let value = thread::scope(|scope| {
        let reader = scope.spawn(|| store.get(&name("A@1")));
        read_second.recv().unwrap();
        fake.seed(&second, &held);
        drop(writer);
        reader.join().unwrap()
    });
    // Assert
    assert_eq!(value.unwrap().unwrap().1.expose(), [1; 5000]);
}

#[test]
fn remove_deletes_every_piece_when_the_entry_is_chunked() {
    // Arrange: the entry's chunks, and an orphan of an older generation.
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeCredentials::default();
    let store = chunked(&fake, dir.path());
    store
        .put(&entry("A@1"), &Secret::new(vec![1; 5000]))
        .unwrap();
    fake.seed("droidless:A@1#aa.0", &[1]);
    // Act
    let removed = store.remove(&name("A@1")).unwrap();
    // Assert
    assert!(removed);
    assert!(fake.targets().is_empty());
    assert!(!store.remove(&name("A@1")).unwrap());
}

#[test]
fn list_skips_chunks_and_foreign_credentials_when_enumerating() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeCredentials::default();
    let store = chunked(&fake, dir.path());
    store
        .put(&entry("A@1"), &Secret::new(vec![1; 5000]))
        .unwrap();
    fake.seed("droidless:A@1#aa.0", &[1]);
    fake.seed("git:https://x", b"another program's");
    // Act
    let listed = store.list().unwrap();
    // Assert
    assert_eq!(listed, [entry("A@1")]);
}

#[test]
fn list_is_sorted_by_name_when_entries_were_put_out_of_order() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeCredentials::default();
    let store = chunked(&fake, dir.path());
    for text in ["C", "A@1", "B"] {
        store.put(&entry(text), &Secret::new(vec![1; 10])).unwrap();
    }
    // Act
    let listed = store.list().unwrap();
    // Assert
    let names: Vec<&str> = listed.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["A@1", "B", "C"]);
}

#[test]
fn put_succeeds_and_reports_leftovers_when_the_old_chunks_cannot_be_deleted() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeCredentials::default();
    let store = chunked(&fake, dir.path());
    store
        .put(&entry("A@1"), &Secret::new(vec![1; 5000]))
        .unwrap();
    fake.fail_deletes();
    // Act
    let put = store.put(&entry("A@1"), &Secret::new(vec![2; 5000]));
    // Assert
    assert!(put.is_ok());
    assert_eq!(
        store.get(&name("A@1")).unwrap().unwrap().1.expose(),
        [2; 5000]
    );
    let status = store.status().unwrap();
    assert_eq!(status.entries, 1);
    assert_eq!(status.detail, "3 leftover pieces");
}

#[test]
fn status_counts_unreadable_heads_when_one_does_not_parse() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeCredentials::default();
    let store = chunked(&fake, dir.path());
    store.put(&entry("A@1"), &Secret::new(vec![1; 10])).unwrap();
    fake.seed("droidless:B", b"not json");
    fake.seed("droidless:B#bb.0", &[1]);
    // Act
    let status = store.status().unwrap();
    // Assert
    assert!(status.available);
    assert_eq!(status.entries, 1);
    assert_eq!(
        status.detail,
        "1 skipped: its details do not parse; 1 leftover piece"
    );
}

#[test]
fn contract_passes_when_run_against_the_chunked_store() {
    // Arrange: two stores over one Credential Manager share the writers' lock.
    let dir = tempfile::tempdir().unwrap();
    let fake = FakeCredentials::with_room(ROOM);
    let (a, b) = (chunked(&fake, dir.path()), chunked(&fake, dir.path()));
    // Act
    contract::run(&a);
    contract::run_concurrent(&a, &b);
    // Assert
    assert!(fake.targets().is_empty());
}
