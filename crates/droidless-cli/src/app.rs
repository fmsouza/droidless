//! Parse the command line, dispatch it and map failures to exit codes.

use std::ffi::OsString;
use std::io::{BufRead, Write};

use clap::Parser;
use clap::error::ErrorKind;
use droidless_core::{Env, Error, Messages, OutputMode, Result, Stage, Ui};

use crate::cli::{Cli, Commands};
use crate::commands;
use crate::context::{Context, Seams};
use crate::registry::{path_of, prompts_of};
use crate::settings::Settings;

/// The process's streams, and whether stdin and stdout are terminals.
pub(crate) struct Io<'a> {
    pub(crate) input: &'a mut dyn BufRead,
    pub(crate) out: &'a mut dyn Write,
    pub(crate) messages: Messages,
    pub(crate) terminal: bool,
    pub(crate) stdout_terminal: bool,
}

/// Run droidless with `args` (the program name first) and return the exit code.
pub(crate) fn run(args: Vec<OsString>, env: &Env, io: Io<'_>) -> u8 {
    run_with(args, env, Seams::real(env), io)
}

/// `run`, with the seams given.
pub(crate) fn run_with(args: Vec<OsString>, env: &Env, seams: Seams, io: Io<'_>) -> u8 {
    let Io {
        input,
        out,
        messages,
        terminal,
        stdout_terminal,
    } = io;
    let mut cli = match Cli::try_parse_from(args) {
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
    // The agent is started with an empty environment: it needs no directories, config or
    // settings, so it runs before any of them is read.
    if let Commands::Agent(args) = &cli.command {
        return finish(
            &mut Ui::new(out, messages, OutputMode::Human),
            commands::agent(args),
        );
    }
    let prompts = prompts_of(&cli.command);
    let settings = match Settings::from(&cli.global, env, terminal, stdout_terminal, prompts) {
        Ok(settings) => settings,
        Err(error) => return finish(&mut Ui::new(out, messages, OutputMode::Human), Err(error)),
    };
    if let Err(error) = cli.project_from_run() {
        return finish(&mut Ui::new(out, messages, settings.mode), Err(error));
    }
    // The context owns the streams; a failure to build it is written to the messages directly.
    let report = messages.clone();
    let ui = Ui::new(out, messages, settings.mode);
    let path = path_of(&cli.command);
    let mut context = match Context::new(env, &cli.global, settings, seams, ui, input, path) {
        Ok(context) => context,
        Err(error) => {
            report.line(&error.to_string());
            return error.exit_code();
        }
    };
    let outcome = commands::run(&cli.command, &mut context);
    context.finish(&outcome);
    let code = finish(&mut context.ui, outcome);
    // A command that ran another program ends with that program's code.
    if code == 0 { context.exit } else { code }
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
