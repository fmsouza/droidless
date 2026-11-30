//! `SecretStore`: what every adapter implements.

use std::fmt;

use droidless_core::{Error, Result, Secret, Stage};

use crate::model::{Adapter, Entry, EntryName, StoreStatus};

pub(crate) const VALUE_MAX: usize = 1024 * 1024;

/// A place secrets are kept.
pub trait SecretStore: Send + Sync + fmt::Debug {
    fn adapter(&self) -> Adapter;
    fn get(&self, name: &EntryName) -> Result<Option<(Entry, Secret)>>;
    /// Stores the entry, replacing one of the same name.
    fn put(&self, entry: &Entry, secret: &Secret) -> Result<()>;
    /// Whether an entry was removed.
    fn remove(&self, name: &EntryName) -> Result<bool>;
    /// Every entry, sorted by name; opens no secret.
    fn list(&self) -> Result<Vec<Entry>>;
    /// Never asks anything.
    fn status(&self) -> Result<StoreStatus>;
}

/// Refuses a value of less than 1 byte or more than 1 MiB; adapters call it in `put`.
pub fn check_value_size(secret: &Secret) -> Result<()> {
    let len = secret.expose().len();
    if len == 0 || len > VALUE_MAX {
        return Err(Error::new(
            Stage::Config,
            format!("a secret must be 1 byte to 1 MiB, this one is {len} bytes"),
        )
        .with_fix("store a smaller value, or a file's path instead of the file"));
    }
    Ok(())
}
