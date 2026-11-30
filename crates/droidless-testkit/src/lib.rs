//! Test doubles and fixtures shared by droidless tests.

mod clock;
mod loopback;
mod passphrase;
mod process;
mod random;
mod secrets;
mod sleeper;
mod transport;

pub use clock::FakeClock;
pub use loopback::{LoopbackServer, Received};
pub use passphrase::ScriptedPassphrase;
pub use process::ScriptedProcessRunner;
pub use random::SequenceRandom;
pub use secrets::MemoryStore;
pub use sleeper::RecordingSleeper;
pub use transport::ScriptedTransport;
