//! The one place options and environment variables become an output mode and
//! an interaction.

use droidless_core::{Env, Interaction, OutputMode, Result};

use crate::cli::GlobalArgs;
use crate::registry::Prompts;

/// How a command writes and whether it may ask.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Settings {
    pub(crate) mode: OutputMode,
    pub(crate) interaction: Interaction,
    pub(crate) verbose: bool,
    /// Whether stdout is a terminal: `docker run -t` needs stdin and stdout to be one (M7b D6).
    pub(crate) stdout_terminal: bool,
}

impl Settings {
    /// `--json` picks JSON; `--yes` answers yes; `--no-input`, `DROIDLESS_NO_INPUT`
    /// or a command that never asks turns asking off; `terminal` says whether
    /// stdin is one, `stdout_terminal` whether stdout is.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when `DROIDLESS_NO_INPUT` is not a boolean,
    /// even when `--no-input` is given.
    pub(crate) fn from(
        global: &GlobalArgs,
        env: &Env,
        terminal: bool,
        stdout_terminal: bool,
        prompts: Prompts,
    ) -> Result<Self> {
        let variable = env.no_input()?;
        Ok(Self {
            mode: if global.json {
                OutputMode::Json
            } else {
                OutputMode::Human
            },
            interaction: Interaction {
                yes: global.yes,
                no_input: variable || global.no_input || prompts == Prompts::Never,
                terminal,
            },
            verbose: global.verbose,
            stdout_terminal,
        })
    }
}

#[cfg(test)]
#[path = "settings_test.rs"]
mod tests;
