//! The catalog: Play's one-time products and subscriptions, read outside the edit, and the plan
//! that brings them to what `play/products/` and `play/subscriptions/` hold.

mod findings;
mod plan;
mod pull;
mod read;
mod send;

pub use findings::catalog_findings;
pub(crate) use plan::{CatalogStep, plan_catalog};
pub(crate) use pull::{current_regions_version, empty_play_dir, plan_catalog_pull};
pub use read::{Catalog, read_catalog};
pub(crate) use send::{check_bodies, send_catalog};
