//! The command line: the shared options every command accepts, and the commands.

use std::path::PathBuf;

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
    /// The agent that holds the unlocked vault
    #[command(name = "__agent", hide = true)]
    Agent(AgentArgs),
}

/// `droidless secrets …`
#[derive(Debug, clap::Args)]
pub(crate) struct StoreArgs {
    #[command(subcommand)]
    pub(crate) command: SecretsCommand,
}

#[derive(Debug, clap::Subcommand)]
pub(crate) enum SecretsCommand {
    /// Which adapter holds the secrets, and why
    Status,
    /// The names of the stored secrets
    List,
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

/// `--dry-run`, for a command that changes something.
#[derive(Debug, clap::Args)]
pub(crate) struct DryRun {
    /// Show what would change and change nothing
    #[arg(long)]
    pub(crate) dry_run: bool,
}

/// `droidless unlock`.
#[derive(Debug, clap::Args)]
pub(crate) struct UnlockArgs {}

/// `droidless session`.
#[derive(Debug, clap::Args)]
pub(crate) struct SessionArgs {}

/// `droidless __agent`.
#[derive(Debug, clap::Args)]
pub(crate) struct AgentArgs {}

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
    #[arg(long, global = true, value_name = "OVERLAY")]
    pub(crate) config: Option<PathBuf>,
}

#[cfg(test)]
#[path = "cli_test.rs"]
mod tests;
