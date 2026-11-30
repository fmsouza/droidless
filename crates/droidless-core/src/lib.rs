//! The droidless library: the logic behind every command.

mod env;
mod error;
pub mod fs;
mod interaction;
mod os;
mod output;
mod process;
mod random;
mod secret;
mod time;

pub use env::Env;
pub use error::{Error, Result, Stage};
pub use interaction::Interaction;
pub use os::Os;
pub use output::{Captured, Messages, OutputMode, Ui, render_json};
pub use process::{
    Child, Command, EnvPolicy, Output, ProcessHooks, ProcessRunner, Streams, SystemProcessRunner,
    check_run_streams, check_spawn_streams, child_env, start_error,
};
pub use random::{OsRandom, Random};
pub use secret::Secret;
pub use time::{Clock, Sleeper, SystemClock, ThreadSleeper};
