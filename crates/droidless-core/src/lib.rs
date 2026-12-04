//! The droidless library: the logic behind every command.

mod config;
mod dirs;
mod env;
mod error;
pub mod fs;
mod interaction;
mod os;
mod output;
mod passphrase;
mod process;
mod random;
mod secret;
mod text;
mod time;
mod versions;

pub use config::{
    Backend, StoreConfig, UnlockConfig, UserConfig, parse_yaml, parse_yaml_value, unquoted_reason,
};
pub use dirs::Dirs;
pub use env::Env;
pub use error::{Error, Result, Stage, quoted};
pub use interaction::{Interaction, licence_declined, licence_needed};
pub use os::{Arch, Os, Platform};
pub use output::{Captured, Messages, OutputMode, Ui, render_json};
pub use passphrase::{PassphraseSource, TtyPassphrase};
pub use process::{
    Child, Command, DevtoolsPipe, EnvPolicy, Output, ProcessHooks, ProcessRunner, Scrubbing,
    Streams, SystemProcessRunner, check_run_streams, check_spawn_streams, child_env,
    console_session_on_windows, start_error,
};
pub use random::{OsRandom, Random};
pub use secret::{Secret, looks_secret_name};
pub use text::{parse_date, parse_duration, parse_rfc3339, rfc3339};
pub use time::{Clock, Sleeper, SystemClock, ThreadSleeper};
pub use versions::{
    IMAGE_JDK_DEFAULT, PlayFloors, SdkPins, ShellPins, ToolPins, image_base, play_floors, sdk_pins,
    shell_pins, tool_pins,
};
