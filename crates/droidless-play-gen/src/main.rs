//! droidless-play-gen: turns Google's androidpublisher v3 and playdeveloperreporting v1beta1
//! discovery documents into the Rust code of `droidless-play`. A developer tool, run by
//! `just gen-api` and `just pin-api`; never part of the shipped binary, so this file alone reads
//! its arguments, writes to stderr and sets the exit code.

mod canonical;
mod drift;
mod emit;
mod methods;
mod model;
mod names;
mod profile;
mod types;

use std::ffi::OsString;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use droidless_core::{Error, OsRandom, Random, Result, Stage, fs};

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match run(&args, &OsRandom) {
        Ok(Outcome::Done) => ExitCode::SUCCESS,
        Ok(Outcome::Differs) => ExitCode::from(1),
        Err(error) => {
            // Nowhere is left to report a failure to write the error itself.
            let _ = writeln!(std::io::stderr(), "{error}");
            ExitCode::from(2)
        }
    }
}

/// What a command that succeeded found: `drift` alone can find a difference.
#[derive(Debug, PartialEq)]
enum Outcome {
    Done,
    Differs,
}

/// `generate <document> <out-dir>`: the generated surface of the document, written into
/// `out-dir`. `canonical <in> <out>`: the document at `in`, written to `out` in canonical form.
/// `drift <pinned> <live> --summary <file>`: exit 0 when the live document matches the pin, 1 when
/// it differs (the summary is written), 2 on an error.
fn run(args: &[OsString], random: &dyn Random) -> Result<Outcome> {
    match args {
        [command, document, out] if command == "generate" => {
            let document = model::parse(&fs::read(Path::new(document))?)?;
            emit::write(&document, Path::new(out), random)?;
            Ok(Outcome::Done)
        }
        [command, input, output] if command == "canonical" => {
            canonical::canonical(Path::new(input), Path::new(output), random)?;
            Ok(Outcome::Done)
        }
        [command, pinned, live, flag, summary] if command == "drift" && flag == "--summary" => {
            let differs = drift::compare_files(
                Path::new(pinned),
                Path::new(live),
                Path::new(summary),
                random,
            )?;
            Ok(if differs { Outcome::Differs } else { Outcome::Done })
        }
        _ => Err(Error::new(
            Stage::Usage,
            "droidless-play-gen takes generate <document> <out-dir>, canonical <in> <out> or drift <pinned> <live> --summary <file>",
        )
        .with_fix("run it through just gen-api or just pin-api")),
    }
}

#[cfg(test)]
#[path = "main_test.rs"]
mod tests;
