use base64::engine::general_purpose::STANDARD;
use droidless_core::{Command, Secret};

use super::*;

const PASSWORD: &[u8] = b"store-pass-6d1e";
const KEY_PASSWORD: &[u8] = b"key-pass-93ac";
const KEYSTORE: &[u8] = b"\x30\x82\x0a\x1bkeystore-body-q7w3e9r1t5y8u2i6o4p0";

/// A sign container's command with the key on stdin and nothing else of it.
fn clean() -> Command {
    Command::new("docker")
        .arg("run")
        .arg("-e")
        .arg("HOME=/tmp")
        .arg("droidless:0.0.0-jdk17")
        .stdin_secret(&Secret::new(KEYSTORE.to_vec()))
}

fn found(command: &Command) -> Vec<String> {
    secrets_outside_stdin(command, &[PASSWORD, KEY_PASSWORD], KEYSTORE)
}

#[test]
fn finds_nothing_when_the_key_is_only_on_stdin() {
    // Arrange
    let command = clean();
    // Act
    let found = found(&command);
    // Assert
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn finds_the_argument_when_it_holds_a_password() {
    // Arrange
    let leak = format!("--label=x{}", String::from_utf8_lossy(KEY_PASSWORD));
    let command = clean().arg(leak);
    // Act
    let found = found(&command);
    // Assert
    assert_eq!(found, ["argument 4 holds a password"]);
}

#[test]
fn finds_the_argument_when_it_holds_eight_raw_bytes_of_the_keystore() {
    // Arrange
    let leak = String::from_utf8_lossy(&KEYSTORE[10..18]).into_owned();
    let command = clean().arg(format!("a{leak}b"));
    // Act
    let found = found(&command);
    // Assert
    assert_eq!(found, ["argument 4 holds a run of the keystore"]);
}

#[test]
fn finds_the_argument_when_it_holds_the_keystore_in_base64_at_any_alignment() {
    // Arrange
    let commands: Vec<Command> = (0..3)
        .map(|start| {
            let encoded = STANDARD.encode(&KEYSTORE[start..]);
            clean().arg(encoded[4..12].to_owned())
        })
        .collect();
    // Act
    let found: Vec<Vec<String>> = commands.iter().map(found).collect();
    // Assert
    for one in found {
        assert_eq!(one, ["argument 4 holds a run of the keystore"]);
    }
}

#[test]
fn finds_the_variable_when_an_env_option_names_a_password_in_any_form() {
    // Arrange
    let command = clean()
        .arg("-e")
        .arg("STOREPASS")
        .arg("--env=KEY_PASSWORD=x")
        .arg("-eDROIDLESS_PASS")
        .arg("--env")
        .arg("Passphrase");
    // Act
    let found = found(&command);
    // Assert
    assert_eq!(
        found,
        [
            "argument 5 names the variable STOREPASS",
            "argument 6 names the variable KEY_PASSWORD",
            "argument 7 names the variable DROIDLESS_PASS",
            "argument 9 names the variable Passphrase",
        ]
    );
}

#[test]
fn finds_the_option_when_an_env_file_is_given() {
    // Arrange
    let command = clean().arg("--env-file").arg("key.env");
    // Act
    let found = found(&command);
    // Assert
    assert_eq!(found, ["argument 4 gives an env file"]);
}

#[test]
fn finds_the_variable_when_env_or_secret_env_carries_the_key() {
    // Arrange
    let password = String::from_utf8_lossy(PASSWORD).into_owned();
    let command = clean()
        .env("DROIDLESS_STOREPASS", "x")
        .env("TOOL", password)
        .secret_env("ANY", &Secret::new(b"y".to_vec()));
    // Act
    let found = found(&command);
    // Assert
    assert_eq!(
        found,
        [
            "env names the variable DROIDLESS_STOREPASS",
            "env TOOL holds a password",
            "secret_env sets ANY",
        ]
    );
}

#[test]
fn finds_the_missing_stdin_when_the_key_is_not_on_stdin() {
    // Arrange
    let command = Command::new("docker").arg("run");
    // Act
    let found = found(&command);
    // Assert
    assert_eq!(found, ["there is no stdin to carry the key"]);
}

#[test]
fn skips_an_empty_password_when_the_key_has_none() {
    // Arrange
    let command = clean();
    // Act
    let found = secrets_outside_stdin(&command, &[PASSWORD, b""], KEYSTORE);
    // Assert
    assert!(found.is_empty(), "{found:?}");
}
