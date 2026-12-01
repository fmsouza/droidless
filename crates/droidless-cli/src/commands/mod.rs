//! The command handlers.

use droidless_core::{Error, Result};
use droidless_store::Rollout;

use crate::cli::{
    AppsCommand, AuthCommand, BuildsCommand, BuildsSymbolsCommand, CloudCommand, Commands,
    DataSafetyCommand, DeveloperCommand, GrantsCommand, ListingCommand, ProvisionCommand,
    ReleaseCommand, ReviewsCommand, RolloutCommand, SecretsCommand, ServiceAccountCommand,
    SigningCommand, TestersCommand, TestingCommand, TracksCommand, UploadKeyCommand, UsersCommand,
};
use crate::context::Context;

mod agent;
mod api;
mod apps;
mod auth;
mod builds;
mod cloud;
mod developer;
mod live_check;
mod next_build;
mod provision;
mod release;
mod reviews;
mod secrets;
mod session;
mod setup;
mod signing;
mod store;
mod testers;
mod testing;
mod tracks;
mod unlock;
mod upload;
mod users;

pub(crate) use agent::agent;

/// `text` when it is one email address: one `@`, no whitespace, no `/`; otherwise the caller's
/// own refusal, worded for what it asked for.
///
/// # Errors
///
/// Fails with `refusal`'s error when `text` is not an address.
pub(super) fn address(text: &str, refusal: impl FnOnce() -> Error) -> Result<&str> {
    let one_at = text.matches('@').count() == 1;
    if one_at && !text.contains('/') && !text.chars().any(char::is_whitespace) {
        Ok(text)
    } else {
        Err(refusal())
    }
}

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
        Commands::Testers(testers) => match &testers.command {
            TestersCommand::List(args) => testers::list(context, args),
            TestersCommand::Add(args) => testers::add(context, args),
            TestersCommand::Remove(args) => testers::remove(context, args),
        },
        Commands::Users(users) => match &users.command {
            UsersCommand::List => users::list(context),
            UsersCommand::Show(args) => users::show(context, args),
            UsersCommand::Invite(args) => users::invite(context, args),
            UsersCommand::Update(args) => users::update(context, args),
            UsersCommand::Remove(args) => users::remove(context, args),
            UsersCommand::Grants(grants) => match &grants.command {
                GrantsCommand::Set(args) => users::grants_set(context, args),
                GrantsCommand::Remove(args) => users::grants_remove(context, args),
            },
        },
        Commands::Builds(builds) => match &builds.command {
            BuildsCommand::List => builds::list(context),
            BuildsCommand::Show(args) => builds::show(context, args),
            BuildsCommand::Wait(args) => builds::wait(context, args),
            BuildsCommand::Download(args) => builds::download(context, args),
            BuildsCommand::Symbols(symbols) => match &symbols.command {
                BuildsSymbolsCommand::Upload(args) => builds::upload_symbols(context, args),
            },
        },
        Commands::Reviews(reviews) => match &reviews.command {
            ReviewsCommand::List(args) => reviews::list(context, args),
            ReviewsCommand::Show(args) => reviews::show(context, args),
            ReviewsCommand::Reply(args) => reviews::reply(context, args),
        },
        Commands::Provision(provision) => match &provision.command {
            ProvisionCommand::Plan => provision::plan(context),
            ProvisionCommand::Apply(args) => provision::apply(context, args),
        },
        Commands::Listing(listing) => match &listing.command {
            ListingCommand::Validate(args) => store::validate(context, args),
            ListingCommand::Push(args) => store::push(context, args),
            ListingCommand::Pull(args) => store::pull(context, args),
            ListingCommand::DataSafety(command) => match command {
                DataSafetyCommand::Pull(args) => store::data_safety_pull(context, args),
                DataSafetyCommand::Push(dry) => store::data_safety_push(context, dry),
            },
        },
        Commands::Upload(args) => upload::upload(context, args),
        Commands::Testing(testing) => match &testing.command {
            TestingCommand::Share(args) => testing::share(context, args),
        },
        Commands::Release(release) => match &release.command {
            ReleaseCommand::Create(args) => release::create(context, args),
            ReleaseCommand::Promote(args) => release::promote(context, args),
            ReleaseCommand::Notes(args) => release::notes(context, args),
            ReleaseCommand::Status(args) => release::status(context, args),
            ReleaseCommand::Submit(args) => release::submit(context, args),
            ReleaseCommand::Rollout(rollout) => match &rollout.command {
                RolloutCommand::Set(args) => release::rollout_set(context, args),
                RolloutCommand::Halt(target) => release::rollout(context, target, Rollout::Halt),
                RolloutCommand::Resume(target) => {
                    release::rollout(context, target, Rollout::Resume)
                }
                RolloutCommand::Complete(target) => {
                    release::rollout(context, target, Rollout::Complete)
                }
            },
        },
        Commands::NextBuild => next_build::next_build(context),
        Commands::Setup(args) => setup::setup(context, args),
        Commands::Signing(signing) => match &signing.command {
            SigningCommand::UploadKey(command) => match command {
                UploadKeyCommand::Create(args) => signing::create(context, args),
                UploadKeyCommand::Import(args) => signing::import(context, args),
                UploadKeyCommand::Show(args) => signing::show(context, args),
                UploadKeyCommand::Export(args) => signing::export(context, args),
            },
            SigningCommand::Enroll(args) => signing::enroll(context, args),
            SigningCommand::Rotate(args) => signing::rotate(context, args),
        },
        Commands::LiveCheck => live_check::live_check(context),
        Commands::Agent(args) => agent(args),
    }
}
