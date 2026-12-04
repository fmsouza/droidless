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
use zeroize::Zeroizing;

mod jarsigner;
mod key;
mod keystore;
mod keytool;

pub use jarsigner::{Signed, check_signed, sigalg, sign_bundle};
pub use key::{UploadKey, resolve_upload_key, upload_key_variables};
pub use keystore::{TempKeystore, keystore_dir, reserve_keystore, sweep_stale, write_keystore};
pub use keytool::{Made, certificate, create_key, import_key};

/// How long `keytool` or `jarsigner` may run.
const TOOL_TIMEOUT: Duration = Duration::from_secs(120);
/// How many of a failed tool's last lines its error quotes.
const QUOTED_LINES: usize = 20;
/// The longest a quoted line may be.
const QUOTED_LINE_MAX: usize = 300;
/// The shortest password a failed tool's output is quoted with: a shorter one could be a word of
/// it by chance. droidless's own passwords are 43 characters.
const QUOTED_PASSWORD_MIN: usize = 16;

/// A `Command` for the JDK tool `name`: `<java_home>/bin/<name>` (`.exe` on Windows), with
/// droidless's secrets and the variables named in `scrub` kept from it, its output captured and a
/// deadline.
pub(crate) fn tool(java_home: &Path, name: &str, scrub: &[String]) -> Command {
    let file = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    let program = java_home.join("bin").join(file);
    Command::new(program.to_string_lossy().into_owned())
        .env_policy(EnvPolicy::Tool)
        .scrub(scrub.iter().cloned())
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
        return Err(tool_failed(name, &output, passwords, fix));
    }
    Ok(output)
}

/// The fix when a tool cannot read the upload keystore: the file itself is damaged, so the alias
/// and the passwords are not the cause (#22).
pub const DAMAGED_KEYSTORE_FIX: &str = "the upload keystore is damaged: a keystore kept as text \
     loses its bytes; set it again from the keystore file, in base64 in its variable or as the \
     path in its _FILE variable";

/// Whether a tool's output says it could not read the keystore at all: `keytool` and `jarsigner`
/// on a PKCS #12 or JKS file damaged past its first bytes.
fn cannot_read_keystore(printed: &[u8]) -> bool {
    let text = String::from_utf8_lossy(printed);
    [
        "Unrecognized keystore format",
        "Invalid keystore format",
        "DerInputStream",
    ]
    .iter()
    .any(|said| text.contains(said))
}

/// The error of a tool that exited with a failure: its last lines of output, stdout then stderr
/// (`keytool` and `jarsigner` print their own errors on stdout), each made one line with no
/// ` — `. Stdin is never quoted: for the sign container, it holds the key itself. `name` names
/// the tool in the cause; the error is `[sign]` (14).
///
/// When any of `passwords` could show through the output, none of it is quoted, and the cause
/// names only the tool and its exit status: a password that appears in it, and one short enough
/// to be an ordinary word of it, such as `password` in `keystore password was incorrect`.
/// Replacing it with a placeholder would state it all the same.
#[must_use]
pub fn tool_failed(name: &str, output: &Output, passwords: &[&Secret], fix: &str) -> Error {
    let mut printed = output.stdout.to_vec();
    printed.push(b'\n');
    printed.extend_from_slice(&output.stderr);
    let printed = Zeroizing::new(printed);
    let fix = if cannot_read_keystore(&printed) {
        DAMAGED_KEYSTORE_FIX
    } else {
        fix
    };
    if passwords
        .iter()
        .any(|password| could_show(password.expose(), &printed))
    {
        return Error::new(
            Stage::Sign,
            format!(
                "{name} failed with exit {}; droidless withholds its output, which could show \
                 the password",
                output.status
            ),
        )
        .with_fix(fix);
    }
    let text = String::from_utf8_lossy(&printed);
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

/// Whether quoting `printed` could show `password`: it is in it, or it is shorter than
/// [`QUOTED_PASSWORD_MIN`] bytes. An empty password shows nothing.
fn could_show(password: &[u8], printed: &[u8]) -> bool {
    !password.is_empty()
        && (password.len() < QUOTED_PASSWORD_MIN
            || printed.windows(password.len()).any(|run| run == password))
}

#[cfg(test)]
#[path = "support_test.rs"]
mod support;
