//! The encrypted file secret store: its format, its cryptography and its adapter.

mod crypto;
mod file;

pub use crypto::{KdfParams, new_vault, open_entry, rewrap, seal_entry, unwrap_key, verify_key};
pub use file::{VaultFile, remove_entry};
