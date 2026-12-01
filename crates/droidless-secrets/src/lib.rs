//! Where droidless keeps its secrets: the store trait, its adapters and their contract suite.

mod choice;
#[cfg(any(windows, test))]
mod chunks;
#[cfg(any(test, feature = "contract"))]
pub mod contract;
#[cfg(windows)]
mod credential_manager;
// The Secret Service's transport. Its wire format is tested on every unix system.
#[cfg(any(target_os = "linux", all(unix, test)))]
mod dbus;
mod helper;
#[cfg(target_os = "macos")]
mod keychain;
#[cfg(any(test, feature = "contract"))]
mod memory;
mod migrate;
mod model;
mod rescue;
mod resolve;
// A Linux adapter; it is tested against a scripted service on every unix system.
#[cfg(any(target_os = "linux", all(unix, test)))]
mod secret_service;
mod store;

pub use choice::{Choice, Probe, choose, remember, remembered, state_file, system_adapter};
#[cfg(windows)]
pub use credential_manager::CredentialManagerStore;
pub use helper::HelperStore;
#[cfg(target_os = "macos")]
pub use keychain::KeychainStore;
#[cfg(any(test, feature = "contract"))]
pub use memory::MemoryStore;
pub use migrate::{MigrateReport, migrate};
pub use model::{Adapter, Entry, EntryName, Kind, Metadata, StoreStatus};
pub use rescue::store_or_rescue;
pub use resolve::{Located, Resolved, Resolver, Source};
#[cfg(any(target_os = "linux", all(unix, test)))]
pub use secret_service::SecretServiceStore;
pub use store::{SecretStore, VALUE_MAX, check_value_size};
