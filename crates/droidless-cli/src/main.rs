mod app;
mod cli;

use std::process::ExitCode;

use droidless_core::Env;

fn main() -> ExitCode {
    let args = std::env::args_os().collect();
    let code = app::run(
        args,
        &Env::from_process(),
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    );
    ExitCode::from(code)
}
