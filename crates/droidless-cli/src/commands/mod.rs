//! The command handlers. Each is stubbed until its task lands.

use droidless_core::{Error, Result, Stage};

use crate::cli::{AgentArgs, Commands};
use crate::context::Context;

/// Run a parsed command.
///
/// # Errors
///
/// Fails in the `usage` stage while the command is not implemented.
pub(crate) fn run(command: &Commands, _context: &mut Context<'_>) -> Result<()> {
    match command {
        Commands::Store(_) | Commands::Unlock(_) | Commands::Lock | Commands::Session(_) => {
            Err(not_implemented())
        }
        Commands::Agent(args) => agent(args),
    }
}

/// The hidden agent command. It runs with an empty environment and takes everything it needs as
/// arguments, so it is dispatched before any context is built.
///
/// # Errors
///
/// Fails in the `usage` stage while the command is not implemented.
pub(crate) fn agent(_args: &AgentArgs) -> Result<()> {
    Err(not_implemented())
}

fn not_implemented() -> Error {
    Error::new(Stage::Usage, "not implemented yet")
        .with_fix("use a droidless release that has this command")
}
