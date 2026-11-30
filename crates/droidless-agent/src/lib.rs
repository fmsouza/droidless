//! The unlock agent of the vault: it holds the vault's data key for a while.
//! This crate has the wire format of its protocol and its pure in-memory state.

mod endpoint;
#[cfg(unix)]
mod server;
mod state;
#[cfg(unix)]
mod stream;
mod wire;

pub use endpoint::Endpoint;
#[cfg(unix)]
pub use server::serve;
pub use state::{AgentSettings, AgentState, GrantKey, Refusal, Tick};
pub use wire::{
    Code, Frame, LEASE_HELLO, PROTOCOL, decode_count, decode_get, decode_held, decode_join,
    decode_key, decode_put, decode_refusal, encode_count, encode_get, encode_held, encode_join,
    encode_key, encode_put, encode_refusal, read_frame, write_frame,
};
