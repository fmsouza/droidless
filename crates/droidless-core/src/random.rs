//! `Random`: the one source of random bytes, so tests can supply a predictable one.

use std::fmt;

use crate::{Error, Result, Stage};

/// A source of random bytes (nonces, salts, temporary file names).
pub trait Random: Send + Sync + fmt::Debug {
    /// Fills `bytes` completely.
    fn fill(&self, bytes: &mut [u8]) -> Result<()>;
}

/// The operating system's random source.
#[derive(Debug, Clone, Copy, Default)]
pub struct OsRandom;

impl Random for OsRandom {
    fn fill(&self, bytes: &mut [u8]) -> Result<()> {
        getrandom::fill(bytes).map_err(|e| source_failed(&e))
    }
}

fn source_failed(cause: &dyn fmt::Display) -> Error {
    Error::new(
        Stage::Run,
        format!("the system's random source failed: {cause}"),
    )
    .with_fix("try again; if it keeps failing, check the system's random device")
}

#[cfg(test)]
#[path = "random_test.rs"]
mod tests;
