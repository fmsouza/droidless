//! Where droidless keeps its secrets: the store trait, its adapters and their contract suite.

#[cfg(any(windows, test))]
mod chunks;
#[cfg(any(test, feature = "contract"))]
pub mod contract;
#[cfg(windows)]
mod credential_manager;
// The Secret Service's transport. Its wire format is tested on every unix system.
#[cfg(any(target_os = "linux", all(unix, test)))]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the Secret Service adapter will be its first user"
    )
)]
mod dbus;
#[cfg(target_os = "macos")]
mod keychain;
#[cfg(any(test, feature = "contract"))]
mod memory;
mod model;
mod store;

#[cfg(windows)]
pub use credential_manager::CredentialManagerStore;
#[cfg(target_os = "macos")]
pub use keychain::KeychainStore;
#[cfg(any(test, feature = "contract"))]
pub use memory::MemoryStore;
pub use model::{Adapter, Entry, EntryName, Kind, Metadata, StoreStatus};
pub use store::{SecretStore, check_value_size};
