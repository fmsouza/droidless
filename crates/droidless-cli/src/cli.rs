//! The command line: the shared options every command accepts.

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
