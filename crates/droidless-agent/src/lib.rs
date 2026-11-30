//! The unlock agent of the vault: it holds the vault's data key for a while.
//! This crate has the wire format of its protocol and its pure in-memory state.

mod state;
mod wire;

pub use state::{AgentSettings, AgentState, GrantKey, Refusal, Tick};
pub use wire::{Code, Frame, PROTOCOL, read_frame, write_frame};
