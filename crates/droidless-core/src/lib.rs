//! The droidless library: the logic behind every command.

mod error;
mod secret;

pub use error::{Error, Result, Stage};
pub use secret::Secret;
