//! Whether each command may ask the user something. A command that never asks
//! runs as if `--no-input` were given.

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Prompts {
    /// The command never asks.
    Never,
    /// The command may ask, unless `--yes`, `--no-input` or no terminal says otherwise.
    MayAsk,
}

/// Every command, by its path (the words that name it, joined by one space).
/// `registry_test.rs` fails when a command of the tree is missing here.
pub(crate) const REGISTRY: &[(&str, Prompts)] = &[
    ("secrets status", Prompts::Never),
    ("secrets list", Prompts::Never),
    ("secrets init", Prompts::MayAsk),
    ("secrets passwd", Prompts::MayAsk),
    ("secrets import", Prompts::MayAsk),
    ("secrets export", Prompts::MayAsk),
    ("secrets rm", Prompts::MayAsk),
    ("secrets migrate", Prompts::MayAsk),
    ("unlock", Prompts::MayAsk),
    ("lock", Prompts::Never),
    ("session", Prompts::MayAsk),
    ("auth service-account import", Prompts::MayAsk),
    ("auth service-account list", Prompts::Never),
    ("auth service-account create", Prompts::MayAsk),
    ("auth service-account revoke", Prompts::MayAsk),
    ("auth login", Prompts::MayAsk),
    ("auth logout", Prompts::Never),
    ("auth status", Prompts::Never),
    ("developer use", Prompts::Never),
    ("cloud bootstrap", Prompts::MayAsk),
    ("api", Prompts::MayAsk),
    ("apps list", Prompts::MayAsk),
    ("apps show", Prompts::MayAsk),
    ("apps update", Prompts::MayAsk),
    ("apps create", Prompts::MayAsk),
    ("tracks list", Prompts::MayAsk),
    ("tracks show", Prompts::MayAsk),
    ("tracks create", Prompts::MayAsk),
    ("tracks countries show", Prompts::MayAsk),
    ("tracks countries set", Prompts::MayAsk),
    ("testers list", Prompts::MayAsk),
    ("testers add", Prompts::MayAsk),
    ("testers remove", Prompts::MayAsk),
    ("testers lists list", Prompts::Never),
    ("testers lists create", Prompts::MayAsk),
    ("testers lists update", Prompts::MayAsk),
    ("users list", Prompts::MayAsk),
    ("users show", Prompts::MayAsk),
    ("users invite", Prompts::MayAsk),
    ("users update", Prompts::MayAsk),
    ("users remove", Prompts::MayAsk),
    ("users grants set", Prompts::MayAsk),
    ("users grants remove", Prompts::MayAsk),
    ("reviews list", Prompts::MayAsk),
    ("reviews show", Prompts::MayAsk),
    ("reviews reply", Prompts::MayAsk),
    ("products list", Prompts::MayAsk),
    ("products show", Prompts::MayAsk),
    ("products activate", Prompts::MayAsk),
    ("products deactivate", Prompts::MayAsk),
    ("products delete", Prompts::MayAsk),
    ("subscriptions list", Prompts::MayAsk),
    ("subscriptions show", Prompts::MayAsk),
    ("subscriptions activate", Prompts::MayAsk),
    ("subscriptions deactivate", Prompts::MayAsk),
    ("subscriptions delete", Prompts::MayAsk),
    ("offers list", Prompts::MayAsk),
    ("offers show", Prompts::MayAsk),
    ("offers activate", Prompts::MayAsk),
    ("offers deactivate", Prompts::MayAsk),
    ("offers delete", Prompts::MayAsk),
    ("pricing convert", Prompts::MayAsk),
    ("orders show", Prompts::MayAsk),
    ("orders refund", Prompts::MayAsk),
    ("purchases show product", Prompts::MayAsk),
    ("purchases show subscription", Prompts::MayAsk),
    ("purchases acknowledge product", Prompts::MayAsk),
    ("purchases acknowledge subscription", Prompts::MayAsk),
    ("purchases consume", Prompts::MayAsk),
    ("purchases revoke", Prompts::MayAsk),
    ("purchases defer", Prompts::MayAsk),
    ("voided list", Prompts::MayAsk),
    ("recovery list", Prompts::MayAsk),
    ("recovery create", Prompts::MayAsk),
    ("recovery deploy", Prompts::MayAsk),
    ("recovery cancel", Prompts::MayAsk),
    ("device-tiers list", Prompts::MayAsk),
    ("device-tiers show", Prompts::MayAsk),
    ("device-tiers create", Prompts::MayAsk),
    ("notifications setup", Prompts::MayAsk),
    ("promo-codes", Prompts::Never),
    ("integrity show", Prompts::Never),
    ("integrity link", Prompts::Never),
    ("inbox list", Prompts::Never),
    ("inbox show", Prompts::Never),
    ("vitals query", Prompts::MayAsk),
    ("vitals freshness", Prompts::MayAsk),
    ("vitals anomalies", Prompts::MayAsk),
    ("errors issues", Prompts::MayAsk),
    ("errors reports", Prompts::MayAsk),
    ("reports list", Prompts::MayAsk),
    ("reports download", Prompts::MayAsk),
    ("builds list", Prompts::MayAsk),
    ("builds show", Prompts::MayAsk),
    ("builds wait", Prompts::MayAsk),
    ("builds download", Prompts::MayAsk),
    ("builds symbols upload", Prompts::MayAsk),
    ("provision plan", Prompts::MayAsk),
    ("provision apply", Prompts::MayAsk),
    ("store validate", Prompts::Never),
    ("store push", Prompts::MayAsk),
    ("store pull", Prompts::MayAsk),
    ("store data-safety pull", Prompts::Never),
    ("store data-safety push", Prompts::MayAsk),
    ("prepare", Prompts::Never),
    ("build", Prompts::MayAsk),
    ("check", Prompts::Never),
    ("sign", Prompts::MayAsk),
    ("upload", Prompts::MayAsk),
    ("run", Prompts::MayAsk),
    ("inspect", Prompts::Never),
    ("clean", Prompts::MayAsk),
    ("testing share", Prompts::MayAsk),
    ("release create", Prompts::MayAsk),
    ("release promote", Prompts::MayAsk),
    ("release notes", Prompts::MayAsk),
    ("release status", Prompts::MayAsk),
    ("release submit", Prompts::MayAsk),
    ("release review status", Prompts::Never),
    ("release review send", Prompts::MayAsk),
    ("release rollout set", Prompts::MayAsk),
    ("release rollout halt", Prompts::MayAsk),
    ("release rollout resume", Prompts::MayAsk),
    ("release rollout complete", Prompts::MayAsk),
    ("next-build", Prompts::MayAsk),
    ("setup", Prompts::MayAsk),
    ("signing upload-key create", Prompts::MayAsk),
    ("signing upload-key import", Prompts::MayAsk),
    ("signing upload-key show", Prompts::Never),
    ("signing upload-key export", Prompts::MayAsk),
    ("signing enroll", Prompts::MayAsk),
    ("signing rotate", Prompts::MayAsk),
    ("live-check", Prompts::MayAsk),
    ("__agent", Prompts::Never),
];

/// The registry path of a parsed command.
pub(crate) fn path_of(command: &Commands) -> &'static str {
    match command {
        Commands::Store(store) => match store.command {
            SecretsCommand::Status => "secrets status",
            SecretsCommand::List(_) => "secrets list",
            SecretsCommand::Init(_) => "secrets init",
            SecretsCommand::Passwd(_) => "secrets passwd",
            SecretsCommand::Import(_) => "secrets import",
            SecretsCommand::Export(_) => "secrets export",
            SecretsCommand::Rm(_) => "secrets rm",
            SecretsCommand::Migrate(_) => "secrets migrate",
        },
        Commands::Unlock(_) => "unlock",
        Commands::Lock => "lock",
        Commands::Session(_) => "session",
        Commands::Auth(auth) => match &auth.command {
            AuthCommand::ServiceAccount(command) => match command {
                ServiceAccountCommand::Import(_) => "auth service-account import",
                ServiceAccountCommand::List => "auth service-account list",
                ServiceAccountCommand::Create(_) => "auth service-account create",
                ServiceAccountCommand::Revoke(_) => "auth service-account revoke",
            },
            AuthCommand::Login => "auth login",
            AuthCommand::Logout => "auth logout",
            AuthCommand::Status(_) => "auth status",
        },
        Commands::Developer(developer) => match developer.command {
            DeveloperCommand::Use(_) => "developer use",
        },
        Commands::Cloud(cloud) => match cloud.command {
            CloudCommand::Bootstrap(_) => "cloud bootstrap",
        },
        Commands::Api(_) => "api",
        Commands::Apps(apps) => match apps.command {
            AppsCommand::List(_) => "apps list",
            AppsCommand::Show => "apps show",
            AppsCommand::Update(_) => "apps update",
            AppsCommand::Create(_) => "apps create",
        },
        Commands::Tracks(tracks) => match &tracks.command {
            TracksCommand::List => "tracks list",
            TracksCommand::Show(_) => "tracks show",
            TracksCommand::Create(_) => "tracks create",
            TracksCommand::Countries(countries) => match &countries.command {
                TracksCountriesCommand::Show(_) => "tracks countries show",
                TracksCountriesCommand::Set(_) => "tracks countries set",
            },
        },
        Commands::Testers(testers) => match &testers.command {
            TestersCommand::List(_) => "testers list",
            TestersCommand::Add(_) => "testers add",
            TestersCommand::Remove(_) => "testers remove",
            TestersCommand::Lists(lists) => match &lists.command {
                TestersListsCommand::List => "testers lists list",
                TestersListsCommand::Create(_) => "testers lists create",
                TestersListsCommand::Update(_) => "testers lists update",
            },
        },
        Commands::Users(users) => match &users.command {
            UsersCommand::List => "users list",
            UsersCommand::Show(_) => "users show",
            UsersCommand::Invite(_) => "users invite",
            UsersCommand::Update(_) => "users update",
            UsersCommand::Remove(_) => "users remove",
            UsersCommand::Grants(grants) => match &grants.command {
                GrantsCommand::Set(_) => "users grants set",
                GrantsCommand::Remove(_) => "users grants remove",
            },
        },
        Commands::Builds(builds) => match &builds.command {
            BuildsCommand::List => "builds list",
            BuildsCommand::Show(_) => "builds show",
            BuildsCommand::Wait(_) => "builds wait",
            BuildsCommand::Download(_) => "builds download",
            BuildsCommand::Symbols(symbols) => match &symbols.command {
                BuildsSymbolsCommand::Upload(_) => "builds symbols upload",
            },
        },
        Commands::Reviews(reviews) => match reviews.command {
            ReviewsCommand::List(_) => "reviews list",
            ReviewsCommand::Show(_) => "reviews show",
            ReviewsCommand::Reply(_) => "reviews reply",
        },
        Commands::Products(products) => match products.command {
            ProductsCommand::List => "products list",
            ProductsCommand::Show(_) => "products show",
            ProductsCommand::Activate(_) => "products activate",
            ProductsCommand::Deactivate(_) => "products deactivate",
            ProductsCommand::Delete(_) => "products delete",
        },
        Commands::Subscriptions(subscriptions) => match subscriptions.command {
            SubscriptionsCommand::List => "subscriptions list",
            SubscriptionsCommand::Show(_) => "subscriptions show",
            SubscriptionsCommand::Activate(_) => "subscriptions activate",
            SubscriptionsCommand::Deactivate(_) => "subscriptions deactivate",
            SubscriptionsCommand::Delete(_) => "subscriptions delete",
        },
        Commands::Offers(offers) => match offers.command {
            OffersCommand::List(_) => "offers list",
            OffersCommand::Show(_) => "offers show",
            OffersCommand::Activate(_) => "offers activate",
            OffersCommand::Deactivate(_) => "offers deactivate",
            OffersCommand::Delete(_) => "offers delete",
        },
        Commands::Pricing(pricing) => match pricing.command {
            PricingCommand::Convert(_) => "pricing convert",
        },
        Commands::Orders(orders) => match orders.command {
            OrdersCommand::Show(_) => "orders show",
            OrdersCommand::Refund(_) => "orders refund",
        },
        Commands::Purchases(purchases) => match &purchases.command {
            PurchasesCommand::Show(show) => match show.kind {
                PurchaseKind::Product => "purchases show product",
                PurchaseKind::Subscription => "purchases show subscription",
            },
            PurchasesCommand::Acknowledge(acknowledge) => match acknowledge.kind {
                AcknowledgeKind::Product(_) => "purchases acknowledge product",
                AcknowledgeKind::Subscription(_) => "purchases acknowledge subscription",
            },
            PurchasesCommand::Consume(_) => "purchases consume",
            PurchasesCommand::Revoke(_) => "purchases revoke",
            PurchasesCommand::Defer(_) => "purchases defer",
        },
        Commands::Voided(voided) => match voided.command {
            VoidedCommand::List(_) => "voided list",
        },
        Commands::Recovery(recovery) => match recovery.command {
            RecoveryCommand::List(_) => "recovery list",
            RecoveryCommand::Create(_) => "recovery create",
            RecoveryCommand::Deploy(_) => "recovery deploy",
            RecoveryCommand::Cancel(_) => "recovery cancel",
        },
        Commands::DeviceTiers(tiers) => match tiers.command {
            DeviceTiersCommand::List => "device-tiers list",
            DeviceTiersCommand::Show(_) => "device-tiers show",
            DeviceTiersCommand::Create(_) => "device-tiers create",
        },
        Commands::Notifications(notifications) => match notifications.command {
            NotificationsCommand::Setup(_) => "notifications setup",
        },
        Commands::PromoCodes => "promo-codes",
        Commands::Integrity(integrity) => match integrity.command {
            IntegrityCommand::Show => "integrity show",
            IntegrityCommand::Link => "integrity link",
        },
        Commands::Inbox(inbox) => match inbox.command {
            InboxCommand::List => "inbox list",
            InboxCommand::Show(_) => "inbox show",
        },
        Commands::Vitals(vitals) => match vitals.command {
            VitalsCommand::Query(_) => "vitals query",
            VitalsCommand::Freshness(_) => "vitals freshness",
            VitalsCommand::Anomalies => "vitals anomalies",
        },
        Commands::Errors(errors) => match errors.command {
            ErrorsCommand::Issues(_) => "errors issues",
            ErrorsCommand::Reports(_) => "errors reports",
        },
        Commands::Reports(reports) => match reports.command {
            ReportsCommand::List(_) => "reports list",
            ReportsCommand::Download(_) => "reports download",
        },
        Commands::Provision(provision) => match provision.command {
            ProvisionCommand::Plan => "provision plan",
            ProvisionCommand::Apply(_) => "provision apply",
        },
        Commands::Listing(listing) => match listing.command {
            ListingCommand::Validate(_) => "store validate",
            ListingCommand::Push(_) => "store push",
            ListingCommand::Pull(_) => "store pull",
            ListingCommand::DataSafety(ref command) => match command {
                DataSafetyCommand::Pull(_) => "store data-safety pull",
                DataSafetyCommand::Push(_) => "store data-safety push",
            },
        },
        Commands::Prepare(_) => "prepare",
        Commands::Build(_) => "build",
        Commands::Check(_) => "check",
        Commands::Sign(_) => "sign",
        Commands::Upload(_) => "upload",
        Commands::Run(_) => "run",
        Commands::Inspect(_) => "inspect",
        Commands::Clean(_) => "clean",
        Commands::Testing(testing) => match testing.command {
            TestingCommand::Share(_) => "testing share",
        },
        Commands::Release(release) => match release.command {
            ReleaseCommand::Create(_) => "release create",
            ReleaseCommand::Promote(_) => "release promote",
            ReleaseCommand::Notes(_) => "release notes",
            ReleaseCommand::Status(_) => "release status",
            ReleaseCommand::Submit(_) => "release submit",
            ReleaseCommand::Review(ref review) => match review.command {
                ReleaseReviewCommand::Status => "release review status",
                ReleaseReviewCommand::Send(_) => "release review send",
            },
            ReleaseCommand::Rollout(ref rollout) => match rollout.command {
                RolloutCommand::Set(_) => "release rollout set",
                RolloutCommand::Halt(_) => "release rollout halt",
                RolloutCommand::Resume(_) => "release rollout resume",
                RolloutCommand::Complete(_) => "release rollout complete",
            },
        },
        Commands::NextBuild => "next-build",
        Commands::Setup(_) => "setup",
        Commands::Signing(signing) => match &signing.command {
            SigningCommand::UploadKey(command) => match command {
                UploadKeyCommand::Create(_) => "signing upload-key create",
                UploadKeyCommand::Import(_) => "signing upload-key import",
                UploadKeyCommand::Show(_) => "signing upload-key show",
                UploadKeyCommand::Export(_) => "signing upload-key export",
            },
            SigningCommand::Enroll(_) => "signing enroll",
            SigningCommand::Rotate(_) => "signing rotate",
        },
        Commands::LiveCheck(_) => "live-check",
        Commands::Agent(_) => "__agent",
    }
}

/// How a parsed command prompts. A command missing from the registry, which
/// the registry test rules out, is taken never to ask.
pub(crate) fn prompts_of(command: &Commands) -> Prompts {
    prompts_at(path_of(command))
}

/// How the command registered at `path` prompts; `Never` for a path not registered.
pub(crate) fn prompts_at(path: &str) -> Prompts {
    REGISTRY
        .iter()
        .find(|(registered, _)| *registered == path)
        .map_or(Prompts::Never, |(_, prompts)| *prompts)
}

#[cfg(test)]
#[path = "registry_test.rs"]
mod tests;
