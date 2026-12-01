//! `KeyCache`: somewhere that holds a vault's data key for a while, so it is not asked each time.

use std::time::{Duration, SystemTime};

use droidless_core::{Result, Secret};
use serde::Serialize;

/// How long an unlock is held: in all, and since the last use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hold {
    pub duration: Duration,
    pub idle: Option<Duration>,
    /// When the passphrase was typed; the hold counts from there.
    pub typed_at: SystemTime,
}

/// Where a data key is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Place {
    Agent,
    KernelKeyring,
}

/// One held unlock. The times are seconds since the Unix epoch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Held {
    pub store_id: String,
    pub place: Place,
    pub until: u64,
    pub idle_until: Option<u64>,
    pub lease: bool,
    /// Whether the terminal that asked may read it.
    pub granted: bool,
}

/// A place that holds data keys, by the id of the vault they open.
pub trait KeyCache: Send + Sync + std::fmt::Debug {
    /// The key held for the vault `store_id`, if any. It may be stale: the caller verifies it.
    fn get(&self, store_id: &str) -> Result<Option<Secret>>;
    fn put(&self, store_id: &str, data_key: &Secret, hold: Hold) -> Result<Held>;
    /// Drops every held key; how many there were.
    fn forget(&self) -> Result<usize>;
    fn held(&self) -> Result<Vec<Held>>;
}
