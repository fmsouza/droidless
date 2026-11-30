mod app;
mod cli;
mod commands;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the handlers of Tasks 28 to 30 use the store, the vault and the questions"
    )
)]
mod context;
mod registry;
mod settings;

use std::io::IsTerminal;
use std::process::ExitCode;

use droidless_core::{Env, Messages};

fn main() -> ExitCode {
    // Best effort: a system that refuses leaves the process as it was, and droidless still runs.
    let _ = droidless_sys::harden_process();
    let args = std::env::args_os().collect();
    let stdin = std::io::stdin();
    let terminal = stdin.is_terminal();
    let code = app::run(
        args,
        &Env::from_process(),
        app::Io {
            input: &mut stdin.lock(),
            out: &mut std::io::stdout().lock(),
            messages: Messages::new(Box::new(std::io::stderr())),
            terminal,
        },
    );
    ExitCode::from(code)
}
