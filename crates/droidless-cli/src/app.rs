//! Parse the command line, dispatch it and map failures to exit codes.

use std::ffi::OsString;
use std::io::Write;

use clap::error::ErrorKind;
use clap::{CommandFactory, Parser};
use droidless_core::{Env, Error, OutputMode, Stage, Ui};

use crate::cli::Cli;

/// Run droidless with `args` (the program name first) and return the exit code.
pub(crate) fn run(args: Vec<OsString>, _env: &Env, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    if args.len() <= 1 {
        let _ = write!(err, "{}", Cli::command().render_help());
        return Stage::Usage.exit_code();
    }
    match Cli::try_parse_from(args) {
        Ok(_cli) => 0,
        Err(failure) => match failure.kind() {
            ErrorKind::DisplayHelp => {
                let _ = write!(out, "{}", failure.render());
                let _ = out.flush();
                0
            }
            ErrorKind::DisplayVersion => {
                let version = format!("droidless {}", env!("CARGO_PKG_VERSION"));
                let mut ui = Ui::new(out, err, OutputMode::Human);
                match ui.result(&version, &version) {
                    Ok(()) => 0,
                    Err(error) => {
                        ui.error(&error);
                        error.exit_code()
                    }
                }
            }
            _ => {
                let rendered = failure.to_string();
                let first_line = rendered.lines().next().unwrap_or_default();
                let cause = first_line.strip_prefix("error: ").unwrap_or(first_line);
                let error = Error::new(Stage::Usage, cause).with_fix("run droidless --help");
                Ui::new(out, err, OutputMode::Human).error(&error);
                error.exit_code()
            }
        },
    }
}
