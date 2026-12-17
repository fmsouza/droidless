//! Test doubles and fixtures shared by droidless tests.

mod apk;
mod bundle;
mod clock;
mod image;
mod keys;
mod leaks;
mod loopback;
#[cfg(unix)]
mod mode;
mod passphrase;
mod play;
mod process;
mod random;
mod secrets;
mod sleeper;
mod transport;
mod trees;

pub use apk::{
    ApkFixture, AxmlFault, V2_BLOCK_ID, V3_BLOCK_ID, VERSION_CODE_RESOURCE, signing_block,
};
pub use bundle::{
    BundleFixture, KeyAlgorithm, ManifestEncoding, ManifestFixture, elf_with_alignments,
    fake_certificate, pkcs7_with_certificate, x509_certificate, zip_bytes,
};
pub use clock::FakeClock;
pub use image::{jpeg, png, sha256_hex};
pub use keys::{rsa_key_pem, rsa_public_key_pem, service_account_json};
pub use leaks::secrets_outside_stdin;
pub use loopback::{ClosedPort, LoopbackServer, Received};
#[cfg(unix)]
pub use mode::ModeGuard;
pub use passphrase::ScriptedPassphrase;
pub use play::{api_client, token_answer};
pub use process::ScriptedProcessRunner;
pub use random::SequenceRandom;
pub use secrets::MemoryStore;
pub use sleeper::{AdvancingSleeper, RecordingSleeper};
pub use transport::ScriptedTransport;
pub use trees::{fake_java_home, fake_jdk, fake_sdk, tools_pins, tools_zip};
