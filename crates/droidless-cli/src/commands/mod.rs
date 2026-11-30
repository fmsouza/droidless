//! The command handlers.

use droidless_core::Result;

use crate::cli::{Commands, SecretsCommand};
use crate::context::Context;

mod agent;
mod secrets;
mod session;
mod unlock;

pub(crate) use agent::agent;

/// Run a parsed command.
///
/// # Errors
///
/// Fails as the command does.
pub(crate) fn run(command: &Commands, context: &mut Context<'_>) -> Result<()> {
    match command {
        Commands::Store(store) => match &store.command {
            SecretsCommand::Status => secrets::status(context),
            SecretsCommand::List(args) => secrets::list(context, args),
            SecretsCommand::Init(args) => secrets::init(context, args),
            SecretsCommand::Passwd(args) => secrets::passwd(context, args),
            SecretsCommand::Import(args) => secrets::import(context, args),
            SecretsCommand::Export(args) => secrets::export(context, args),
            SecretsCommand::Rm(args) => secrets::rm(context, args),
            SecretsCommand::Migrate(args) => secrets::migrate(context, args),
        },
        Commands::Unlock(args) => unlock::unlock(context, args),
        Commands::Lock => unlock::lock(context),
        Commands::Session(args) => session::session(context, args),
        Commands::Agent(args) => agent(args),
    }
}
