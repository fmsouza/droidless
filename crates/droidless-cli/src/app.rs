//! Parse the command line, dispatch it and map failures to exit codes.

use std::ffi::OsString;
use std::io::{BufRead, Write};

use clap::Parser;
use clap::error::ErrorKind;
use droidless_core::{Env, Error, Messages, OutputMode, Result, Stage, Ui};

use crate::cli::Cli;
use crate::commands;
use crate::registry::prompts_of;
use crate::settings::Settings;

/// The process's streams, and whether stdin is a terminal.
pub(crate) struct Io<'a> {
    pub(crate) input: &'a mut dyn BufRead,
    pub(crate) out: &'a mut dyn Write,
    pub(crate) messages: Messages,
    pub(crate) terminal: bool,
}

/// Run droidless with `args` (the program name first) and return the exit code.
pub(crate) fn run(args: Vec<OsString>, env: &Env, io: Io<'_>) -> u8 {
    let Io {
        input,
        out,
        messages,
        terminal,
    } = io;
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(failure) => {
            // No arguments, or a command group with no command: its help, as a usage failure.
            if failure.kind() == ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand {
                messages.line(failure.render().to_string().trim_end());
                return Stage::Usage.exit_code();
            }
            let mut ui = Ui::new(out, messages, OutputMode::Human);
            let outcome = match failure.kind() {
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
                    ui.text(&failure.render().to_string())
                }
                _ => {
                    let rendered = failure.to_string();
                    let first_line = rendered.lines().next().unwrap_or_default();
                    let cause = first_line.strip_prefix("error: ").unwrap_or(first_line);
                    Err(Error::new(Stage::Usage, cause).with_fix("run droidless --help"))
                }
            };
            return finish(&mut ui, outcome);
        }
    };
    let settings = match Settings::from(&cli.global, env, terminal, prompts_of(&cli.command)) {
        Ok(settings) => settings,
        Err(error) => return finish(&mut Ui::new(out, messages, OutputMode::Human), Err(error)),
    };
    let mut ui = Ui::new(out, messages, settings.mode);
    let outcome = commands::run(&cli.command, &settings, &mut ui, input);
    finish(&mut ui, outcome)
}

/// Exit 0, or print the error and exit with its code.
fn finish(ui: &mut Ui<'_>, outcome: Result<()>) -> u8 {
    match outcome {
        Ok(()) => 0,
        Err(error) => {
            ui.error(&error);
            error.exit_code()
        }
    }
}

#[cfg(test)]
#[path = "app_test.rs"]
mod tests;
