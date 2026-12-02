//! The command handlers.

use droidless_build::{FileRecord, Partial, StageName, StageRecord};
use droidless_core::{Error, Result, fs, rfc3339};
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
mod build;
mod builds;
mod check;
mod clean;
mod cloud;
mod developer;
mod inspect;
mod live_check;
mod next_build;
mod prepare;
mod provision;
mod release;
mod reviews;
mod run;
mod secrets;
mod session;
mod setup;
mod sign;
mod signing;
mod store;
mod testers;
mod testing;
mod tracks;
mod unlock;
mod upload;
mod users;

pub(crate) use agent::agent;
pub(crate) use sign::jdk_major;

/// What a stage of the pipeline did: its human line and its JSON, which its own command shows
/// as its result and `run` gathers.
#[derive(Debug)]
pub(crate) struct StageOutcome {
    pub(crate) stage: StageName,
    pub(crate) human: String,
    pub(crate) json: serde_json::Value,
}

impl StageOutcome {
    /// Shows the outcome as the command's result.
    ///
    /// # Errors
    ///
    /// Fails when the result cannot be written.
    fn show(self, context: &mut Context<'_>) -> Result<()> {
        context.ui.result(&self.human, &self.json)
    }
}

/// The record of a stage that ran from `started` to now (D15).
fn stage_record(
    context: &Context<'_>,
    stage: StageName,
    started: &str,
    input: Option<FileRecord>,
    output: Option<FileRecord>,
) -> StageRecord {
    StageRecord {
        stage,
        droidless: env!("CARGO_PKG_VERSION").to_owned(),
        started_at: started.to_owned(),
        finished_at: rfc3339(context.seams.clock.now()),
        input,
        output,
    }
}

/// Runs `work` in a started stage, and removes the stage's `.partial` directory when it fails, so
/// a failed stage leaves no directory behind.
fn in_stage<T>(partial: &Partial, work: impl FnOnce() -> Result<T>) -> Result<T> {
    let done = work();
    if done.is_err() {
        // The stage's own error is the one to show; a directory that cannot be removed now is
        // removed when the stage starts again.
        drop(fs::remove_tree(partial.path()));
    }
    done
}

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
        Commands::Prepare(args) => prepare::prepare(context, args),
        Commands::Build(args) => build::build(context, args),
        Commands::Check(args) => check::check(context, args),
        Commands::Sign(args) => sign::sign(context, args),
        Commands::Upload(args) => upload::upload(context, args),
        Commands::Run(args) => run::pipeline(context, args),
        Commands::Inspect(args) => inspect::inspect(context, args),
        Commands::Clean(args) => clean::clean(context, args),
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
