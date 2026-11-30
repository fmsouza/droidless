//! The command handlers. Each is stubbed until its task lands.

use std::io::BufRead;

use droidless_core::{Error, Result, Stage, Ui};

use crate::cli::Commands;
use crate::settings::Settings;

/// Run a parsed command.
///
/// # Errors
///
/// Fails in the `usage` stage while the command is not implemented.
pub(crate) fn run(
    command: &Commands,
    _settings: &Settings,
    _ui: &mut Ui<'_>,
    _input: &mut dyn BufRead,
) -> Result<()> {
    match command {
        Commands::Store(_)
        | Commands::Unlock(_)
        | Commands::Lock
        | Commands::Session(_)
        | Commands::Agent(_) => Err(Error::new(Stage::Usage, "not implemented yet")
            .with_fix("use a droidless release that has this command")),
    }
}
