//! The command handlers.

use std::borrow::Cow;
use std::path::Path;

use droidless_build::{FileRecord, Partial, StageName, StageRecord, WorkCopyLock, lock_work_copy};
use droidless_core::{Error, Result, Stage, fs, rfc3339};
use droidless_store::{Rollout, WebStep};
use droidless_sys::cleanup::{FileGuard, remove_on_signal};

use crate::cli::{
    AcknowledgeKind, AppsCommand, AuthCommand, BuildsCommand, BuildsSymbolsCommand, CloudCommand,
    Commands, DataSafetyCommand, DeveloperCommand, DeviceTiersCommand, ErrorsCommand,
    GrantsCommand, InboxCommand, IntegrityCommand, ListingCommand, NotificationsCommand,
    OffersCommand, OrdersCommand, PricingCommand, ProductsCommand, ProvisionCommand, PurchaseKind,
    PurchasesCommand, RecoveryCommand, ReleaseCommand, ReleaseReviewCommand, ReportsCommand,
    ReviewsCommand, RolloutCommand, SecretsCommand, ServiceAccountCommand, SigningCommand,
    SubscriptionsCommand, TestersCommand, TestersListsCommand, TestingCommand, TracksCommand,
    TracksCountriesCommand, UploadKeyCommand, UsersCommand, VitalsCommand, VoidedCommand,
};
use crate::context::Context;

mod agent;
mod api;
mod apps;
mod auth;
mod build;
mod builds;
mod catalog;
mod check;
mod clean;
mod cloud;
mod countries;
mod developer;
mod device_tiers;
mod email_lists;
mod errors;
mod inbox;
mod inspect;
mod integrity;
mod live_check;
mod next_build;
mod notifications;
mod offers;
mod orders;
mod prepare;
mod pricing;
mod products;
mod promo_codes;
mod provision;
mod purchases;
mod recovery;
mod release;
mod release_review;
mod reports;
mod reviews;
mod run;
mod secrets;
mod session;
mod setup;
mod sign;
mod signing;
mod store;
mod subscriptions;
mod testers;
mod testing;
mod tracks;
mod unlock;
mod upload;
mod users;
mod vitals;
mod voided;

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

/// The work copy's lock, which a prepare, a build and a clean of an overlay hold while they run
/// (D3); also removed if droidless is killed by a signal it can handle, so an interrupted run does
/// not refuse the next one. Only a kill that cannot be handled leaves it (D3's fix says to remove
/// it).
#[derive(Debug)]
struct HeldLock {
    /// Dropped first: it removes the file.
    _lock: WorkCopyLock,
    /// Dropped after the file is gone, so a signal between the two finds it gone.
    _guard: FileGuard,
}

impl HeldLock {
    /// Takes the lock of the work copy at `work`, then registers it. Registered only once taken,
    /// so a signal never removes the lock of another droidless.
    ///
    /// # Errors
    ///
    /// Fails as [`lock_work_copy`] does, and in the `prepare` stage when the signal cleanup holds
    /// too many files.
    fn take(work: &Path) -> Result<Self> {
        let lock = lock_work_copy(work)?;
        let guard = remove_on_signal(lock.path()).map_err(|e| {
            Error::new(
                Stage::Prepare,
                format!(
                    "cannot have {} removed if droidless is killed: {e}",
                    lock.path().display()
                ),
            )
            .with_fix("report this")
        })?;
        Ok(Self {
            _lock: lock,
            _guard: guard,
        })
    }
}

/// A checklist step as lines for a person: `  {title}, starting at {console}:`, its numbered
/// steps, and how droidless sees it done.
pub(super) fn checklist_lines(step: &WebStep) -> String {
    let mut text = format!("  {}, starting at {}:", step.title, step.console);
    for (number, line) in step.steps.iter().enumerate() {
        text.push_str(&format!("\n    {}. {line}", number + 1));
    }
    if let Some(verify) = &step.verify {
        text.push_str(&format!("\n  Done when {verify}."));
    }
    text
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
/// Fails as the command does, its resume hints naming the command's own `--project`, `--app`,
/// `--config` and `--docker` (see [`resumed_alike`]).
pub(crate) fn run(command: &Commands, context: &mut Context<'_>) -> Result<()> {
    let project = context.global.project.clone();
    let app = context.global.app.clone();
    let config = context.global.config.clone();
    let docker = docker_of(command);
    dispatch(command, context).map_err(|error| {
        let resume = Resume {
            project: project.as_deref(),
            app: app.as_deref(),
            config: config.as_deref(),
            docker,
        };
        resumed_alike(error, &resume)
    })
}

/// Whether `command` runs its tools in Docker.
fn docker_of(command: &Commands) -> bool {
    match command {
        Commands::Prepare(args) => args.docker,
        Commands::Build(args) => args.docker,
        Commands::Sign(args) => args.docker,
        Commands::Run(args) => args.docker,
        _ => false,
    }
}

/// `error` with `permission`, the Play Console permission a call needs, added to its fix when
/// Google answered 403; any other error as it is. Its stage, cause and status are kept.
pub(super) fn with_403_fix(error: Error, permission: &str) -> Error {
    if error.status() != Some(403) {
        return error;
    }
    let fix = match error.fix() {
        Some(fix) => format!("{fix}; {permission}"),
        None => permission.to_owned(),
    };
    Error::new(error.stage(), error.cause())
        .with_fix(fix)
        .with_status(403)
}

/// The options of a run that its resume hints repeat (M9 D28).
struct Resume<'a> {
    project: Option<&'a Path>,
    app: Option<&'a str>,
    config: Option<&'a Path>,
    docker: bool,
}

/// `text` as one POSIX shell word: unchanged when every character is in `A-Za-z0-9_@%+=:,./-`,
/// else in single quotes with each `'` written `'\''`.
pub(crate) fn shell_word(text: &str) -> Cow<'_, str> {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c);
    if !text.is_empty() && text.chars().all(plain) {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(format!("'{}'", text.replace('\'', "'\\''")))
    }
}

/// `error` with each resume hint of its fix, `droidless run --from <stage>`, naming the run's
/// `--project`, `--app`, `--config` and, when it ran in Docker, `--docker` (in that order, each
/// value a shell word), so the hint followed as it is printed resumes the same project in the
/// same mode. The one place a hint gets them: every hint is written as
/// `droidless run --from <stage>`, or `droidless run --docker --from <stage>` where a Docker run
/// must be prepared again in Docker (M8 D13). Its stage and status are kept.
fn resumed_alike(error: Error, resume: &Resume<'_>) -> Error {
    let mut options = String::new();
    if let Some(dir) = resume.project {
        options.push_str(" --project ");
        options.push_str(&shell_word(&dir.display().to_string()));
    }
    if let Some(package) = resume.app {
        options.push_str(" --app ");
        options.push_str(&shell_word(package));
    }
    if let Some(file) = resume.config {
        options.push_str(" --config ");
        options.push_str(&shell_word(&file.display().to_string()));
    }
    if resume.docker {
        options.push_str(" --docker");
    }
    let Some(fix) = error.fix().filter(|_| !options.is_empty()) else {
        return error;
    };
    let resumed = format!("{RESUME}{options} --from ");
    let mut fix = fix.replace(&format!("{RESUME} --from "), &resumed);
    if resume.docker {
        fix = fix.replace(&format!("{RESUME} --docker --from "), &resumed);
    }
    error.with_fix(fix)
}

/// The start of every resume hint.
const RESUME: &str = "droidless run";

/// Run a parsed command, as [`run()`] does but for its hints.
fn dispatch(command: &Commands, context: &mut Context<'_>) -> Result<()> {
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
            AuthCommand::Login => auth::login(context),
            AuthCommand::Logout => auth::logout(context),
            AuthCommand::Status(args) => auth::status(context, args),
        },
        Commands::Developer(developer) => match &developer.command {
            DeveloperCommand::Use(args) => developer::use_developer(context, args),
        },
        Commands::Cloud(cloud) => match &cloud.command {
            CloudCommand::Bootstrap(args) => cloud::bootstrap(context, args),
        },
        Commands::Api(args) => api::api(context, args),
        Commands::Apps(apps) => match &apps.command {
            AppsCommand::List(args) => apps::list(context, args),
            AppsCommand::Show => apps::show(context),
            AppsCommand::Update(args) => apps::update(context, args),
            AppsCommand::Create(args) => apps::create(context, args),
        },
        Commands::Tracks(tracks) => match &tracks.command {
            TracksCommand::List => tracks::list(context),
            TracksCommand::Show(args) => tracks::show(context, args),
            TracksCommand::Create(args) => tracks::create(context, args),
            TracksCommand::Countries(countries) => match &countries.command {
                TracksCountriesCommand::Show(args) => countries::show(context, args),
                TracksCountriesCommand::Set(args) => countries::set(context, args),
            },
        },
        Commands::Testers(testers) => match &testers.command {
            TestersCommand::List(args) => testers::list(context, args),
            TestersCommand::Add(args) => testers::add(context, args),
            TestersCommand::Remove(args) => testers::remove(context, args),
            TestersCommand::Lists(lists) => match &lists.command {
                TestersListsCommand::List => email_lists::list(context),
                TestersListsCommand::Create(args) => email_lists::create(context, args),
                TestersListsCommand::Update(args) => email_lists::update(context, args),
            },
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
        Commands::Products(products) => match &products.command {
            ProductsCommand::List => products::list(context),
            ProductsCommand::Show(args) => products::show(context, args),
            ProductsCommand::Activate(args) => products::activate(context, args),
            ProductsCommand::Deactivate(args) => products::deactivate(context, args),
            ProductsCommand::Delete(args) => products::delete(context, args),
        },
        Commands::Subscriptions(subscriptions) => match &subscriptions.command {
            SubscriptionsCommand::List => subscriptions::list(context),
            SubscriptionsCommand::Show(args) => subscriptions::show(context, args),
            SubscriptionsCommand::Activate(args) => subscriptions::activate(context, args),
            SubscriptionsCommand::Deactivate(args) => subscriptions::deactivate(context, args),
            SubscriptionsCommand::Delete(args) => subscriptions::delete(context, args),
        },
        Commands::Offers(offers) => match &offers.command {
            OffersCommand::List(args) => offers::list(context, args),
            OffersCommand::Show(args) => offers::show(context, args),
            OffersCommand::Activate(args) => offers::activate(context, args),
            OffersCommand::Deactivate(args) => offers::deactivate(context, args),
            OffersCommand::Delete(args) => offers::delete(context, args),
        },
        Commands::Orders(orders) => match &orders.command {
            OrdersCommand::Show(args) => orders::show(context, args),
            OrdersCommand::Refund(args) => orders::refund(context, args),
        },
        Commands::Purchases(purchases) => match &purchases.command {
            PurchasesCommand::Show(show) => match show.kind {
                PurchaseKind::Product => purchases::show_product(context),
                PurchaseKind::Subscription => purchases::show_subscription(context),
            },
            PurchasesCommand::Acknowledge(acknowledge) => match &acknowledge.kind {
                AcknowledgeKind::Product(args) => purchases::acknowledge_product(context, args),
                AcknowledgeKind::Subscription(args) => {
                    purchases::acknowledge_subscription(context, args)
                }
            },
            PurchasesCommand::Consume(args) => purchases::consume(context, args),
            PurchasesCommand::Revoke(args) => purchases::revoke(context, args),
            PurchasesCommand::Defer(args) => purchases::defer(context, args),
        },
        Commands::Voided(voided) => match &voided.command {
            VoidedCommand::List(args) => voided::list(context, args),
        },
        Commands::Recovery(recovery) => match &recovery.command {
            RecoveryCommand::List(args) => recovery::list(context, args),
            RecoveryCommand::Create(args) => recovery::create(context, args),
            RecoveryCommand::Deploy(args) => recovery::deploy(context, args),
            RecoveryCommand::Cancel(args) => recovery::cancel(context, args),
        },
        Commands::DeviceTiers(tiers) => match &tiers.command {
            DeviceTiersCommand::List => device_tiers::list(context),
            DeviceTiersCommand::Show(args) => device_tiers::show(context, args),
            DeviceTiersCommand::Create(args) => device_tiers::create(context, args),
        },
        Commands::Notifications(notifications) => match &notifications.command {
            NotificationsCommand::Setup(args) => notifications::setup(context, args),
        },
        Commands::PromoCodes => promo_codes::checklist(context),
        Commands::Integrity(integrity) => match &integrity.command {
            IntegrityCommand::Show => integrity::show(context),
            IntegrityCommand::Link => integrity::link(context),
        },
        Commands::Inbox(inbox) => match &inbox.command {
            InboxCommand::List => inbox::list(context),
            InboxCommand::Show(args) => inbox::show(context, args),
        },
        Commands::Vitals(vitals) => match &vitals.command {
            VitalsCommand::Query(args) => vitals::query(context, args),
            VitalsCommand::Freshness(args) => vitals::freshness(context, args),
            VitalsCommand::Anomalies => vitals::anomalies(context),
        },
        Commands::Errors(errors) => match &errors.command {
            ErrorsCommand::Issues(args) => errors::issues(context, args),
            ErrorsCommand::Reports(args) => errors::reports(context, args),
        },
        Commands::Reports(reports) => match &reports.command {
            ReportsCommand::List(args) => reports::list(context, args),
            ReportsCommand::Download(args) => reports::download(context, args),
        },
        Commands::Pricing(pricing) => match &pricing.command {
            PricingCommand::Convert(args) => pricing::convert(context, args),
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
            ReleaseCommand::Review(review) => match &review.command {
                ReleaseReviewCommand::Status => release_review::status(context),
                ReleaseReviewCommand::Send(args) => release_review::send(context, args),
            },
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
        Commands::LiveCheck(args) => live_check::live_check(context, args),
        Commands::Agent(args) => agent(args),
    }
}

#[cfg(test)]
#[path = "mod_test.rs"]
mod tests;
