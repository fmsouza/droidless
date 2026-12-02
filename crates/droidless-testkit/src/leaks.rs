//! What a command would leak of an upload key outside its stdin.

use std::collections::HashSet;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use droidless_core::Command;

/// The length of a run of the keystore, raw or in base64, that no argument may hold.
const RUN: usize = 8;

/// Every place `command` holds a secret outside its stdin; empty when it holds none.
///
/// A place is found when the program, an argument or a variable of `env` holds one of `passwords`
/// or any 8-byte run of `keystore`, raw or in base64 at any of its three alignments; when an `-e`
/// or `--env` names a variable whose name holds `PASS`, or when `--env-file` is given; when a
/// variable of `env` is so named; when `secret_env` is not empty; and when there is no stdin. An
/// empty password is skipped. A finding names the place, never the secret.
#[must_use]
pub fn secrets_outside_stdin(
    command: &Command,
    passwords: &[&[u8]],
    keystore: &[u8],
) -> Vec<String> {
    let runs = keystore_runs(keystore);
    let holds = |text: &str| -> Option<&'static str> {
        let bytes = text.as_bytes();
        if passwords
            .iter()
            .any(|password| !password.is_empty() && contains(bytes, password))
        {
            return Some("a password");
        }
        if bytes.windows(RUN).any(|run| runs.contains(run)) {
            return Some("a run of the keystore");
        }
        None
    };
    let mut found = Vec::new();
    if let Some(what) = holds(&command.program) {
        found.push(format!("the program holds {what}"));
    }
    for (index, arg) in command.args.iter().enumerate() {
        if let Some(what) = holds(arg) {
            found.push(format!("argument {index} holds {what}"));
        }
    }
    for (index, name) in env_names(&command.args) {
        if names_a_password(&name) {
            found.push(format!("argument {index} names the variable {name}"));
        }
    }
    for (index, arg) in command.args.iter().enumerate() {
        if arg == "--env-file" || arg.starts_with("--env-file=") {
            found.push(format!("argument {index} gives an env file"));
        }
    }
    for (name, value) in &command.env {
        if names_a_password(name) {
            found.push(format!("env names the variable {name}"));
        }
        if let Some(what) = holds(value) {
            found.push(format!("env {name} holds {what}"));
        }
    }
    for (name, _) in &command.secret_env {
        found.push(format!("secret_env sets {name}"));
    }
    if command.stdin.is_none() {
        found.push("there is no stdin to carry the key".to_owned());
    }
    found
}

/// Every 8-byte run of the keystore, raw and in base64 from each of its first three bytes, so a
/// copy encoded at any alignment is found.
fn keystore_runs(keystore: &[u8]) -> HashSet<Vec<u8>> {
    let mut runs: HashSet<Vec<u8>> = keystore.windows(RUN).map(<[u8]>::to_vec).collect();
    for start in 0..3 {
        if let Some(rest) = keystore.get(start..) {
            let encoded = STANDARD.encode(rest);
            runs.extend(encoded.as_bytes().windows(RUN).map(<[u8]>::to_vec));
        }
    }
    runs
}

/// Whether `haystack` holds `needle` anywhere.
fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// The names `docker run` would set from the arguments: `-e NAME[=…]`, `--env NAME[=…]`,
/// `--env=NAME[=…]` and `-eNAME[=…]`, each with the index of the argument that holds it.
fn env_names(args: &[String]) -> Vec<(usize, String)> {
    let mut names = Vec::new();
    for (index, arg) in args.iter().enumerate() {
        let value = if arg == "-e" || arg == "--env" {
            args.get(index + 1).map(|next| (index + 1, next.as_str()))
        } else {
            arg.strip_prefix("--env=")
                .or_else(|| arg.strip_prefix("-e").filter(|rest| !rest.is_empty()))
                .map(|rest| (index, rest))
        };
        if let Some((at, value)) = value {
            let name = value.split('=').next().unwrap_or(value);
            names.push((at, name.to_owned()));
        }
    }
    names
}

/// Whether a variable's name says it holds a password.
fn names_a_password(name: &str) -> bool {
    name.to_ascii_uppercase().contains("PASS")
}

#[cfg(test)]
#[path = "leaks_test.rs"]
mod tests;
