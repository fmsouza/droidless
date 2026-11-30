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
pub(crate) struct ImportArgs {}

/// `droidless secrets export`.
#[derive(Debug, clap::Args)]
pub(crate) struct ExportArgs {}

/// `droidless secrets rm`.
#[derive(Debug, clap::Args)]
pub(crate) struct RmArgs {}

/// `droidless secrets migrate`.
#[derive(Debug, clap::Args)]
pub(crate) struct MigrateArgs {}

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
