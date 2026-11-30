//! The command handlers. Each is stubbed until its task lands.

use droidless_core::{Error, Result, Stage};

use crate::cli::{AgentArgs, Commands, SecretsCommand};
use crate::context::Context;

mod secrets;

/// Run a parsed command.
///
/// # Errors
///
/// Fails in the `usage` stage while the command is not implemented.
pub(crate) fn run(command: &Commands, context: &mut Context<'_>) -> Result<()> {
    match command {
        Commands::Store(store) => match &store.command {
            SecretsCommand::Status => secrets::status(context),
            SecretsCommand::List => secrets::list(context),
            SecretsCommand::Init(args) => secrets::init(context, args),
            SecretsCommand::Passwd(args) => secrets::passwd(context, args),
            SecretsCommand::Import(args) => secrets::import(context, args),
            SecretsCommand::Export(args) => secrets::export(context, args),
            SecretsCommand::Rm(args) => secrets::rm(context, args),
            SecretsCommand::Migrate(args) => secrets::migrate(context, args),
        },
        Commands::Unlock(_) | Commands::Lock | Commands::Session(_) => Err(not_implemented()),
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

pub(super) fn not_implemented() -> Error {
    Error::new(Stage::Usage, "not implemented yet")
        .with_fix("use a droidless release that has this command")
}
