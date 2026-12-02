//! `MemoryStore`: a store in memory, for tests.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use droidless_core::{Error, Result, Secret, Stage};

use crate::model::{Adapter, Entry, EntryName, StoreStatus};
use crate::store::{SecretStore, VALUE_MAX, check_value_size};

/// A secret store that keeps everything in memory and can be made to fail.
#[derive(Debug)]
pub struct MemoryStore {
    adapter: Adapter,
    entries: Mutex<BTreeMap<EntryName, (Entry, Secret)>>,
    fail_puts: AtomicBool,
    fail_removes: AtomicBool,
    answering: AtomicBool,
    gets: AtomicUsize,
    /// The most bytes a secret may hold here.
    most: usize,
}

impl MemoryStore {
    #[must_use]
    pub fn new(adapter: Adapter) -> Self {
        Self {
            adapter,
            entries: Mutex::new(BTreeMap::new()),
            fail_puts: AtomicBool::new(false),
            fail_removes: AtomicBool::new(false),
            answering: AtomicBool::new(true),
            gets: AtomicUsize::new(0),
            most: VALUE_MAX,
        }
    }

    /// A store that holds a secret of at most `most` bytes, as the Credential Manager holds less
    /// than the others.
    #[must_use]
    pub fn holding_at_most(adapter: Adapter, most: usize) -> Self {
        Self {
            most,
            ..Self::new(adapter)
        }
    }

    /// While on, `put` fails with a config error.
    pub fn fail_puts(&self, on: bool) {
        self.fail_puts.store(on, Ordering::SeqCst);
    }

    /// While on, `remove` fails with a config error.
    pub fn fail_removes(&self, on: bool) {
        self.fail_removes.store(on, Ordering::SeqCst);
    }

    /// While off, `status` reports the store unavailable and every other call fails.
    pub fn answer(&self, on: bool) {
        self.answering.store(on, Ordering::SeqCst);
    }

    /// How many values `get` has returned, so a test can show that a command never read one.
    #[must_use]
    pub fn gets(&self) -> usize {
        self.gets.load(Ordering::SeqCst)
    }

    fn guard(&self) -> Result<MutexGuard<'_, BTreeMap<EntryName, (Entry, Secret)>>> {
        if !self.answering.load(Ordering::SeqCst) {
            return Err(
                Error::new(Stage::Config, "the memory store is not answering")
                    .with_fix("make it answer again"),
            );
        }
        Ok(self.entries.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl SecretStore for MemoryStore {
    fn adapter(&self) -> Adapter {
        self.adapter
    }

    fn get(&self, name: &EntryName) -> Result<Option<(Entry, Secret)>> {
        let found = self.guard()?.get(name).cloned();
        if found.is_some() {
            self.gets.fetch_add(1, Ordering::SeqCst);
        }
        Ok(found)
    }

    fn put(&self, entry: &Entry, secret: &Secret) -> Result<()> {
        let mut entries = self.guard()?;
        if self.fail_puts.load(Ordering::SeqCst) {
            return Err(Error::new(Stage::Config, "the memory store refuses to put")
                .with_fix("turn fail_puts off"));
        }
        check_value_size(secret)?;
        let len = secret.expose().len();
        if len > self.most {
            return Err(Error::new(
                Stage::Config,
                format!(
                    "the memory store holds at most {} bytes, this is {len}",
                    self.most
                ),
            )
            .with_fix("put less"));
        }
        entries.insert(entry.name.clone(), (entry.clone(), secret.clone()));
        Ok(())
    }

    fn remove(&self, name: &EntryName) -> Result<bool> {
        if self.fail_removes.load(Ordering::SeqCst) {
            return Err(
                Error::new(Stage::Config, "the memory store refuses removes")
                    .with_fix("let it remove again"),
            );
        }
        Ok(self.guard()?.remove(name).is_some())
    }

    fn list(&self) -> Result<Vec<Entry>> {
        Ok(self
            .guard()?
            .values()
            .map(|(entry, _)| entry.clone())
            .collect())
    }

    fn value_max(&self) -> usize {
        self.most
    }

    fn status(&self) -> Result<StoreStatus> {
        let available = self.answering.load(Ordering::SeqCst);
        let entries = if available {
            self.entries
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .len()
        } else {
            0
        };
        Ok(StoreStatus {
            adapter: self.adapter,
            location: "memory".to_string(),
            available,
            locked: None,
            entries,
            detail: String::new(),
        })
    }
}

#[cfg(test)]
#[path = "memory_test.rs"]
mod tests;
