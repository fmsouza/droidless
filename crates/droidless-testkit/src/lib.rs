//! Test doubles and fixtures shared by droidless tests.

mod clock;
mod process;
mod sleeper;

pub use clock::FakeClock;
pub use process::ScriptedProcessRunner;
pub use sleeper::RecordingSleeper;
