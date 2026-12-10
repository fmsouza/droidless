//! The command line: the shared options every command accepts, and the commands.

use std::path::PathBuf;

use droidless_build::StageName;
use droidless_core::{Error, Result, Stage};
use droidless_manifest::{MAX_VERSION_CODE, ProjectFile};
use droidless_play::{CommitOptions, IfInReview};
use droidless_store::{Wanted, parse_status};

#[derive(Debug, clap::Parser)]
#[command(
    name = "droidless",
    version,
    about = "One tool for the whole life of an Android app on Google Play"
)]
pub(crate) struct Cli {
    #[command(flatten)]
    pub(crate) global: GlobalArgs,
    #[command(subcommand)]
    pub(crate) command: Commands,
}

/// Every command. A new one is registered in `registry.rs` as prompting or not.
#[derive(Debug, clap::Subcommand)]
pub(crate) enum Commands {
    /// The secret store, whichever adapter holds it
    // Named `Store`: a variant named after secrets would have to wrap a `Secret`.
    #[command(name = "secrets")]
    Store(StoreArgs),
    /// Unlock the vault once, for a terminal or a script
    Unlock(UnlockArgs),
    /// Lock the vault and stop the agent that holds it
    Lock,
    /// Run a script with the vault unlocked
    Session(SessionArgs),
    /// The service account that signs the Google Play API calls
    Auth(AuthArgs),
    /// Which developer account the commands are for
    Developer(DeveloperArgs),
    /// The Google Cloud project the service account lives in
    Cloud(CloudArgs),
    /// Call the Google Play API with the service account
    Api(ApiArgs),
    /// The apps of the developer account, and their contact details
    Apps(AppsArgs),
    /// The release tracks of an app
    Tracks(TracksArgs),
    /// The Google Groups that test a track
    Testers(TestersArgs),
    /// The people who have access to the developer account
    Users(UsersArgs),
    /// The builds Play has: bundles, APKs and what Play generated from them
    Builds(BuildsArgs),
    /// The reviews of an app, and your replies to them
    Reviews(ReviewsArgs),
    /// The one-time products of an app, read and changed on Play
    Products(ProductsArgs),
    /// The subscriptions of an app and their base plans, read and changed on Play
    Subscriptions(SubscriptionsArgs),
    /// The offers of a subscription's base plans, read and changed on Play
    Offers(OffersArgs),
    /// What Google can work out about prices
    Pricing(PricingArgs),
    /// The orders of an app, read and refunded
    Orders(OrdersArgs),
    /// A buyer's purchase, by the token piped in on standard input
    Purchases(PurchasesArgs),
    /// The purchases Google voided in the last 30 days
    Voided(VoidedArgs),
    /// The app recovery actions of an app: draft, deploy and cancel
    Recovery(RecoveryArgs),
    /// The device tier configs of an app, which can never be deleted
    #[command(name = "device-tiers")]
    DeviceTiers(DeviceTiersArgs),
    /// Real-time developer notifications: the Pub/Sub topic Play publishes to
    Notifications(NotificationsArgs),
    /// Promo codes, which only Play Console makes
    #[command(name = "promo-codes")]
    PromoCodes,
    /// Play Integrity, which only Play Console shows and links
    Integrity(IntegrityArgs),
    /// The Play Console inbox, which only Play Console shows
    Inbox(InboxArgs),
    /// Android vitals: crash, ANR and other quality metrics, read from Google
    Vitals(VitalsArgs),
    /// The error issues and reports Google groups for an app
    Errors(ErrorsArgs),
    /// Play's monthly reports, read from the developer account's Cloud Storage bucket
    Reports(ReportsArgs),
    /// Get the project ready for a build
    Prepare(PrepareArgs),
    /// Build the unsigned bundle with Gradle, with the version code droidless chooses
    Build(BuildStageArgs),
    /// Check the built bundle before it is signed
    Check(CheckArgs),
    /// Sign the checked bundle with the upload key
    Sign(SignArgs),
    /// Upload a signed bundle and release it on a testing track
    Upload(UploadArgs),
    /// Run the stages from source to Play: prepare, build, check, sign and upload
    Run(RunArgs),
    /// Read a bundle or an APK, or report what the project's build has and needs
    Inspect(InspectArgs),
    /// Remove what the build made, and with --all droidless's cache
    Clean(CleanArgs),
    /// Share builds with testers outside the tracks
    Testing(TestingArgs),
    /// Release builds that are on Play: create, promote, annotate
    Release(ReleaseArgs),
    /// The version code to build the next bundle with, from what Play holds
    #[command(name = "next-build")]
    NextBuild,
    /// What the Google account lacks for a project, and the steps that supply it
    Provision(ProvisionArgs),
    /// The Play listing, kept as files under play/
    // Named `Listing`: `Store` is `secrets`, and a variant named after secrets trips `secret-fields`.
    #[command(name = "store")]
    Listing(ListingArgs),
    /// Find, record or download the Android SDK and the JDK a build uses
    Setup(SetupArgs),
    /// The upload key that signs the bundles
    Signing(SigningArgs),
    /// Read from a real account and name what Google answers that droidless does not know
    #[command(name = "live-check", hide = true)]
    LiveCheck(LiveCheckArgs),
    /// The agent that holds the unlocked vault
    #[command(name = "__agent", hide = true)]
    Agent(AgentArgs),
}

/// `droidless live-check`
#[derive(Debug, clap::Args)]
pub(crate) struct LiveCheckArgs {
    /// Probe the Play Console's pages for drift instead of the API's answers, through Play
    /// Console's undocumented web interface; needs `--app`
    #[arg(long)]
    pub(crate) web: bool,
}

/// `droidless provision …`
#[derive(Debug, clap::Args)]
pub(crate) struct ProvisionArgs {
    #[command(subcommand)]
    pub(crate) command: ProvisionCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum ProvisionCommand {
    /// Read the account and say what the project lacks, changing nothing
    Plan,
    /// Do the steps of the plan that droidless can do itself, after one question
    ///
    /// With a Play Console session (droidless auth login), it also does the steps only Play Console
    /// offers, through Play Console's undocumented web interface: it creates the app (with --name,
    /// --language and --accept), invites the API account and saves the declarations, each read
    /// back. Without a session those steps stay manual, with their checklists.
    Apply(ProvisionApplyArgs),
}

/// `droidless provision apply`
#[derive(Debug, clap::Args)]
pub(crate) struct ProvisionApplyArgs {
    /// With a Play Console session: the name of the app to create when the developer has none with
    /// the package (with --language and --accept)
    #[arg(long)]
    pub(crate) name: Option<String>,
    /// With a Play Console session: the default language of the app to create, such as en-US
    #[arg(long, value_name = "LOCALE")]
    pub(crate) language: Option<String>,
    #[command(flatten)]
    pub(crate) kind: NewAppKind,
    #[command(flatten)]
    pub(crate) accept: AcceptArgs,
    #[command(flatten)]
    pub(crate) commit: CommitArgs,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless store …`
#[derive(Debug, clap::Args)]
pub(crate) struct ListingArgs {
    #[command(subcommand)]
    pub(crate) command: ListingCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum ListingCommand {
    /// Check play/ against Play's limits, sending nothing
    Validate(StoreValidateArgs),
    /// Send play/ to Play, showing the diff first
    ///
    /// With a Play Console session (droidless auth login), the declarations are compared and
    /// written too, through Play Console's undocumented web interface, each read back; a value
    /// droidless does not write is listed as a step to take by hand. Without a session they are
    /// left out, with a note, unless --only names them.
    Push(StorePushArgs),
    /// Write Play's listing into play/, asking before it replaces local files
    ///
    /// With a Play Console session (droidless auth login), the declarations are read into
    /// play/app.yml too, through Play Console's undocumented web interface. Without a session they
    /// are left out, with a note, unless --only names them.
    Pull(StorePullArgs),
    /// The data safety form, kept as the CSV Play Console exports
    #[command(name = "data-safety", subcommand)]
    DataSafety(DataSafetyCommand),
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum DataSafetyCommand {
    /// Copy the CSV Play Console exports into play/data-safety.csv
    ///
    /// Without --from, the Play Console session (droidless auth login) exports it, through Play
    /// Console's undocumented web interface.
    Pull(DataSafetyPullArgs),
    /// Send play/data-safety.csv to Play
    Push(DryRun),
}

/// `droidless store data-safety pull`
#[derive(Debug, clap::Args)]
pub(crate) struct DataSafetyPullArgs {
    /// A CSV exported from Play Console, in place of the session's export
    #[arg(long, value_name = "PATH")]
    pub(crate) from: Option<PathBuf>,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// The parts of the listing a store command works on.
#[derive(Debug, clap::Args)]
pub(crate) struct PartsArg {
    /// Only these parts: text, media, details, data-safety, products, subscriptions, settings,
    /// availability, pricing, declarations, custom-listings
    ///
    /// Without --only, products and subscriptions are read only when play/ holds their directory.
    #[arg(long, value_name = "PART", value_delimiter = ',')]
    pub(crate) only: Vec<String>,
}

/// `droidless store validate`
#[derive(Debug, clap::Args)]
pub(crate) struct StoreValidateArgs {
    #[command(flatten)]
    pub(crate) parts: PartsArg,
}

/// `droidless store push`
#[derive(Debug, clap::Args)]
pub(crate) struct StorePushArgs {
    #[command(flatten)]
    pub(crate) parts: PartsArg,
    /// Delete what exists only on Play
    #[arg(long)]
    pub(crate) prune: bool,
    /// List each reviewer login the Play Console already holds as a step by hand, to enter its
    /// password again
    #[arg(long)]
    pub(crate) resend_logins: bool,
    /// List the content-rating questionnaire as a step by hand although a rating is submitted
    #[arg(long)]
    pub(crate) resend_rating: bool,
    #[command(flatten)]
    pub(crate) commit: CommitArgs,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless store pull`
#[derive(Debug, clap::Args)]
pub(crate) struct StorePullArgs {
    #[command(flatten)]
    pub(crate) parts: PartsArg,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless secrets …`
#[derive(Debug, clap::Args)]
pub(crate) struct StoreArgs {
    #[command(subcommand)]
    pub(crate) command: SecretsCommand,
}

/// `droidless secrets list`
#[derive(Debug, clap::Args)]
pub(crate) struct ListArgs {
    /// List the entries of this adapter instead of the one in use
    #[arg(long, value_name = "ADAPTER")]
    pub(crate) store: Option<String>,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum SecretsCommand {
    /// Which adapter holds the secrets, and why
    Status,
    /// The names of the stored secrets
    List(ListArgs),
    /// Create the vault
    Init(DryRun),
    /// Change the vault's passphrase
    Passwd(DryRun),
    /// Store a secret from a file
    Import(ImportArgs),
    /// Write a stored secret to a file
    Export(ExportArgs),
    /// Remove a stored secret
    Rm(RmArgs),
    /// Move every secret to another adapter
    Migrate(MigrateArgs),
}

/// `droidless auth …`
#[derive(Debug, clap::Args)]
pub(crate) struct AuthArgs {
    #[command(subcommand)]
    pub(crate) command: AuthCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum AuthCommand {
    /// The service accounts kept for the developer accounts
    #[command(name = "service-account", subcommand)]
    ServiceAccount(ServiceAccountCommand),
    /// Sign in to Play Console in a browser droidless opens, for the steps only its pages offer
    ///
    /// The session it keeps is how droidless uses Play Console's undocumented web interface.
    Login,
    /// Remove the Play Console session droidless keeps
    Logout,
    /// Which credential the API calls would use, and the Play Console session
    Status(StatusArgs),
}

/// `droidless auth status`.
#[derive(Debug, clap::Args)]
pub(crate) struct StatusArgs {
    /// Also start the browser, headless, to see whether the Play Console session still works,
    /// through Play Console's undocumented web interface
    #[arg(long)]
    pub(crate) check: bool,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum ServiceAccountCommand {
    /// Store a service account's key file
    Import(SaImportArgs),
    /// The stored service accounts
    List,
    /// Make a service account and its key in a Google Cloud project
    ///
    /// With a Play Console session (droidless auth login) and --app, it ends by inviting the
    /// service account to that app through Play Console's undocumented web interface. Without
    /// them, the invitation is yours to do.
    Create(BootstrapArgs),
    /// Delete the service account's key
    Revoke(SaRevokeArgs),
}

/// `droidless auth service-account import`.
#[derive(Debug, clap::Args)]
pub(crate) struct SaImportArgs {
    /// The service account's JSON key file
    #[arg(long, value_name = "PATH")]
    pub(crate) file: PathBuf,
    /// Store it without asking Google whether it works
    #[arg(long)]
    pub(crate) no_verify: bool,
    /// Delete the file once the key is stored
    #[arg(long)]
    pub(crate) delete_file: bool,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless auth service-account revoke`.
#[derive(Debug, clap::Args)]
pub(crate) struct SaRevokeArgs {
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless cloud …`
#[derive(Debug, clap::Args)]
pub(crate) struct CloudArgs {
    #[command(subcommand)]
    pub(crate) command: CloudCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum CloudCommand {
    /// Set up the Google Cloud project, service account and access
    ///
    /// With a Play Console session (droidless auth login) and --app, it ends by inviting the
    /// service account to that app through Play Console's undocumented web interface. Without
    /// them, the invitation is yours to do.
    Bootstrap(BootstrapArgs),
}

/// `droidless cloud bootstrap` and `droidless auth service-account create`.
#[derive(Debug, clap::Args)]
pub(crate) struct BootstrapArgs {
    /// The Google Cloud project
    #[arg(long, value_name = "ID")]
    pub(crate) project_id: String,
    /// The organisation or folder to create the project in
    #[arg(long, value_name = "PARENT")]
    pub(crate) parent: Option<String>,
    /// The service account's name
    #[arg(long, value_name = "ID", default_value = "droidless")]
    pub(crate) account_id: String,
    /// Use workload identity for this GitHub repository instead of a key
    #[arg(long, value_name = "OWNER/REPO", requires = "github_repository_id")]
    pub(crate) github: Option<String>,
    /// The repository's numeric ID (gh api repos/OWNER/REPO --jq .id), which a recreated
    /// repository does not get
    #[arg(
        long,
        value_name = "ID",
        requires = "github",
        value_parser = clap::value_parser!(u64).range(1..)
    )]
    pub(crate) github_repository_id: Option<u64>,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless developer …`
#[derive(Debug, clap::Args)]
pub(crate) struct DeveloperArgs {
    #[command(subcommand)]
    pub(crate) command: DeveloperCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum DeveloperCommand {
    /// Make a developer account the default
    Use(DeveloperUseArgs),
}

/// `droidless developer use`.
#[derive(Debug, clap::Args)]
pub(crate) struct DeveloperUseArgs {
    /// The number in your Play Console URL
    #[arg(value_name = "ID")]
    pub(crate) id: String,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless api`.
#[derive(Debug, clap::Args)]
pub(crate) struct ApiArgs {
    /// The HTTP method
    #[arg(value_name = "METHOD")]
    pub(crate) method: String,
    /// The path, or the whole URL, of the request
    #[arg(value_name = "PATH")]
    pub(crate) target: String,
    /// Follow the pages of a list answer
    #[arg(long)]
    pub(crate) paginate: bool,
    /// The file whose content is the request body; `-` is standard input
    #[arg(long, value_name = "FILE")]
    pub(crate) input: Option<String>,
    /// Upload this file to an /upload/ path; --input becomes its metadata
    #[arg(long, value_name = "FILE")]
    pub(crate) upload: Option<PathBuf>,
    /// The media type of the uploaded file
    #[arg(long, value_name = "TYPE", default_value = "application/octet-stream")]
    pub(crate) content_type: String,
    /// Send the upload through a resumable session whatever its size
    #[arg(long, requires = "upload")]
    pub(crate) resumable: bool,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless apps …`
#[derive(Debug, clap::Args)]
pub(crate) struct AppsArgs {
    #[command(subcommand)]
    pub(crate) command: AppsCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum AppsCommand {
    /// The apps the account can see
    List(AppsListArgs),
    /// An app's contact details and default language
    Show,
    /// Change an app's contact details or default language
    Update(AppsUpdateArgs),
    /// Create the app record in Play Console
    ///
    /// Uses Play Console's undocumented web interface: it needs `droidless auth login` first.
    /// It checks that the package is free among your apps, ticks a declaration only when --accept
    /// names it (--yes ticks none), and asks before creating, since a Console app cannot be
    /// deleted. The default language is then set through the Play Developer API.
    Create(AppsCreateArgs),
}

/// `droidless apps list`.
#[derive(Debug, clap::Args)]
pub(crate) struct AppsListArgs {
    /// List the apps the Play Console shows, with their Console IDs, instead of the API's,
    /// through Play Console's undocumented web interface
    #[arg(long)]
    pub(crate) web: bool,
}

/// `droidless apps create`.
#[derive(Debug, clap::Args)]
pub(crate) struct AppsCreateArgs {
    /// The app's name, as Play Console and the store show it
    #[arg(long)]
    pub(crate) name: String,
    /// The app's package name, such as com.example.app
    #[arg(long, value_name = "PACKAGE")]
    pub(crate) package: String,
    /// The default language, such as en-US
    #[arg(long, value_name = "LOCALE")]
    pub(crate) language: String,
    #[command(flatten)]
    pub(crate) kind: NewAppKind,
    #[command(flatten)]
    pub(crate) accept: AcceptArgs,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// Whether a new app is a game, and whether it is paid.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct NewAppKind {
    /// Create a game rather than an app
    #[arg(long)]
    pub(crate) game: bool,
    /// Create a paid app rather than a free one (a free app cannot be made paid later)
    #[arg(long)]
    pub(crate) paid: bool,
}

/// The declarations of the create form the user accepts.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct AcceptArgs {
    /// Accept a declaration of the create form: developer-policies, play-app-signing, export-laws
    /// (repeat it, or join the names with commas)
    #[arg(long, value_name = "NAME", value_delimiter = ',')]
    pub(crate) accept: Vec<String>,
}

/// `droidless apps update`.
#[derive(Debug, clap::Args)]
pub(crate) struct AppsUpdateArgs {
    /// The support email shown on the store listing
    #[arg(long)]
    pub(crate) email: Option<String>,
    /// The website shown on the store listing
    #[arg(long)]
    pub(crate) website: Option<String>,
    /// The support phone number shown on the store listing
    #[arg(long)]
    pub(crate) phone: Option<String>,
    /// The listing's default language, such as en-US
    #[arg(long, value_name = "LOCALE")]
    pub(crate) default_language: Option<String>,
    #[command(flatten)]
    pub(crate) commit: CommitArgs,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless tracks …`
#[derive(Debug, clap::Args)]
pub(crate) struct TracksArgs {
    #[command(subcommand)]
    pub(crate) command: TracksCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum TracksCommand {
    /// Every track of the app and its releases
    List,
    /// One track and its releases
    Show(TrackName),
    /// Create a closed testing track
    Create(TracksCreateArgs),
    /// The countries of a testing track, through Play Console's undocumented web interface
    Countries(TracksCountriesArgs),
}

/// `droidless tracks countries …`
#[derive(Debug, clap::Args)]
pub(crate) struct TracksCountriesArgs {
    #[command(subcommand)]
    pub(crate) command: TracksCountriesCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum TracksCountriesCommand {
    /// The countries of a track, and whether they follow production, through Play Console's
    /// undocumented web interface
    Show(TestersTrack),
    /// List the countries to add and remove so a track has these, to do by hand
    ///
    /// Reads the track's countries through Play Console's undocumented web interface.
    Set(CountriesSet),
}

/// `droidless tracks countries set`: the codes, or `--sync-production`.
#[derive(Debug, clap::Args)]
pub(crate) struct CountriesSet {
    #[command(flatten)]
    pub(crate) track: TestersTrack,
    /// The countries the track should have, as two-letter codes such as BR or US
    #[arg(
        value_name = "CODE",
        required_unless_present = "sync_production",
        conflicts_with = "sync_production"
    )]
    pub(crate) codes: Vec<String>,
    /// Make the track take its countries from production
    #[arg(long)]
    pub(crate) sync_production: bool,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// The track a command names.
#[derive(Debug, clap::Args)]
pub(crate) struct TrackName {
    /// The track, such as internal, or wear:beta for a form factor track
    #[arg(value_name = "TRACK")]
    pub(crate) track: String,
}

/// `droidless tracks create`.
#[derive(Debug, clap::Args)]
pub(crate) struct TracksCreateArgs {
    /// The new track's name; a wear: or automotive: prefix picks the form factor
    #[arg(value_name = "TRACK")]
    pub(crate) track: String,
    #[command(flatten)]
    pub(crate) commit: CommitArgs,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless testers …`
#[derive(Debug, clap::Args)]
pub(crate) struct TestersArgs {
    #[command(subcommand)]
    pub(crate) command: TestersCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum TestersCommand {
    /// The Google Groups that test a track
    List(TestersTrack),
    /// Add Google Groups or email lists to the testers of a track
    Add(TestersChange),
    /// Remove Google Groups or email lists from the testers of a track
    Remove(TestersChange),
    /// The developer's email lists of testers; list and create use Play Console's undocumented web
    /// interface
    Lists(TestersListsArgs),
}

/// `droidless testers lists …`
#[derive(Debug, clap::Args)]
pub(crate) struct TestersListsArgs {
    #[command(subcommand)]
    pub(crate) command: TestersListsCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum TestersListsCommand {
    /// Every email list of the developer and its addresses, through Play Console's undocumented web
    /// interface
    List,
    /// Create an email list, through Play Console's undocumented web interface
    Create(ListsCreate),
    /// Add and remove addresses of an email list, to do by hand
    Update(ListsUpdate),
}

/// `droidless testers lists create`.
#[derive(Debug, clap::Args)]
pub(crate) struct ListsCreate {
    /// The list's name
    #[arg(value_name = "NAME")]
    pub(crate) name: String,
    /// The testers' email addresses
    #[arg(value_name = "ADDRESS", required = true)]
    pub(crate) addresses: Vec<String>,
    /// The closed track of --app whose Testers tab holds the create-list dialog
    #[arg(long, value_name = "TRACK", default_value = "alpha")]
    pub(crate) track: String,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless testers lists update`: at least one of `--add` and `--remove`.
#[derive(Debug, clap::Args)]
#[command(group(
    clap::ArgGroup::new("changes")
        .required(true)
        .multiple(true)
        .args(["add", "remove"])
))]
pub(crate) struct ListsUpdate {
    /// The list's name
    #[arg(value_name = "NAME")]
    pub(crate) name: String,
    /// An address to add
    #[arg(long, value_name = "ADDRESS")]
    pub(crate) add: Vec<String>,
    /// An address to remove
    #[arg(long, value_name = "ADDRESS")]
    pub(crate) remove: Vec<String>,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// The track whose testers a command reads.
#[derive(Debug, clap::Args)]
pub(crate) struct TestersTrack {
    /// The testing track, such as internal
    #[arg(long, value_name = "TRACK")]
    pub(crate) track: String,
}

/// `droidless testers add` and `remove`.
#[derive(Debug, clap::Args)]
pub(crate) struct TestersChange {
    #[command(flatten)]
    pub(crate) track: TestersTrack,
    /// The Google Groups, by their email addresses
    #[arg(value_name = "GROUP", required_unless_present = "list")]
    pub(crate) groups: Vec<String>,
    /// An email list, by its name; lists go through Play Console's undocumented web interface,
    /// groups through the API
    #[arg(long = "list", id = "list", value_name = "NAME")]
    pub(crate) lists: Vec<String>,
    #[command(flatten)]
    pub(crate) commit: CommitArgs,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless users …`
#[derive(Debug, clap::Args)]
pub(crate) struct UsersArgs {
    #[command(subcommand)]
    pub(crate) command: UsersCommand,
}

#[derive(Debug, clap::Subcommand)]
#[command(after_help = permissions_help())]
pub(crate) enum UsersCommand {
    /// The users with access to the developer account
    List,
    /// One user's access
    Show(UserEmail),
    /// Give someone access to the developer account
    Invite(UsersInviteArgs),
    /// Change a user's permissions or when their access ends
    Update(UsersUpdateArgs),
    /// Take away a user's access to the developer account
    Remove(UsersRemoveArgs),
    /// A user's permissions for one app, chosen with the global --app
    Grants(GrantsArgs),
}

/// `droidless users grants …`
#[derive(Debug, clap::Args)]
pub(crate) struct GrantsArgs {
    #[command(subcommand)]
    pub(crate) command: GrantsCommand,
}

#[derive(Debug, clap::Subcommand)]
#[command(after_help = app_permissions_help())]
pub(crate) enum GrantsCommand {
    /// Set the permissions a user has for the app
    Set(GrantsSetArgs),
    /// Take away a user's access to the app
    Remove(GrantsRemoveArgs),
}

/// `droidless users grants set`.
#[derive(Debug, clap::Args)]
#[command(after_help = app_permissions_help())]
pub(crate) struct GrantsSetArgs {
    /// The user's email address
    #[arg(value_name = "EMAIL")]
    pub(crate) email: String,
    /// A permission for the app; repeat it for several
    #[arg(long = "permission", value_name = "PERMISSION", required = true)]
    pub(crate) permissions: Vec<String>,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless users grants remove`.
#[derive(Debug, clap::Args)]
pub(crate) struct GrantsRemoveArgs {
    /// The user's email address
    #[arg(value_name = "EMAIL")]
    pub(crate) email: String,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// The permissions `--permission` takes, one per line, for the help of `users`.
fn permissions_help() -> String {
    help_of(droidless_play::types::UserDeveloperAccountPermissions::VALUES)
}

/// The app-level permissions `--permission` takes, for the help of `users grants`.
fn app_permissions_help() -> String {
    help_of(droidless_play::types::GrantAppLevelPermissions::VALUES)
}

/// `values` as the lines of a help text, without the ones Google does not take.
fn help_of(values: &[&str]) -> String {
    let mut help = String::from("Permissions for --permission:");
    for value in values {
        if !value.ends_with("_UNSPECIFIED") {
            help.push_str("\n  ");
            help.push_str(value);
        }
    }
    help
}

/// The user a command is about.
#[derive(Debug, clap::Args)]
pub(crate) struct UserEmail {
    /// The user's email address
    #[arg(value_name = "EMAIL")]
    pub(crate) email: String,
}

/// `droidless users invite`.
#[derive(Debug, clap::Args)]
pub(crate) struct UsersInviteArgs {
    /// The user's email address
    #[arg(
        value_name = "EMAIL",
        required_unless_present = "service_account",
        conflicts_with = "service_account"
    )]
    pub(crate) email: Option<String>,
    /// Invite the API account (its address is read from the API credential) to the app of the
    /// global --app, through Play Console's undocumented web interface, with the permissions
    /// droidless's commands need
    #[arg(long, conflicts_with_all = ["permissions", "expires"])]
    pub(crate) service_account: bool,
    /// A permission for the whole account; repeat it for several
    #[arg(long = "permission", value_name = "PERMISSION")]
    pub(crate) permissions: Vec<String>,
    /// The day the access ends
    #[arg(long, value_name = "YYYY-MM-DD")]
    pub(crate) expires: Option<String>,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless users update`: the permissions, the expiry, or both.
#[derive(Debug, clap::Args)]
pub(crate) struct UsersUpdateArgs {
    /// The user's email address
    #[arg(value_name = "EMAIL")]
    pub(crate) email: String,
    /// The permissions the user has after the change; repeat it for several
    #[arg(long = "permission", value_name = "PERMISSION")]
    pub(crate) permissions: Vec<String>,
    /// The day the access ends
    #[arg(long, value_name = "YYYY-MM-DD")]
    pub(crate) expires: Option<String>,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless users remove`.
#[derive(Debug, clap::Args)]
pub(crate) struct UsersRemoveArgs {
    /// The user's email address
    #[arg(value_name = "EMAIL")]
    pub(crate) email: String,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless reviews …`
#[derive(Debug, clap::Args)]
pub(crate) struct ReviewsArgs {
    #[command(subcommand)]
    pub(crate) command: ReviewsCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum ReviewsCommand {
    /// The app's reviews from the last week, the only ones Google returns
    List(ReviewsListArgs),
    /// One review
    Show(ReviewShowArgs),
    /// Reply to a review, or replace your reply
    Reply(ReviewReplyArgs),
}

/// `droidless reviews list`.
#[derive(Debug, clap::Args)]
pub(crate) struct ReviewsListArgs {
    /// Have Google translate the reviews into this language, such as en_US
    #[arg(long, value_name = "LANGUAGE")]
    pub(crate) translate: Option<String>,
}

/// `droidless reviews show`.
#[derive(Debug, clap::Args)]
pub(crate) struct ReviewShowArgs {
    /// The review's ID
    #[arg(value_name = "REVIEW_ID")]
    pub(crate) review_id: String,
    /// Have Google translate the review into this language, such as en_US
    #[arg(long, value_name = "LANGUAGE")]
    pub(crate) translate: Option<String>,
}

/// `droidless reviews reply`: the reply is `--text` or the content of `--file`.
#[derive(Debug, clap::Args)]
pub(crate) struct ReviewReplyArgs {
    /// The review's ID
    #[arg(value_name = "REVIEW_ID")]
    pub(crate) review_id: String,
    /// The reply, up to 350 characters
    #[arg(long, conflicts_with = "file")]
    pub(crate) text: Option<String>,
    /// A file with the reply
    #[arg(long, value_name = "PATH")]
    pub(crate) file: Option<PathBuf>,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless upload`.
#[derive(Debug, clap::Args)]
pub(crate) struct UploadArgs {
    /// The signed .aab; by default the one droidless sign made
    #[arg(value_name = "FILE")]
    pub(crate) file: Option<PathBuf>,
    /// The track to release on; else release.track of droidless.yml, else internal
    #[arg(long, value_name = "TRACK")]
    pub(crate) track: Option<String>,
    #[command(flatten)]
    pub(crate) strict: StrictFlag,
    #[command(flatten)]
    pub(crate) release: ReleaseFlags,
    #[command(flatten)]
    pub(crate) commit: CommitArgs,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless testing …`
#[derive(Debug, clap::Args)]
pub(crate) struct TestingArgs {
    #[command(subcommand)]
    pub(crate) command: TestingCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum TestingCommand {
    /// Send an .aab or an .apk through internal app sharing and print the download link
    Share(TestingShareArgs),
}

/// `droidless testing share`.
#[derive(Debug, clap::Args)]
pub(crate) struct TestingShareArgs {
    /// The .aab or .apk to share
    #[arg(value_name = "FILE")]
    pub(crate) file: PathBuf,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless release …`
#[derive(Debug, clap::Args)]
pub(crate) struct ReleaseArgs {
    #[command(subcommand)]
    pub(crate) command: ReleaseCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum ReleaseCommand {
    /// Release bundles that are on Play on a testing track
    Create(ReleaseCreateArgs),
    /// Copy a release of one track to another testing track
    Promote(ReleasePromoteArgs),
    /// Replace a release's notes with play/release-notes/
    Notes(ReleaseNotesArgs),
    /// Show the releases of every track, or of one, with where they are in review
    Status(ReleaseStatusArgs),
    /// Stage, halt, resume or complete a release's rollout
    Rollout(RolloutArgs),
    /// Check a release and send it to review on the production track
    Submit(ReleaseSubmitArgs),
    /// The changes waiting in Play Console's Publishing overview, and sending them for review
    ///
    /// Uses Play Console's undocumented web interface.
    Review(ReleaseReviewArgs),
}

/// `droidless release review …`
#[derive(Debug, clap::Args)]
pub(crate) struct ReleaseReviewArgs {
    #[command(subcommand)]
    pub(crate) command: ReleaseReviewCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum ReleaseReviewCommand {
    /// Whether changes wait in the Publishing overview, through Play Console's undocumented web
    /// interface
    Status,
    /// Send the waiting changes for review, through Play Console's undocumented web interface
    Send(ReleaseReviewSendArgs),
}

/// `droidless release review send`.
#[derive(Debug, clap::Args)]
pub(crate) struct ReleaseReviewSendArgs {
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless release submit`.
#[derive(Debug, clap::Args)]
pub(crate) struct ReleaseSubmitArgs {
    /// The signed bundle to send, unless Play holds it already
    #[arg(
        long,
        value_name = "FILE",
        conflicts_with = "version_code",
        required_unless_present = "version_code"
    )]
    pub(crate) bundle: Option<PathBuf>,
    /// The version code of a bundle on Play
    #[arg(
        long = "version-code",
        value_name = "CODE",
        value_parser = clap::value_parser!(u32).range(1..=i64::from(MAX_VERSION_CODE))
    )]
    pub(crate) version_code: Option<u32>,
    /// The production track to release on
    #[arg(long, value_name = "TRACK", default_value = "production")]
    pub(crate) track: String,
    #[command(flatten)]
    pub(crate) strict: StrictFlag,
    #[command(flatten)]
    pub(crate) release: ReleaseFlags,
    #[command(flatten)]
    pub(crate) commit: CommitArgs,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless release create`.
#[derive(Debug, clap::Args)]
pub(crate) struct ReleaseCreateArgs {
    /// The track to release on; else release.track of droidless.yml, else internal
    #[arg(long, value_name = "TRACK")]
    pub(crate) track: Option<String>,
    /// The version code of a bundle on Play; repeat it for several
    #[arg(
        long = "version-code",
        value_name = "CODE",
        required = true,
        value_parser = clap::value_parser!(u32).range(1..=i64::from(MAX_VERSION_CODE))
    )]
    pub(crate) version_codes: Vec<u32>,
    #[command(flatten)]
    pub(crate) release: ReleaseFlags,
    #[command(flatten)]
    pub(crate) commit: CommitArgs,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless release promote`.
#[derive(Debug, clap::Args)]
pub(crate) struct ReleasePromoteArgs {
    /// The track whose release is copied
    #[arg(long, value_name = "TRACK")]
    pub(crate) from: String,
    /// The testing track that gets the copy
    #[arg(long, value_name = "TRACK")]
    pub(crate) to: String,
    /// The release of --from that holds this version code; else its only completed or
    /// in-progress release
    #[arg(long = "version-code", value_name = "CODE")]
    pub(crate) version_code: Option<u32>,
    #[command(flatten)]
    pub(crate) release: ReleaseFlags,
    #[command(flatten)]
    pub(crate) commit: CommitArgs,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless release notes`.
#[derive(Debug, clap::Args)]
pub(crate) struct ReleaseNotesArgs {
    /// The track of the release
    #[arg(long, value_name = "TRACK")]
    pub(crate) track: String,
    /// The release that holds this version code; else the track's only unfinished release
    #[arg(long = "version-code", value_name = "CODE")]
    pub(crate) version_code: Option<u32>,
    #[command(flatten)]
    pub(crate) commit: CommitArgs,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless release status`.
#[derive(Debug, clap::Args)]
pub(crate) struct ReleaseStatusArgs {
    /// Only this track
    #[arg(long, value_name = "TRACK")]
    pub(crate) track: Option<String>,
}

/// `droidless release rollout …`
#[derive(Debug, clap::Args)]
pub(crate) struct RolloutArgs {
    #[command(subcommand)]
    pub(crate) command: RolloutCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum RolloutCommand {
    /// Roll the release out to a fraction of users
    Set(RolloutSetArgs),
    /// Stop updates reaching users; the fraction is kept
    Halt(RolloutTarget),
    /// Start a halted rollout again at its fraction
    Resume(RolloutTarget),
    /// Roll the release out to every user
    Complete(RolloutTarget),
}

/// `droidless release rollout set`.
#[derive(Debug, clap::Args)]
pub(crate) struct RolloutSetArgs {
    /// The fraction of users, above 0 and below 1
    #[arg(value_name = "FRACTION")]
    pub(crate) fraction: f64,
    #[command(flatten)]
    pub(crate) target: RolloutTarget,
}

/// The release a rollout command changes, and how the change is made.
#[derive(Debug, clap::Args)]
pub(crate) struct RolloutTarget {
    /// The track of the release
    #[arg(long, value_name = "TRACK")]
    pub(crate) track: String,
    /// The release that holds this version code; else the track's only release the change fits
    #[arg(long = "version-code", value_name = "CODE")]
    pub(crate) version_code: Option<u32>,
    #[command(flatten)]
    pub(crate) commit: CommitArgs,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// What a command that writes a release says about it; `upload`, `release create`,
/// `release promote` and `release submit` share them.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct ReleaseFlags {
    /// draft, inProgress, halted or completed; else release.status of droidless.yml
    #[arg(long, value_name = "STATUS")]
    pub(crate) status: Option<String>,
    /// The fraction of users, above 0 and below 1, for inProgress or halted
    #[arg(long, value_name = "FRACTION")]
    pub(crate) fraction: Option<f64>,
    /// The release's name in Play Console
    #[arg(long, value_name = "NAME")]
    pub(crate) name: Option<String>,
}

impl ReleaseFlags {
    /// The status and fraction a release is written with (D14): the flag, else the project's
    /// `release` section, else `completed` without a fraction. A fraction in the project is not
    /// read when `--status` is given.
    ///
    /// # Errors
    ///
    /// Fails in the `usage` stage for a status that is not one, and for a fraction that does not
    /// fit the status.
    pub(crate) fn wanted(&self, project: Option<&ProjectFile>) -> Result<Wanted> {
        let section = project.and_then(|file| file.release.as_ref());
        let status = match self.status.as_deref() {
            Some(text) => parse_status(text)?,
            None => section
                .and_then(|release| release.status)
                .unwrap_or(droidless_manifest::ReleaseStatus::Completed),
        };
        let fraction = self.fraction.or_else(|| {
            if self.status.is_some() {
                None
            } else {
                section.and_then(|release| release.user_fraction)
            }
        });
        Wanted::new(status, fraction)
    }
}

/// How a command that changes an app commits its edit.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct CommitArgs {
    /// Keep the changes out of review until you send them from Play Console
    #[arg(long)]
    pub(crate) hold_review: bool,
    /// When earlier changes are in review: error, or cancel that review
    #[arg(
        long,
        value_name = "WHAT",
        default_value = "error",
        value_parser = ["error", "cancel"]
    )]
    pub(crate) if_in_review: String,
}

impl CommitArgs {
    /// The commit options these arguments ask for.
    pub(crate) fn options(&self) -> CommitOptions {
        CommitOptions {
            hold_review: self.hold_review,
            if_in_review: if self.if_in_review == "cancel" {
                IfInReview::Cancel
            } else {
                IfInReview::Error
            },
        }
    }
}

/// `droidless products …`
#[derive(Debug, clap::Args)]
pub(crate) struct ProductsArgs {
    #[command(subcommand)]
    pub(crate) command: ProductsCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum ProductsCommand {
    /// The one-time products of the app and the state of their purchase options
    List,
    /// One one-time product as Google sends it
    Show(ProductId),
    /// Make a purchase option available to buyers
    Activate(ProductOptionChange),
    /// Make a purchase option unavailable to new buyers
    Deactivate(ProductOptionChange),
    /// Delete a one-time product
    Delete(ProductDelete),
}

/// A one-time product, by its ID.
#[derive(Debug, clap::Args)]
pub(crate) struct ProductId {
    /// The product ID, as `droidless products list` prints it
    #[arg(value_name = "ID")]
    pub(crate) id: String,
}

/// `droidless products activate` and `deactivate`.
#[derive(Debug, clap::Args)]
pub(crate) struct ProductOptionChange {
    #[command(flatten)]
    pub(crate) product: ProductId,
    /// The purchase option to change
    #[arg(long, value_name = "PURCHASE_OPTION_ID")]
    pub(crate) option: String,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless products delete`.
#[derive(Debug, clap::Args)]
pub(crate) struct ProductDelete {
    #[command(flatten)]
    pub(crate) product: ProductId,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless subscriptions …`
#[derive(Debug, clap::Args)]
pub(crate) struct SubscriptionsArgs {
    #[command(subcommand)]
    pub(crate) command: SubscriptionsCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum SubscriptionsCommand {
    /// The subscriptions of the app and the state of their base plans
    List,
    /// One subscription as Google sends it
    Show(SubscriptionId),
    /// Make a base plan available to new subscribers
    Activate(BasePlanChange),
    /// Make a base plan unavailable to new subscribers
    Deactivate(BasePlanChange),
    /// Delete a subscription that never had a base plan published
    Delete(SubscriptionDelete),
}

/// A subscription, by its ID.
#[derive(Debug, clap::Args)]
pub(crate) struct SubscriptionId {
    /// The subscription ID, as `droidless subscriptions list` prints it
    #[arg(value_name = "ID")]
    pub(crate) id: String,
}

/// `droidless subscriptions activate` and `deactivate`.
#[derive(Debug, clap::Args)]
pub(crate) struct BasePlanChange {
    #[command(flatten)]
    pub(crate) subscription: SubscriptionId,
    /// The base plan to change
    #[arg(long, value_name = "BASE_PLAN_ID")]
    pub(crate) base_plan: String,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless subscriptions delete`.
#[derive(Debug, clap::Args)]
pub(crate) struct SubscriptionDelete {
    #[command(flatten)]
    pub(crate) subscription: SubscriptionId,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless offers …`
#[derive(Debug, clap::Args)]
pub(crate) struct OffersArgs {
    #[command(subcommand)]
    pub(crate) command: OffersCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum OffersCommand {
    /// The offers of a subscription, of one base plan or of all of them
    List(OffersList),
    /// One offer as Google sends it
    Show(OfferTarget),
    /// Make an offer available to new subscribers
    Activate(OfferChange),
    /// Make an offer unavailable to new subscribers
    Deactivate(OfferChange),
    /// Delete an offer that was never published
    Delete(OfferChange),
}

/// `droidless offers list`.
#[derive(Debug, clap::Args)]
pub(crate) struct OffersList {
    /// The subscription whose offers to list
    #[arg(long, value_name = "ID")]
    pub(crate) subscription: String,
    /// The base plan whose offers to list; every base plan by default
    #[arg(long, value_name = "BASE_PLAN_ID", default_value = "-")]
    pub(crate) base_plan: String,
}

/// An offer, by its ID and the base plan and subscription it belongs to.
#[derive(Debug, clap::Args)]
pub(crate) struct OfferTarget {
    /// The offer ID, as `droidless offers list` prints it
    #[arg(value_name = "OFFER_ID")]
    pub(crate) offer: String,
    /// The subscription the offer belongs to
    #[arg(long, value_name = "ID")]
    pub(crate) subscription: String,
    /// The base plan the offer belongs to
    #[arg(long, value_name = "BASE_PLAN_ID")]
    pub(crate) base_plan: String,
}

/// `droidless offers activate`, `deactivate` and `delete`.
#[derive(Debug, clap::Args)]
pub(crate) struct OfferChange {
    #[command(flatten)]
    pub(crate) target: OfferTarget,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless pricing …`
#[derive(Debug, clap::Args)]
pub(crate) struct PricingArgs {
    #[command(subcommand)]
    pub(crate) command: PricingCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum PricingCommand {
    /// What a price is in every region Play sells in, by today's exchange rates and taxes
    Convert(PricingConvert),
}

/// `droidless pricing convert`.
#[derive(Debug, clap::Args)]
pub(crate) struct PricingConvert {
    /// The price to convert, such as 4.99, before tax
    #[arg(value_name = "AMOUNT", allow_hyphen_values = true)]
    pub(crate) amount: String,
    /// The price's currency, such as USD
    #[arg(value_name = "CURRENCY")]
    pub(crate) currency: String,
    /// The product tax category code, when the product is not in the default category
    #[arg(long, value_name = "CODE")]
    pub(crate) tax_category: Option<String>,
}

/// `droidless orders …`
#[derive(Debug, clap::Args)]
pub(crate) struct OrdersArgs {
    #[command(subcommand)]
    pub(crate) command: OrdersCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum OrdersCommand {
    /// Orders as Google sends them, with their purchase tokens hidden
    Show(OrderIds),
    /// Refund an order, and with --revoke end what the buyer got
    Refund(OrderRefund),
}

/// `droidless orders show`.
#[derive(Debug, clap::Args)]
pub(crate) struct OrderIds {
    /// The order IDs: one, or up to 1000
    #[arg(value_name = "ORDER_ID", required = true)]
    pub(crate) ids: Vec<String>,
}

/// `droidless orders refund`.
#[derive(Debug, clap::Args)]
pub(crate) struct OrderRefund {
    /// The order ID
    #[arg(value_name = "ORDER_ID")]
    pub(crate) id: String,
    /// End the buyer's access to what the order bought, at once
    #[arg(long)]
    pub(crate) revoke: bool,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless purchases …`: the purchase token is read from standard input, never an argument.
#[derive(Debug, clap::Args)]
pub(crate) struct PurchasesArgs {
    #[command(subcommand)]
    pub(crate) command: PurchasesCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum PurchasesCommand {
    /// A purchase as Google sends it
    Show(PurchasesShowArgs),
    /// Acknowledge a purchase, which Google refunds after three days when it is not
    Acknowledge(PurchasesAcknowledgeArgs),
    /// Consume a one-time product purchase, so the buyer can buy it again
    Consume(PurchaseConsume),
    /// Revoke a subscription purchase and refund it
    Revoke(PurchaseRevoke),
    /// Push a subscription's next renewal back
    Defer(PurchaseDefer),
}

/// `droidless purchases show …`
#[derive(Debug, clap::Args)]
pub(crate) struct PurchasesShowArgs {
    #[command(subcommand)]
    pub(crate) kind: PurchaseKind,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum PurchaseKind {
    /// A one-time product purchase
    Product,
    /// A subscription purchase
    Subscription,
}

/// `droidless purchases acknowledge …`
#[derive(Debug, clap::Args)]
pub(crate) struct PurchasesAcknowledgeArgs {
    #[command(subcommand)]
    pub(crate) kind: AcknowledgeKind,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum AcknowledgeKind {
    /// A one-time product purchase
    Product(AcknowledgeProduct),
    /// A subscription purchase
    Subscription(AcknowledgeSubscription),
}

/// `droidless purchases acknowledge product`.
#[derive(Debug, clap::Args)]
pub(crate) struct AcknowledgeProduct {
    /// The product that was bought
    #[arg(long, value_name = "PRODUCT_ID")]
    pub(crate) product: String,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless purchases acknowledge subscription`.
#[derive(Debug, clap::Args)]
pub(crate) struct AcknowledgeSubscription {
    /// The subscription that was bought
    #[arg(long, value_name = "SUBSCRIPTION_ID")]
    pub(crate) subscription: String,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless purchases consume`.
#[derive(Debug, clap::Args)]
pub(crate) struct PurchaseConsume {
    /// The product that was bought
    #[arg(long, value_name = "PRODUCT_ID")]
    pub(crate) product: String,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless purchases revoke`.
#[derive(Debug, clap::Args)]
pub(crate) struct PurchaseRevoke {
    /// How much to refund: the unused part of the period, or all of it
    #[arg(long, value_name = "KIND", value_parser = ["prorated", "full"])]
    pub(crate) refund: String,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless purchases defer`.
#[derive(Debug, clap::Args)]
pub(crate) struct PurchaseDefer {
    /// How long to push the renewal back, as P30D, P2W, P1M or P1Y
    #[arg(long, value_name = "DURATION")]
    pub(crate) by: String,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless voided …`
#[derive(Debug, clap::Args)]
pub(crate) struct VoidedArgs {
    #[command(subcommand)]
    pub(crate) command: VoidedCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum VoidedCommand {
    /// The purchases Google voided: refunded, charged back or cancelled
    List(VoidedList),
}

/// `droidless voided list`.
#[derive(Debug, clap::Args)]
pub(crate) struct VoidedList {
    /// Only those voided on or after this day, at most 30 days back
    #[arg(long, value_name = "YYYY-MM-DD")]
    pub(crate) since: Option<String>,
    /// List subscription purchases too
    #[arg(long)]
    pub(crate) subscriptions: bool,
    /// Include quantity-based partial refunds
    #[arg(long)]
    pub(crate) partial: bool,
}

/// `droidless recovery …`
#[derive(Debug, clap::Args)]
pub(crate) struct RecoveryArgs {
    #[command(subcommand)]
    pub(crate) command: RecoveryCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum RecoveryCommand {
    /// The recovery actions that target a version code
    List(RecoveryList),
    /// Draft a remote in-app update for the versions, regions and Android versions given
    Create(RecoveryCreate),
    /// Start a drafted recovery action for the users it targets
    Deploy(RecoveryChange),
    /// Cancel a recovery action
    Cancel(RecoveryChange),
}

/// `droidless recovery list`.
#[derive(Debug, clap::Args)]
pub(crate) struct RecoveryList {
    /// The version code whose recovery actions to list
    #[arg(long, value_name = "N")]
    pub(crate) version_code: String,
}

/// `droidless recovery create`: exactly one of `--versions` and `--range`.
#[derive(Debug, clap::Args)]
#[command(group(
    clap::ArgGroup::new("versions_targeted")
        .required(true)
        .multiple(false)
        .args(["versions", "range"])
))]
pub(crate) struct RecoveryCreate {
    /// The version codes to recover, separated by commas
    #[arg(long, value_name = "CODE,…", value_delimiter = ',')]
    pub(crate) versions: Vec<String>,
    /// The version codes to recover, as `<start>-<end>`
    #[arg(long, value_name = "START-END")]
    pub(crate) range: Option<String>,
    /// Only the users of these regions, as two-letter codes
    #[arg(long, value_name = "CC,…", value_delimiter = ',')]
    pub(crate) regions: Vec<String>,
    /// Only the devices running these Android API levels
    #[arg(long, value_name = "N,…", value_delimiter = ',')]
    pub(crate) sdks: Vec<String>,
    /// Target every user of the versions
    #[arg(long)]
    pub(crate) all_users: bool,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless recovery deploy` and `cancel`.
#[derive(Debug, clap::Args)]
pub(crate) struct RecoveryChange {
    /// The recovery action ID, as `droidless recovery list` prints it
    #[arg(value_name = "ID")]
    pub(crate) id: String,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless device-tiers …`
#[derive(Debug, clap::Args)]
pub(crate) struct DeviceTiersArgs {
    #[command(subcommand)]
    pub(crate) command: DeviceTiersCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum DeviceTiersCommand {
    /// The device tier configs of the app, newest first
    List,
    /// One device tier config as Google sends it
    Show(DeviceTierId),
    /// Create a device tier config from a file; it can never be changed or deleted
    Create(DeviceTierCreate),
}

/// A device tier config, by its ID.
#[derive(Debug, clap::Args)]
pub(crate) struct DeviceTierId {
    /// The device tier config ID, as `droidless device-tiers list` prints it
    #[arg(value_name = "ID")]
    pub(crate) id: String,
}

/// `droidless device-tiers create`.
#[derive(Debug, clap::Args)]
pub(crate) struct DeviceTierCreate {
    /// The config, as JSON (`.json`) or YAML
    #[arg(long, value_name = "PATH")]
    pub(crate) file: PathBuf,
    /// Accept device IDs that Play's device catalog does not know
    #[arg(long)]
    pub(crate) allow_unknown_devices: bool,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless notifications …`
#[derive(Debug, clap::Args)]
pub(crate) struct NotificationsArgs {
    #[command(subcommand)]
    pub(crate) command: NotificationsCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum NotificationsCommand {
    /// Create the Pub/Sub topic Play publishes to and let Play publish there
    Setup(NotificationsSetup),
}

/// `droidless notifications setup`.
#[derive(Debug, clap::Args)]
pub(crate) struct NotificationsSetup {
    /// The Google Cloud project that holds the topic
    #[arg(long, value_name = "ID")]
    pub(crate) cloud_project: String,
    /// The topic's name
    #[arg(long, value_name = "NAME", default_value = "play-notifications")]
    pub(crate) topic: String,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless integrity …`
#[derive(Debug, clap::Args)]
pub(crate) struct IntegrityArgs {
    #[command(subcommand)]
    pub(crate) command: IntegrityCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum IntegrityCommand {
    /// Where Play Console shows the Play Integrity settings
    Show,
    /// How to link a Google Cloud project to Play Integrity in Play Console
    Link,
}

/// `droidless inbox …`
#[derive(Debug, clap::Args)]
pub(crate) struct InboxArgs {
    #[command(subcommand)]
    pub(crate) command: InboxCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum InboxCommand {
    /// Where Play Console lists its messages
    List,
    /// Where Play Console shows one message
    Show(InboxMessage),
}

/// A message of the Console inbox, by its ID.
#[derive(Debug, clap::Args)]
pub(crate) struct InboxMessage {
    /// The message's ID
    #[arg(value_name = "ID")]
    pub(crate) id: String,
}

/// The metric sets of Android vitals that `vitals` reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum MetricSet {
    /// Crash rate
    Crash,
    /// Application not responding (ANR) rate
    Anr,
    /// Excessive wakeups
    ExcessiveWakeups,
    /// Stuck background wakelocks
    StuckWakelocks,
    /// Slow cold, warm and hot starts
    SlowStart,
    /// Slow rendering
    SlowRendering,
    /// Low memory killer (LMK) rate
    Lmk,
    /// Error report counts
    Errors,
}

/// `droidless vitals …`
#[derive(Debug, clap::Args)]
pub(crate) struct VitalsArgs {
    #[command(subcommand)]
    pub(crate) command: VitalsCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum VitalsCommand {
    /// Read a metric set over a period, sliced by dimensions
    Query(VitalsQuery),
    /// How recent the data of a metric set is
    Freshness(VitalsSet),
    /// The anomalies Google found in the app's metrics
    Anomalies,
}

/// `droidless vitals query`.
#[derive(Debug, clap::Args)]
pub(crate) struct VitalsQuery {
    /// The metric set to read
    #[arg(value_enum, value_name = "SET")]
    pub(crate) set: MetricSet,
    /// The first day to read; by default 28 days before the end
    #[arg(long, value_name = "YYYY-MM-DD")]
    pub(crate) from: Option<String>,
    /// The day the period ends, not included; by default the end of Google's freshest data
    #[arg(long, value_name = "YYYY-MM-DD")]
    pub(crate) to: Option<String>,
    /// One row per hour, in UTC, instead of one per day, in America/Los_Angeles
    #[arg(long)]
    pub(crate) hourly: bool,
    /// A dimension to slice by, as Google names it such as versionCode or countryCode; repeat it
    /// for several
    #[arg(long = "by", value_name = "DIMENSION")]
    pub(crate) by: Vec<String>,
    /// A metric to read instead of the set's defaults; repeat it for several
    #[arg(long = "metric", value_name = "NAME")]
    pub(crate) metrics: Vec<String>,
}

/// A metric set, for `droidless vitals freshness`.
#[derive(Debug, clap::Args)]
pub(crate) struct VitalsSet {
    /// The metric set
    #[arg(value_enum, value_name = "SET")]
    pub(crate) set: MetricSet,
}

/// `droidless errors …`
#[derive(Debug, clap::Args)]
pub(crate) struct ErrorsArgs {
    #[command(subcommand)]
    pub(crate) command: ErrorsCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum ErrorsCommand {
    /// The groups of related error reports, with how many reports and users each has
    Issues(ErrorsIssues),
    /// The error reports themselves
    Reports(ErrorsReports),
}

/// `droidless errors issues`.
#[derive(Debug, clap::Args)]
pub(crate) struct ErrorsIssues {
    /// How many days back to read, 1 to 365
    #[arg(long, value_name = "N")]
    pub(crate) days: Option<u32>,
}

/// `droidless errors reports`.
#[derive(Debug, clap::Args)]
pub(crate) struct ErrorsReports {
    /// Only the reports of this issue, by the ID `errors issues` prints
    #[arg(long, value_name = "ID")]
    pub(crate) issue: Option<String>,
    /// How many days back to read, 1 to 365
    #[arg(long, value_name = "N")]
    pub(crate) days: Option<u32>,
}

/// `droidless reports …`
#[derive(Debug, clap::Args)]
pub(crate) struct ReportsArgs {
    #[command(subcommand)]
    pub(crate) command: ReportsCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum ReportsCommand {
    /// The reports in the bucket, with their size and when they were last written
    List(ReportsList),
    /// Download one report as Play wrote it: a UTF-16 CSV file or a ZIP archive
    Download(ReportsDownload),
}

/// The folders of the report bucket, by what their reports hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ReportKind {
    /// Installs, per app
    Installs,
    /// Crashes and ANRs, per app
    Crashes,
    /// Ratings, per app
    Ratings,
    /// Store listing performance, per app
    StorePerformance,
    /// Reviews, per app
    Reviews,
    /// Subscriptions, per app
    Subscriptions,
    /// Sales, for the whole account
    Sales,
    /// Earnings, for the whole account
    Earnings,
    /// Invoices, for the whole account
    Invoices,
}

/// `droidless reports list`.
#[derive(Debug, clap::Args)]
pub(crate) struct ReportsList {
    /// Only the reports of this kind; with an app known, only that app's per-app reports
    #[arg(long, value_enum, value_name = "KIND")]
    pub(crate) kind: Option<ReportKind>,
    /// The report bucket, pubsite_prod_… or its gs:// URI; by default reports.bucket of the config
    #[arg(long, value_name = "ID")]
    pub(crate) bucket: Option<String>,
}

/// `droidless reports download`.
#[derive(Debug, clap::Args)]
pub(crate) struct ReportsDownload {
    /// The report's name, as droidless reports list prints it
    #[arg(value_name = "OBJECT")]
    pub(crate) object: String,
    /// The file to write, which must not exist; by default the name's last part, in the current
    /// directory
    #[arg(long, value_name = "PATH")]
    pub(crate) out: Option<PathBuf>,
    /// The report bucket, pubsite_prod_… or its gs:// URI; by default reports.bucket of the config
    #[arg(long, value_name = "ID")]
    pub(crate) bucket: Option<String>,
}

/// `--dry-run`, for a command that changes something.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct DryRun {
    /// Show what would change and change nothing
    #[arg(long)]
    pub(crate) dry_run: bool,
}

/// `--strict`, for a command that checks a bundle.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct StrictFlag {
    /// Fail on a bundle check that would only warn; checks.strict of droidless.yml does it for every run
    #[arg(long)]
    pub(crate) strict: bool,
}

/// `droidless unlock`.
#[derive(Debug, clap::Args)]
pub(crate) struct UnlockArgs {
    /// How long the unlock lasts, such as 90s, 30m, 8h or 2d; by default the config's
    #[arg(long = "for", value_name = "DURATION")]
    pub(crate) duration: Option<String>,
    /// How long it may go unused before it ends; by default the config's
    #[arg(long, value_name = "DURATION")]
    pub(crate) idle: Option<String>,
}

/// `droidless session`.
#[derive(Debug, clap::Args)]
pub(crate) struct SessionArgs {
    /// The command to run, after `--`
    #[arg(last = true, required = true, value_name = "COMMAND")]
    pub(crate) command: Vec<String>,
}

/// `droidless __agent`: everything the agent needs comes as arguments, since it starts with an
/// empty environment.
#[derive(Debug, clap::Args)]
pub(crate) struct AgentArgs {
    /// Where the agent listens
    #[arg(long)]
    pub(crate) endpoint: PathBuf,
    /// The longest an unlock may last, in seconds
    #[arg(long)]
    pub(crate) maximum: u64,
    /// Do not end an unlock when the machine sleeps
    #[arg(long)]
    pub(crate) no_sleep_lock: bool,
    /// Do not end an unlock when the screen locks
    #[arg(long)]
    pub(crate) no_screen_lock: bool,
    /// The agent of one session: it ends when its first connection closes
    #[arg(long)]
    pub(crate) lease: bool,
}

/// `droidless secrets import`.
#[derive(Debug, clap::Args)]
pub(crate) struct ImportArgs {
    /// The entry's name: NAME, or NAME@ and a developer id
    pub(crate) name: String,
    /// The file that holds the secret
    #[arg(long, value_name = "PATH")]
    pub(crate) file: PathBuf,
    /// What the secret is; by default the name tells
    #[arg(long, value_name = "KIND")]
    pub(crate) kind: Option<String>,
    /// The day the secret ends
    #[arg(long, value_name = "YYYY-MM-DD")]
    pub(crate) expires: Option<String>,
    /// A note kept beside the secret; repeat it for more
    #[arg(long = "field", value_name = "KEY=VALUE")]
    pub(crate) fields: Vec<String>,
    /// Delete the file once the secret is stored
    #[arg(long)]
    pub(crate) delete_file: bool,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless secrets export`.
#[derive(Debug, clap::Args)]
pub(crate) struct ExportArgs {
    /// The entry's name
    pub(crate) name: String,
    /// The new file to write the secret to, in clear
    #[arg(long, value_name = "PATH")]
    pub(crate) out: PathBuf,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless secrets rm`.
#[derive(Debug, clap::Args)]
pub(crate) struct RmArgs {
    /// The entry's name
    pub(crate) name: String,
    /// The adapter to remove it from, when it is not the store in use
    #[arg(long, value_name = "ADAPTER")]
    pub(crate) store: Option<String>,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless secrets migrate`.
#[derive(Debug, clap::Args)]
pub(crate) struct MigrateArgs {
    /// The adapter to move the secrets to
    #[arg(long, value_name = "ADAPTER")]
    pub(crate) to: String,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// Options shared by every command.
#[derive(Debug, clap::Args)]
pub(crate) struct GlobalArgs {
    /// Developer account id
    #[arg(long, global = true, value_name = "ID")]
    pub(crate) developer: Option<String>,
    /// Application package name
    #[arg(long, global = true, value_name = "PACKAGE")]
    pub(crate) app: Option<String>,
    /// Write the result as one JSON document on stdout
    #[arg(long, global = true)]
    pub(crate) json: bool,
    /// Answer yes to every confirmation
    #[arg(long, global = true)]
    pub(crate) yes: bool,
    /// Never prompt; fail where a prompt would be needed
    #[arg(long, global = true)]
    pub(crate) no_input: bool,
    /// Print more detail on stderr
    #[arg(long, global = true)]
    pub(crate) verbose: bool,
    /// Project directory
    #[arg(long, global = true, value_name = "DIR")]
    pub(crate) project: Option<PathBuf>,
    /// Configuration overlay file
    #[arg(
        long,
        global = true,
        value_name = "OVERLAY",
        conflicts_with = "project"
    )]
    pub(crate) config: Option<PathBuf>,
}

/// `droidless setup`.
#[derive(Debug, clap::Args)]
pub(crate) struct SetupArgs {
    #[command(flatten)]
    pub(crate) tools: ToolFlags,
    /// Download Google's command-line tools and install what the project needs; with --docker,
    /// into the SDK pack
    #[arg(long)]
    pub(crate) download: bool,
    /// Accept Google's SDK licences, which are still shown, without being asked
    #[arg(long, requires = "download")]
    pub(crate) accept_licenses: bool,
    /// Set up building in Docker: droidless's build image and the SDK pack, not this system;
    /// --sdk then names a Linux SDK to copy into the pack, and excludes --download
    #[arg(long, conflicts_with = "jdk")]
    pub(crate) docker: bool,
    /// Only build droidless's build image when it is not there, then stop
    #[arg(long, requires = "docker", conflicts_with_all = ["download", "sdk"])]
    pub(crate) image_only: bool,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless signing …`
#[derive(Debug, clap::Args)]
pub(crate) struct SigningArgs {
    #[command(subcommand)]
    pub(crate) command: SigningCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum SigningCommand {
    /// The key that signs the bundles Play receives
    #[command(name = "upload-key", subcommand)]
    UploadKey(UploadKeyCommand),
    /// Enroll the app in Play App Signing with a Google Cloud KMS key you host; this cannot be undone
    Enroll(SigningEnrollArgs),
    /// Rotate the app signing key to a new Google Cloud KMS key you host; this cannot be undone
    Rotate(SigningRotateArgs),
}

/// Why `signing rotate` rotates the key.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum RotationReason {
    /// The old key is compromised
    Compromised,
    /// The new key is stronger
    Stronger,
    /// The new key is one that several apps share
    MultipleApps,
    /// A routine upgrade
    Routine,
    /// Another reason
    Other,
}

/// `droidless signing enroll`.
#[derive(Debug, clap::Args)]
pub(crate) struct SigningEnrollArgs {
    /// The Cloud KMS key version: projects/P/locations/L/keyRings/R/cryptoKeys/K/cryptoKeyVersions/V
    #[arg(long, value_name = "RESOURCE")]
    pub(crate) kms_key: String,
    /// The key's certificate (PEM), for an app that has not published to open testing or
    /// production; without it the app is enrolled as an existing one
    #[arg(long, value_name = "PEM")]
    pub(crate) certificate: Option<PathBuf>,
    /// The upload key's certificate (PEM); by default the stored upload key's
    #[arg(long, value_name = "PEM")]
    pub(crate) upload_certificate: Option<PathBuf>,
    /// The name the upload keystore is kept under, for the default certificate
    #[arg(long, value_name = "NAME")]
    pub(crate) entry: Option<String>,
    #[command(flatten)]
    pub(crate) tools: ToolFlags,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless signing rotate`.
#[derive(Debug, clap::Args)]
pub(crate) struct SigningRotateArgs {
    /// The new Cloud KMS key version: projects/P/locations/L/keyRings/R/cryptoKeys/K/cryptoKeyVersions/V
    #[arg(long, value_name = "RESOURCE")]
    pub(crate) kms_key: String,
    /// The new key's certificate (PEM)
    #[arg(long, value_name = "PEM")]
    pub(crate) certificate: PathBuf,
    /// The signing certificate lineage file that proves the rotation (apksigner's)
    #[arg(long, value_name = "FILE")]
    pub(crate) lineage: PathBuf,
    /// Why the key is rotated
    #[arg(long, value_enum)]
    pub(crate) reason: RotationReason,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum UploadKeyCommand {
    /// Make a new upload key and keep it in the secret store
    Create(UploadKeyCreateArgs),
    /// Keep an existing keystore (JKS or PKCS #12) as the upload key
    Import(UploadKeyImportArgs),
    /// Say where the upload key is and which certificate it has, without opening it
    Show(UploadKeyShowArgs),
    /// Write the upload key's certificate, to register it in Play Console
    Export(UploadKeyExportArgs),
}

/// `droidless signing upload-key create`.
#[derive(Debug, clap::Args)]
pub(crate) struct UploadKeyCreateArgs {
    /// The name the keystore is kept under; by default `signing.uploadKey` of droidless.yml, else
    /// DROIDLESS_UPLOAD_KEYSTORE
    #[arg(long, value_name = "NAME")]
    pub(crate) entry: Option<String>,
    /// The key's alias; by default `signing.alias` of droidless.yml, else `upload`
    #[arg(long, value_name = "ALIAS")]
    pub(crate) alias: Option<String>,
    /// The certificate's distinguished name; by default CN= and the package name
    #[arg(long, value_name = "DNAME")]
    pub(crate) dname: Option<String>,
    #[command(flatten)]
    pub(crate) tools: ToolFlags,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless signing upload-key import`.
#[derive(Debug, clap::Args)]
pub(crate) struct UploadKeyImportArgs {
    /// The keystore file
    #[arg(value_name = "FILE")]
    pub(crate) file: PathBuf,
    /// The name the keystore is kept under; by default `signing.uploadKey` of droidless.yml, else
    /// DROIDLESS_UPLOAD_KEYSTORE
    #[arg(long, value_name = "NAME")]
    pub(crate) entry: Option<String>,
    /// The key to import, when the file holds more than one; by default `signing.alias`
    #[arg(long, value_name = "ALIAS")]
    pub(crate) alias: Option<String>,
    #[command(flatten)]
    pub(crate) tools: ToolFlags,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless signing upload-key show`.
#[derive(Debug, clap::Args)]
pub(crate) struct UploadKeyShowArgs {
    /// The name the keystore is kept under; by default `signing.uploadKey` of droidless.yml, else
    /// DROIDLESS_UPLOAD_KEYSTORE
    #[arg(long, value_name = "NAME")]
    pub(crate) entry: Option<String>,
}

/// `droidless signing upload-key export`.
#[derive(Debug, clap::Args)]
pub(crate) struct UploadKeyExportArgs {
    /// The name the keystore is kept under; by default `signing.uploadKey` of droidless.yml, else
    /// DROIDLESS_UPLOAD_KEYSTORE
    #[arg(long, value_name = "NAME")]
    pub(crate) entry: Option<String>,
    /// Write the certificate to this new file instead of the standard output
    #[arg(long, value_name = "PATH")]
    pub(crate) out: Option<PathBuf>,
    #[command(flatten)]
    pub(crate) tools: ToolFlags,
}

/// `droidless prepare`.
#[derive(Debug, clap::Args)]
pub(crate) struct PrepareArgs {
    /// The Android SDK a Tauri project's `tauri android init` gets, with its NDK, instead of the
    /// one in the config or the cache
    #[arg(long, value_name = "PATH")]
    pub(crate) sdk: Option<PathBuf>,
    /// Run the steps in containers of droidless's image and the SDK pack, not with this system's
    /// tools
    #[arg(long, conflicts_with = "sdk")]
    pub(crate) docker: bool,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless build`.
#[derive(Debug, clap::Args)]
pub(crate) struct BuildStageArgs {
    #[command(flatten)]
    pub(crate) tools: ToolFlags,
    /// The version code to build with, instead of the one `build` of droidless.yml gives
    #[arg(
        long,
        value_name = "CODE",
        value_parser = clap::value_parser!(u32).range(1..=i64::from(MAX_VERSION_CODE))
    )]
    pub(crate) version_code: Option<u32>,
    /// Build in Docker: droidless's build image and the SDK pack, not this system's SDK and JDK
    #[arg(long, conflicts_with_all = ["jdk", "sdk"])]
    pub(crate) docker: bool,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless check`.
#[derive(Debug, clap::Args)]
pub(crate) struct CheckArgs {
    /// Check this bundle instead of the one droidless build made
    #[arg(long, value_name = "FILE")]
    pub(crate) bundle: Option<PathBuf>,
    #[command(flatten)]
    pub(crate) strict: StrictFlag,
}

/// `droidless sign`.
#[derive(Debug, clap::Args)]
pub(crate) struct SignArgs {
    #[command(flatten)]
    pub(crate) tools: ToolFlags,
    /// Sign in a container of droidless's image, with no network, not with this system's JDK
    #[arg(long, conflicts_with_all = ["jdk", "sdk"])]
    pub(crate) docker: bool,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless inspect`.
#[derive(Debug, clap::Args)]
pub(crate) struct InspectArgs {
    /// An .aab or .apk to read; without one, the project is reported
    #[arg(value_name = "FILE")]
    pub(crate) file: Option<PathBuf>,
    #[command(flatten)]
    pub(crate) tools: ToolFlags,
}

/// `droidless clean`.
#[derive(Debug, clap::Args)]
pub(crate) struct CleanArgs {
    /// Also remove droidless's cache (downloads), after one question; never an SDK, a JDK or a
    /// secret
    #[arg(long)]
    pub(crate) all: bool,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// `droidless run`.
#[derive(Debug, clap::Args)]
pub(crate) struct RunArgs {
    /// The project directory, as --project names it
    #[arg(value_name = "DIR")]
    pub(crate) dir: Option<PathBuf>,
    /// The first stage to run; by default prepare
    #[arg(long, value_name = "STAGE")]
    pub(crate) from: Option<StageName>,
    /// The last stage to run; by default upload
    #[arg(long, value_name = "STAGE")]
    pub(crate) to: Option<StageName>,
    /// With --from check: check this bundle instead of the one droidless build made
    #[arg(long, value_name = "FILE")]
    pub(crate) bundle: Option<PathBuf>,
    /// The version code to build with, instead of the one `build` of droidless.yml gives
    #[arg(
        long,
        value_name = "CODE",
        value_parser = clap::value_parser!(u32).range(1..=i64::from(MAX_VERSION_CODE))
    )]
    pub(crate) version_code: Option<u32>,
    #[command(flatten)]
    pub(crate) tools: ToolFlags,
    /// Build and sign in containers of droidless's image, not with this system's SDK and JDK;
    /// the version code and the upload stay on this system
    #[arg(long, conflicts_with_all = ["jdk", "sdk"])]
    pub(crate) docker: bool,
    /// The track to release on; else release.track of droidless.yml, else internal
    #[arg(long, value_name = "TRACK")]
    pub(crate) track: Option<String>,
    #[command(flatten)]
    pub(crate) strict: StrictFlag,
    #[command(flatten)]
    pub(crate) release: ReleaseFlags,
    #[command(flatten)]
    pub(crate) commit: CommitArgs,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

impl Cli {
    /// Moves `run`'s `<dir>` into `--project`, which every stage reads the project from (D26).
    ///
    /// # Errors
    ///
    /// Fails in the `usage` stage when both name the project.
    pub(crate) fn project_from_run(&mut self) -> Result<()> {
        let Commands::Run(args) = &mut self.command else {
            return Ok(());
        };
        let Some(dir) = args.dir.take() else {
            return Ok(());
        };
        if self.global.project.is_some() {
            return Err(Error::new(
                Stage::Usage,
                "run's <dir> and --project both name the project",
            )
            .with_fix("pass only one of them"));
        }
        if self.global.config.is_some() {
            return Err(Error::new(
                Stage::Usage,
                "run's <dir> and --config both name the project",
            )
            .with_fix("pass only one of them"));
        }
        self.global.project = Some(dir);
        Ok(())
    }
}

/// Where the Android SDK and the JDK are, for the commands that build, run or sign.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct ToolFlags {
    /// The Android SDK to use, instead of the one in the config or the cache
    #[arg(long, value_name = "PATH")]
    pub(crate) sdk: Option<PathBuf>,
    /// The JDK to use, instead of the one in the config or on the path
    #[arg(long, value_name = "PATH")]
    pub(crate) jdk: Option<PathBuf>,
}

#[cfg(test)]
#[path = "cli_test.rs"]
mod tests;

/// `droidless builds …`
#[derive(Debug, clap::Args)]
pub(crate) struct BuildsArgs {
    #[command(subcommand)]
    pub(crate) command: BuildsCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum BuildsCommand {
    /// The bundles and APKs on Play, newest version code first
    List,
    /// One build: its bundle, its APK and the APKs Play generated from it
    Show(BuildArgs),
    /// Wait until Play has processed a build
    Wait(BuildsWaitArgs),
    /// Download the universal APK Play generated from a bundle
    Download(BuildsDownloadArgs),
    /// The symbols of a build
    Symbols(BuildsSymbolsArgs),
}

/// `droidless builds download`.
#[derive(Debug, clap::Args)]
pub(crate) struct BuildsDownloadArgs {
    /// The build's version code
    #[arg(value_name = "VERSION_CODE", value_parser = clap::value_parser!(i32).range(1..))]
    pub(crate) version_code: i32,
    /// Where to write the APK; the file must not exist
    #[arg(long, value_name = "PATH")]
    pub(crate) out: PathBuf,
    /// The APK to download, when Play generated them for several signing keys
    #[arg(long, value_name = "ID")]
    pub(crate) download_id: Option<String>,
}

/// `droidless builds symbols …`
#[derive(Debug, clap::Args)]
pub(crate) struct BuildsSymbolsArgs {
    #[command(subcommand)]
    pub(crate) command: BuildsSymbolsCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum BuildsSymbolsCommand {
    /// Upload a deobfuscation file for a build
    Upload(SymbolsUploadArgs),
}

/// `droidless builds symbols upload`.
#[derive(Debug, clap::Args)]
pub(crate) struct SymbolsUploadArgs {
    /// The build's version code
    #[arg(value_name = "VERSION_CODE", value_parser = clap::value_parser!(i32).range(1..))]
    pub(crate) version_code: i32,
    /// The mapping or symbols file
    #[arg(long, value_name = "PATH")]
    pub(crate) file: PathBuf,
    /// What the file is: a ProGuard or R8 mapping, or native code symbols
    #[arg(
        long = "type",
        value_name = "TYPE",
        default_value = "proguard",
        value_parser = ["proguard", "native-code"]
    )]
    pub(crate) kind: String,
    #[command(flatten)]
    pub(crate) commit: CommitArgs,
    #[command(flatten)]
    pub(crate) dry: DryRun,
}

/// The build a command names.
#[derive(Debug, clap::Args)]
pub(crate) struct BuildArgs {
    /// The build's version code
    #[arg(value_name = "VERSION_CODE", value_parser = clap::value_parser!(i32).range(1..))]
    pub(crate) version_code: i32,
}

/// `droidless builds wait`.
#[derive(Debug, clap::Args)]
pub(crate) struct BuildsWaitArgs {
    /// The build's version code
    #[arg(value_name = "VERSION_CODE", value_parser = clap::value_parser!(i32).range(1..))]
    pub(crate) version_code: i32,
    /// How long to wait before giving up, such as 30m
    #[arg(long, default_value = "30m")]
    pub(crate) timeout: String,
    /// How long to wait between two checks, such as 30s
    #[arg(long, default_value = "30s")]
    pub(crate) every: String,
}
