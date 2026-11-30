use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use droidless_core::Clock;

/// A clock that only moves when told to.
#[derive(Debug)]
pub struct FakeClock {
    state: Mutex<State>,
}

#[derive(Debug)]
struct State {
    wall: SystemTime,
    monotonic: Duration,
}

impl FakeClock {
    #[must_use]
    pub fn at(now: SystemTime) -> Self {
        Self {
            state: Mutex::new(State {
                wall: now,
                monotonic: Duration::ZERO,
            }),
        }
    }

    /// Moves both the wall reading and the monotonic reading.
    pub fn advance(&self, by: Duration) {
        let mut state = self.lock();
        state.wall += by;
        state.monotonic += by;
    }

    /// Moves the wall reading only, like a clock that was set by hand.
    pub fn set_wall(&self, now: SystemTime) {
        self.lock().wall = now;
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Clock for FakeClock {
    fn now(&self) -> SystemTime {
        self.lock().wall
    }

    fn monotonic(&self) -> Duration {
        self.lock().monotonic
    }
}

#[cfg(test)]
#[path = "clock_test.rs"]
mod tests;
