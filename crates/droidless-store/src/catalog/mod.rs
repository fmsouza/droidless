//! The catalog: Play's one-time products and subscriptions, read outside the edit, and the plan
//! that brings them to what `play/products/` and `play/subscriptions/` hold.

mod findings;
mod plan;
mod read;

pub use findings::catalog_findings;
pub(crate) use plan::{CatalogStep, plan_catalog};
pub use read::{Catalog, read_catalog};
