use std::sync::{Mutex, PoisonError};

use droidless_core::{Random, Result};

/// A random source that counts: it fills 0, 1, 2, … and continues across calls (wrapping at 256).
#[derive(Debug, Default)]
pub struct SequenceRandom {
    next: Mutex<u8>,
}

impl SequenceRandom {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl Random for SequenceRandom {
    fn fill(&self, bytes: &mut [u8]) -> Result<()> {
        let mut next = self.next.lock().unwrap_or_else(PoisonError::into_inner);
        for byte in bytes {
            *byte = *next;
            *next = next.wrapping_add(1);
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "random_test.rs"]
mod tests;
