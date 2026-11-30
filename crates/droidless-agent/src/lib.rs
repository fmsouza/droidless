//! The unlock agent of the vault: it holds the vault's data key for a while.
//! This crate has the wire format of its protocol, its pure in-memory state, its server, and the
//! client that starts it and asks it.

mod cache;
mod client;
mod endpoint;
#[cfg(target_os = "linux")]
mod keyring;
mod launch;
#[cfg(windows)]
mod pipe;
mod server;
mod state;
mod stream;
mod wire;

pub use cache::{CacheDeps, Places, places, places_with};
pub use client::AgentClient;
pub use endpoint::Endpoint;
#[cfg(target_os = "linux")]
pub use keyring::KernelKeyring;
pub use launch::{LeaseGuard, start, start_lease};
pub use server::serve;
pub use state::{AgentSettings, AgentState, GrantKey, Refusal, Tick};
pub use stream::kernel_pins_callers;
pub use wire::{
    Code, Frame, LEASE_HELLO, PROTOCOL, decode_count, decode_get, decode_held, decode_join,
    decode_key, decode_put, decode_refusal, encode_count, encode_get, encode_held, encode_join,
    encode_key, encode_put, encode_refusal, read_frame, write_frame,
};
