mod app;
mod cli;
mod commands;
mod registry;
mod settings;

use std::io::IsTerminal;
use std::process::ExitCode;

use droidless_core::{Env, Messages};

fn main() -> ExitCode {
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
