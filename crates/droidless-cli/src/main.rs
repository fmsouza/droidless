mod app;
mod cli;
mod commands;
mod context;
mod registry;
mod settings;

#[cfg(test)]
#[path = "home_test.rs"]
mod home;

use std::io::IsTerminal;
use std::process::ExitCode;

use droidless_core::{Env, Messages};

fn main() -> ExitCode {
    // Best effort: a system that refuses leaves the process as it was, and droidless still runs.
    let _ = droidless_sys::harden_process();
    droidless_sys::cleanup::install();
    let args = std::env::args_os().collect();
    let stdin = std::io::stdin();
    let terminal = stdin.is_terminal();
    let stdout = std::io::stdout();
    let stdout_terminal = stdout.is_terminal();
    let code = app::run(
        args,
        &Env::from_process(),
        app::Io {
            input: &mut stdin.lock(),
            out: &mut stdout.lock(),
            messages: Messages::new(Box::new(std::io::stderr())),
            terminal,
            stdout_terminal,
        },
    );
    ExitCode::from(code)
}
