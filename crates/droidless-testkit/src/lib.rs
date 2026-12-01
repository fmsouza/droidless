//! Test doubles and fixtures shared by droidless tests.

mod clock;
mod keys;
mod loopback;
mod passphrase;
mod process;
mod random;
mod secrets;
mod sleeper;
mod transport;

pub use clock::FakeClock;
pub use keys::{rsa_key_pem, rsa_public_key_pem, service_account_json};
pub use loopback::{ClosedPort, LoopbackServer, Received};
pub use passphrase::ScriptedPassphrase;
pub use process::ScriptedProcessRunner;
pub use random::SequenceRandom;
pub use secrets::MemoryStore;
pub use sleeper::RecordingSleeper;
pub use transport::ScriptedTransport;
