use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use droidless_core::Sleeper;

use crate::FakeClock;

/// A sleeper that returns at once and remembers what it was asked to sleep.
#[derive(Debug, Default)]
pub struct RecordingSleeper {
    slept: Mutex<Vec<Duration>>,
}

impl RecordingSleeper {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn slept(&self) -> Vec<Duration> {
        self.slept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Sleeper for RecordingSleeper {
    fn sleep(&self, duration: Duration) {
        self.slept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(duration);
    }
}

/// A sleeper that moves a [`FakeClock`] on by what it is asked to sleep, and remembers it, so a
/// wait that polls against the clock runs out at once and its steps can be counted.
#[derive(Debug)]
pub struct AdvancingSleeper {
    clock: Arc<FakeClock>,
    slept: Mutex<Vec<Duration>>,
}

impl AdvancingSleeper {
    #[must_use]
    pub fn new(clock: Arc<FakeClock>) -> Self {
        Self {
            clock,
            slept: Mutex::new(Vec::new()),
        }
    }

    #[must_use]
    pub fn slept(&self) -> Vec<Duration> {
        self.slept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Sleeper for AdvancingSleeper {
    fn sleep(&self, duration: Duration) {
        self.clock.advance(duration);
        self.slept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(duration);
    }
}

#[cfg(test)]
#[path = "sleeper_test.rs"]
mod tests;
