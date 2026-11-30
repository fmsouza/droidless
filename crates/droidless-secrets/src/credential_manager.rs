//! `CredentialManagerStore`: secrets in the Windows Credential Manager, as this user's generic
//! credentials named `droidless:<entry>`, laid out by `chunks`.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use droidless_core::{Error, Random, Result, Secret, Stage};
use droidless_sys::windows::credentials;

use crate::chunks::{ChunkedStore, Credentials, PREFIX};
use crate::model::{Adapter, Entry, EntryName, StoreStatus};
use crate::store::SecretStore;

const FIX: &str = "run droidless in your own Windows sign-in (a service has no Credential Manager), \
                   or choose another store with secrets.backend";

/// The Credential Manager itself.
#[derive(Debug)]
struct System;

fn refused(error: &io::Error) -> Error {
    Error::new(
        Stage::Config,
        format!("the Credential Manager refused: {error}"),
    )
    .with_fix(FIX)
}

impl Credentials for System {
    fn write(&self, target: &str, blob: &[u8]) -> Result<()> {
        credentials::write(target, blob).map_err(|e| refused(&e))
    }

    fn read(&self, target: &str) -> Result<Option<Secret>> {
        credentials::read(target)
            .map(|blob| blob.map(Secret::new))
            .map_err(|e| refused(&e))
    }

    fn delete(&self, target: &str) -> Result<bool> {
        credentials::delete(target).map_err(|e| refused(&e))
    }

    fn enumerate(&self, prefix: &str) -> Result<Vec<String>> {
        let found = credentials::enumerate(&format!("{prefix}*")).map_err(|e| refused(&e))?;
        // The filter ignores case; only targets droidless wrote, exactly, are its own.
        Ok(found
            .into_iter()
            .filter(|target| target.starts_with(prefix))
            .collect())
    }
}

/// The secret store in the Windows Credential Manager.
#[derive(Debug)]
pub struct CredentialManagerStore(ChunkedStore<System>);

impl CredentialManagerStore {
    /// A store whose writers take the lock at `lock`; `random` names each write's chunks.
    #[must_use]
    pub fn new(lock: PathBuf, random: Arc<dyn Random>) -> Self {
        Self(ChunkedStore::new(System, random, lock))
    }

    /// Whether this sign-in has a Credential Manager. An enumeration that fails for anything but
    /// "nothing found" means it has none, as in a service's session (`ERROR_NO_SUCH_LOGON_SESSION`).
    pub fn probe(&self) -> Result<()> {
        System.enumerate(PREFIX).map(drop)
    }
}

impl SecretStore for CredentialManagerStore {
    fn adapter(&self) -> Adapter {
        self.0.adapter()
    }

    fn get(&self, name: &EntryName) -> Result<Option<(Entry, Secret)>> {
        self.0.get(name)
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

    /// The inherent probe above (inherent functions win over the trait's), which reads no entry.
    fn probe(&self) -> Result<()> {
        Self::probe(self)
    }

    fn status(&self) -> Result<StoreStatus> {
        self.0.status()
    }
}

#[cfg(test)]
#[path = "credential_manager_test.rs"]
mod tests;
