//! Signing an Android App Bundle with the upload key: finding the key in the environment or the
//! secret store, the short-lived keystore file `keytool` and `jarsigner` read, making and importing
//! a key with `keytool`, and signing with `jarsigner`.
//!
//! No password ever reaches an argument: each goes to the child in its own environment, named by
//! `-storepass:env NAME` and its kin (D17). The keystore reaches a child only as a file it reads
//! by path, removed on every return and when droidless is killed (D18).

use std::path::Path;
use std::time::Duration;

use droidless_core::{
    Command, EnvPolicy, Error, Output, ProcessRunner, Result, Secret, Stage, Streams, quoted,
};

mod jarsigner;
mod key;
mod keystore;
mod keytool;

pub use jarsigner::{Signed, sigalg, sign_bundle};
pub use key::{UploadKey, resolve_upload_key};
pub use keystore::{TempKeystore, keystore_dir, reserve_keystore, sweep_stale, write_keystore};
pub use keytool::{Made, certificate, create_key, import_key};

/// How long `keytool` or `jarsigner` may run.
const TOOL_TIMEOUT: Duration = Duration::from_secs(120);
/// How many of a failed tool's last lines its error quotes.
const QUOTED_LINES: usize = 20;
/// The longest a quoted line may be.
const QUOTED_LINE_MAX: usize = 300;

/// A `Command` for the JDK tool `name`: `<java_home>/bin/<name>` (`.exe` on Windows), with
/// droidless's secrets kept from it, its output captured and a deadline.
pub(crate) fn tool(java_home: &Path, name: &str) -> Command {
    let file = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    let program = java_home.join("bin").join(file);
    Command::new(program.to_string_lossy().into_owned())
        .env_policy(EnvPolicy::Tool)
        .streams(Streams::Captured)
        .timeout(TOOL_TIMEOUT)
}

/// Runs `command` (the JDK tool `name`) and refuses any exit status but 0, with `fix` as the
/// error's fix. A tool that cannot start or overruns its deadline is a `[sign]` error too.
pub(crate) fn run_tool(
    runner: &dyn ProcessRunner,
    command: &Command,
    name: &str,
    passwords: &[&Secret],
    fix: &str,
) -> Result<Output> {
    let output = runner
        .run(command)
        .map_err(|e| e.restaged(Stage::Run, Stage::Sign))?;
    if output.status != 0 {
        return Err(failed(name, &output, passwords, fix));
    }
    Ok(output)
}

/// The error of a tool that exited with a failure: its last lines of output, stdout then stderr
/// (`keytool` and `jarsigner` print their own errors on stdout), each made one line with no
/// ` — `, with any of `passwords` replaced. Stdin is never quoted: nothing is sent on it.
fn failed(name: &str, output: &Output, passwords: &[&Secret], fix: &str) -> Error {
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push('\n');
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    for password in passwords {
        let shown = String::from_utf8_lossy(password.expose());
        if !shown.is_empty() {
            text = text.replace(shown.as_ref(), "<password>");
        }
    }
    let lines: Vec<String> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| quoted(line, QUOTED_LINE_MAX))
        .collect();
    let last = lines
        .get(lines.len().saturating_sub(QUOTED_LINES)..)
        .unwrap_or_default();
    let cause = if last.is_empty() {
        format!(
            "{name} failed with exit {} and printed nothing",
            output.status
        )
    } else {
        format!(
            "{name} failed with exit {}: {}",
            output.status,
            last.join("; ")
        )
    };
    Error::new(Stage::Sign, cause).with_fix(fix)
}

#[cfg(test)]
#[path = "support_test.rs"]
mod support;
