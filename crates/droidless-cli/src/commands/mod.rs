//! The command handlers.

use droidless_core::Result;

use crate::cli::{
    AppsCommand, AuthCommand, CloudCommand, Commands, DeveloperCommand, SecretsCommand,
    ServiceAccountCommand, TracksCommand,
};
use crate::context::Context;

mod agent;
mod api;
mod apps;
mod auth;
mod cloud;
mod developer;
mod secrets;
mod session;
mod tracks;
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
        Commands::Auth(auth) => match &auth.command {
            AuthCommand::ServiceAccount(command) => match command {
                ServiceAccountCommand::Import(args) => auth::import(context, args),
                ServiceAccountCommand::List => auth::list(context),
                ServiceAccountCommand::Create(args) => auth::create(context, args),
                ServiceAccountCommand::Revoke(args) => auth::revoke(context, args),
            },
            AuthCommand::Status => auth::status(context),
        },
        Commands::Developer(developer) => match &developer.command {
            DeveloperCommand::Use(args) => developer::use_developer(context, args),
        },
        Commands::Cloud(cloud) => match &cloud.command {
            CloudCommand::Bootstrap(args) => cloud::bootstrap(context, args),
        },
        Commands::Api(args) => api::api(context, args),
        Commands::Apps(apps) => match &apps.command {
            AppsCommand::List => apps::list(context),
            AppsCommand::Show => apps::show(context),
            AppsCommand::Update(args) => apps::update(context, args),
        },
        Commands::Tracks(tracks) => match &tracks.command {
            TracksCommand::List => tracks::list(context),
            TracksCommand::Show(args) => tracks::show(context, args),
            TracksCommand::Create(args) => tracks::create(context, args),
        },
        Commands::Agent(args) => agent(args),
    }
}
