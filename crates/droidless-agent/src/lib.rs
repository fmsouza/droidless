//! The unlock agent of the vault: it holds the vault's data key for a while.
//! This crate has the wire format of its protocol, its pure in-memory state, its server, and the
//! client that starts it and asks it.

#[cfg(unix)]
mod client;
mod endpoint;
#[cfg(unix)]
mod launch;
#[cfg(unix)]
mod server;
mod state;
#[cfg(unix)]
mod stream;
mod wire;

#[cfg(unix)]
pub use client::AgentClient;
pub use endpoint::Endpoint;
#[cfg(unix)]
pub use launch::{LeaseGuard, start, start_lease};
#[cfg(unix)]
pub use server::serve;
pub use state::{AgentSettings, AgentState, GrantKey, Refusal, Tick};
pub use wire::{
    Code, Frame, LEASE_HELLO, PROTOCOL, decode_count, decode_get, decode_held, decode_join,
    decode_key, decode_put, decode_refusal, encode_count, encode_get, encode_held, encode_join,
    encode_key, encode_put, encode_refusal, read_frame, write_frame,
};
