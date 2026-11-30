//! The encrypted file secret store: its format, its cryptography and its adapter.

mod cache;
mod crypto;
mod file;
mod location;
mod store;

pub use cache::{Held, Hold, KeyCache, Place};
pub use crypto::{KdfParams, new_vault, open_entry, rewrap, seal_entry, unwrap_key, verify_key};
pub use file::{VaultFile, remove_entry};
pub use location::VaultLocation;
pub use store::{VaultDeps, VaultStore};
