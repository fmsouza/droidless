//! `SecretStore`: what every adapter implements.

use std::fmt;

use droidless_core::{Error, Result, Secret, Stage};

use crate::model::{Adapter, Entry, EntryName, StoreStatus};

/// The most bytes a secret may hold: 1 MiB.
pub const VALUE_MAX: usize = 1024 * 1024;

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
    /// The most bytes a secret may hold here: [`VALUE_MAX`], unless the store holds less. It has
    /// no default, so that a store wrapping another cannot forget to pass the other's on.
    fn value_max(&self) -> usize;
    /// Whether the store answers, asking nothing and reading no entry where the adapter can tell
    /// without: the system adapters and the helper override it. By default, `status` decides.
    fn probe(&self) -> Result<()> {
        let status = self.status()?;
        if status.available {
            return Ok(());
        }
        let cause = if status.detail.is_empty() {
            format!("the {} store does not answer", status.adapter.label())
        } else {
            status.detail
        };
        Err(Error::new(Stage::Config, cause)
            .with_fix("start the store, or set secrets.backend in config.yml to another"))
    }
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
