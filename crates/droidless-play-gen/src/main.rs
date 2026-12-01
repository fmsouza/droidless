//! droidless-play-gen: turns Google's androidpublisher v3 discovery document into the Rust code of
//! `droidless-play`. A developer tool, run by `just gen-api` and `just pin-api`; never part of the
//! shipped binary, so this file alone reads its arguments, writes to stderr and sets the exit code.

mod canonical;
mod emit;
mod methods;
mod model;
mod names;
mod types;

use std::ffi::OsString;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use droidless_core::{Error, OsRandom, Random, Result, Stage, fs};

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match run(&args, &OsRandom) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // Nowhere is left to report a failure to write the error itself.
            let _ = writeln!(std::io::stderr(), "{error}");
            ExitCode::from(2)
        }
    }
}

/// `generate <document> <out-dir>`: the generated surface of the document, written into
/// `out-dir`. `canonical <in> <out>`: the document at `in`, written to `out` in canonical form.
fn run(args: &[OsString], random: &dyn Random) -> Result<()> {
    match args {
        [command, document, out] if command == "generate" => {
            let document = model::parse(&fs::read(Path::new(document))?)?;
            emit::write(&document, Path::new(out), random)
        }
        [command, input, output] if command == "canonical" => {
            canonical::canonical(Path::new(input), Path::new(output), random)
        }
        _ => Err(Error::new(
            Stage::Usage,
            "droidless-play-gen takes generate <document> <out-dir> or canonical <in> <out>",
        )
        .with_fix("run it through just gen-api or just pin-api")),
    }
}

#[cfg(test)]
#[path = "main_test.rs"]
mod tests;
