//! Where droidless keeps its secrets: the store trait, its adapters and their contract suite.

#[cfg(any(test, feature = "contract"))]
pub mod contract;
#[cfg(any(test, feature = "contract"))]
mod memory;
mod model;
mod store;

#[cfg(any(test, feature = "contract"))]
pub use memory::MemoryStore;
pub use model::{Adapter, Entry, EntryName, Kind, Metadata, StoreStatus};
pub use store::{SecretStore, check_value_size};
