//! The vault as a `SecretStore`: one file under a lock, and its passphrase asked at most once.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use droidless_core::{
    Clock, Error, Interaction, PassphraseSource, Random, Result, Secret, Stage, fs,
};
use droidless_secrets::{
    Adapter, Entry, EntryName, SecretStore, StoreStatus, VALUE_MAX, check_value_size,
};

use crate::cache::KeyCache;
use crate::crypto::{
    KdfParams, ensure_writable, new_vault, open_entry, rewrap, seal_entry, unwrap_key, verify_key,
};
use crate::file::{VaultFile, remove_entry};
use crate::location::VaultLocation;

const PROMPT: &str = "Secret store passphrase";

/// What a vault needs from outside.
#[derive(Debug, Clone)]
pub struct VaultDeps {
    pub asker: Arc<dyn PassphraseSource>,
    pub interaction: Interaction,
    pub cache: Option<Arc<dyn KeyCache>>,
    pub clock: Arc<dyn Clock>,
    pub random: Arc<dyn Random>,
    pub kdf: KdfParams,
    pub user_id: u32,
}

/// The encrypted file store.
#[derive(Debug)]
pub struct VaultStore {
    location: VaultLocation,
    deps: VaultDeps,
    /// The data key, once this store has it.
    data_key: Mutex<Option<Secret>>,
    /// Whether a passphrase was typed for this store.
    asked: AtomicBool,
}

impl VaultStore {
    #[must_use]
    pub fn new(location: VaultLocation, deps: VaultDeps) -> Self {
        Self {
            location,
            deps,
            data_key: Mutex::new(None),
            asked: AtomicBool::new(false),
        }
    }

    /// Creates the vault under a new passphrase, asked twice. An existing vault is refused.
    pub fn init(&self) -> Result<()> {
        if self.check()? {
            return Err(exists(&self.location));
        }
        let passphrase = self.deps.interaction.new_passphrase(&*self.deps.asker)?;
        self.asked.store(true, Ordering::SeqCst);
        fs::create_private_dir(&self.location.dir)?;
        let _lock = fs::lock_exclusive(&self.location.lock())?;
        if self.check()? {
            return Err(exists(&self.location));
        }
        let (file, data_key) = new_vault(&passphrase, self.deps.kdf, &*self.deps.random)?;
        fs::write_atomic(
            &self.location.file(),
            file.render()?.as_bytes(),
            &*self.deps.random,
        )?;
        *self.held() = Some(data_key);
        Ok(())
    }

    /// Asks the passphrase once and the new one twice, rewraps the data key under the new one,
    /// then drops every held unlock. Nothing is written unless all three answers are right.
    pub fn change_passphrase(&self) -> Result<()> {
        let file = self.load()?.ok_or_else(no_store)?;
        ensure_writable(&file)?;
        let passphrase = self
            .deps
            .interaction
            .passphrase(PROMPT, &*self.deps.asker)?;
        self.asked.store(true, Ordering::SeqCst);
        let key = unwrap_key(&file, &passphrase)?;
        // Held at once, so that a new passphrase that is not confirmed leaves this store readable.
        *self.held() = Some(key.clone());
        let new = self.deps.interaction.new_passphrase(&*self.deps.asker)?;
        self.update(|file| {
            *file = rewrap(file, &key, &new, self.deps.kdf, &*self.deps.random)?;
            Ok(true)
        })?;
        if let Some(cache) = &self.deps.cache {
            // The data key is unchanged, so a held unlock still opens the vault: say so.
            cache.forget().map_err(|_| {
                Error::new(
                    Stage::Config,
                    "the passphrase was changed, but the unlock held for this store could not \
                     be dropped",
                )
                .with_fix("run droidless lock")
            })?;
        }
        Ok(())
    }

    /// The data key: the one this store holds, else the cache's when it opens this vault, else
    /// from the passphrase. Once had, it is kept for this store's lifetime.
    pub fn data_key(&self) -> Result<Secret> {
        let file = self.load()?.ok_or_else(no_store)?;
        self.key_for(&file)
    }

    /// Asks the passphrase and checks it against the vault, whatever unlock is held, then holds
    /// the key it opens. A vault this droidless may not write is refused first, as `passwd` would.
    pub fn check_passphrase(&self) -> Result<()> {
        let file = self.load()?.ok_or_else(no_store)?;
        ensure_writable(&file)?;
        let passphrase = self
            .deps
            .interaction
            .passphrase(PROMPT, &*self.deps.asker)?;
        self.asked.store(true, Ordering::SeqCst);
        let key = unwrap_key(&file, &passphrase)?;
        *self.held() = Some(key);
        Ok(())
    }

    /// The vault's id; `None` when there is no vault.
    pub fn id(&self) -> Result<Option<String>> {
        Ok(self.load()?.map(|file| file.id().to_string()))
    }

    /// Whether the vault holds any entry, readable or not. Asks nothing.
    pub fn has_entries(&self) -> Result<bool> {
        Ok(self
            .load()?
            .is_some_and(|file| !file.each_entry().is_empty()))
    }

    /// Whether a passphrase was typed for this store.
    #[must_use]
    pub fn asked(&self) -> bool {
        self.asked.load(Ordering::SeqCst)
    }

    fn check(&self) -> Result<bool> {
        self.location.check(self.deps.user_id)
    }

    fn held(&self) -> MutexGuard<'_, Option<Secret>> {
        self.data_key.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The vault file, read under a shared lock; `None` when there is none.
    fn load(&self) -> Result<Option<VaultFile>> {
        if !self.check()? {
            return Ok(None);
        }
        let _lock = fs::lock_shared(&self.location.lock())?;
        fs::read_optional(&self.location.file())?
            .map(|bytes| VaultFile::parse(&bytes))
            .transpose()
    }

    /// Reads the file again under the writers' lock, applies `change` and saves the file when
    /// `change` says it changed something. A file this droidless may not write is refused first.
    fn update(&self, change: impl FnOnce(&mut VaultFile) -> Result<bool>) -> Result<bool> {
        if !self.check()? {
            return Err(no_store());
        }
        let _lock = fs::lock_exclusive(&self.location.lock())?;
        let bytes = fs::read_optional(&self.location.file())?.ok_or_else(no_store)?;
        let mut file = VaultFile::parse(&bytes)?;
        ensure_writable(&file)?;
        let changed = change(&mut file)?;
        if changed {
            fs::write_atomic(
                &self.location.file(),
                file.render()?.as_bytes(),
                &*self.deps.random,
            )?;
        }
        Ok(changed)
    }

    /// The data key for `file`. The passphrase is asked under the key's lock, so that threads
    /// sharing this store ask once between them.
    fn key_for(&self, file: &VaultFile) -> Result<Secret> {
        let mut held = self.held();
        if let Some(key) = held.as_ref() {
            verify_key(file, key)?;
            return Ok(key.clone());
        }
        if let Some(key) = self.cached_key(file)? {
            *held = Some(key.clone());
            return Ok(key);
        }
        if self.asked() {
            return Err(
                Error::new(Stage::Config, "the passphrase given was not accepted")
                    .with_fix("run the command again"),
            );
        }
        let passphrase = self
            .deps
            .interaction
            .passphrase(PROMPT, &*self.deps.asker)?;
        self.asked.store(true, Ordering::SeqCst);
        let key = unwrap_key(file, &passphrase)?;
        *held = Some(key.clone());
        Ok(key)
    }

    /// Whether the cache lists this vault as held and readable by this terminal. Asks for no key,
    /// so it moves no idle deadline; a cache that fails counts as not granting.
    fn cache_grants(&self, file: &VaultFile) -> bool {
        self.deps
            .cache
            .as_ref()
            .and_then(|cache| cache.held().ok())
            .is_some_and(|held| {
                held.iter()
                    .any(|one| one.store_id == file.id() && one.granted)
            })
    }

    /// The cache's key for `file`, only when it opens it.
    fn cached_key(&self, file: &VaultFile) -> Result<Option<Secret>> {
        let Some(cache) = &self.deps.cache else {
            return Ok(None);
        };
        Ok(cache
            .get(file.id())?
            .filter(|key| verify_key(file, key).is_ok()))
    }
}

impl SecretStore for VaultStore {
    fn adapter(&self) -> Adapter {
        Adapter::Vault
    }

    /// Asks nothing when there is no such entry.
    fn get(&self, name: &EntryName) -> Result<Option<(Entry, Secret)>> {
        let file = self.load()?.ok_or_else(no_store)?;
        let Some(entry) = file.entry(name).transpose()? else {
            return Ok(None);
        };
        let key = self.key_for(&file)?;
        Ok(open_entry(&file, name, &key)?.map(|secret| (entry, secret)))
    }

    fn put(&self, entry: &Entry, secret: &Secret) -> Result<()> {
        check_value_size(secret)?;
        let file = self.load()?.ok_or_else(no_store)?;
        ensure_writable(&file)?;
        let key = self.key_for(&file)?;
        self.update(|file| {
            seal_entry(file, entry, secret, &key, &*self.deps.random)?;
            Ok(true)
        })?;
        Ok(())
    }

    /// Needs no passphrase, so an entry whose metadata no longer reads can still be removed.
    fn remove(&self, name: &EntryName) -> Result<bool> {
        self.update(|file| Ok(remove_entry(file, name)))
    }

    /// The entries whose clear metadata reads; one that does not is left out, and `status` names it.
    fn list(&self) -> Result<Vec<Entry>> {
        let Some(file) = self.load()? else {
            return Ok(Vec::new());
        };
        let mut entries: Vec<Entry> = file
            .each_entry()
            .into_iter()
            .filter_map(|(_, read)| read.ok())
            .collect();
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(entries)
    }

    fn value_max(&self) -> usize {
        VALUE_MAX
    }

    fn status(&self) -> Result<StoreStatus> {
        let location = self.location.file().display().to_string();
        let Some(file) = self.load()? else {
            return Ok(StoreStatus {
                adapter: Adapter::Vault,
                location,
                available: true,
                locked: Some(true),
                entries: 0,
                detail: "not created".to_string(),
            });
        };
        let held = self
            .held()
            .as_ref()
            .is_some_and(|key| verify_key(&file, key).is_ok());
        let unlocked = held || self.cache_grants(&file);
        let each = file.each_entry();
        let unreadable: Vec<&str> = each
            .iter()
            .filter(|(_, read)| read.is_err())
            .map(|(name, _)| *name)
            .collect();
        Ok(StoreStatus {
            adapter: Adapter::Vault,
            location,
            available: true,
            locked: Some(!unlocked),
            entries: each.len() - unreadable.len(),
            detail: unreadable_detail(&unreadable),
        })
    }
}

/// Names the entries `list` leaves out, so that they can be removed. A stored name that is not
/// an entry name is not shown: it could hold anything.
fn unreadable_detail(names: &[&str]) -> String {
    if names.is_empty() {
        return String::new();
    }
    let shown: Vec<&str> = names
        .iter()
        .map(|name| {
            if EntryName::parse(name).is_ok() {
                name
            } else {
                "an entry whose name is not valid"
            }
        })
        .collect();
    format!(
        "cannot read {}; remove each with droidless secrets rm <name>",
        shown.join(", ")
    )
}

fn no_store() -> Error {
    Error::new(Stage::Config, "there is no secret store yet").with_fix("run droidless secrets init")
}

fn exists(location: &VaultLocation) -> Error {
    Error::new(
        Stage::Config,
        format!(
            "there is a secret store already at {}",
            location.file().display()
        ),
    )
    .with_fix("change its passphrase with droidless secrets passwd, or move it away first")
}

#[cfg(test)]
#[path = "store_test.rs"]
mod tests;
