//! Test doubles and fixtures shared by droidless tests.

mod clock;
mod process;
mod random;
mod sleeper;

pub use clock::FakeClock;
pub use process::ScriptedProcessRunner;
pub use random::SequenceRandom;
pub use sleeper::RecordingSleeper;
