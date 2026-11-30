use std::collections::BTreeMap;

use base64::engine::general_purpose::STANDARD;
use droidless_core::{Secret, Stage};
use droidless_secrets::{Entry, EntryName, Kind, Metadata};
use droidless_testkit::SequenceRandom;
use serde_json::{Value, json};

use super::*;

const KDF: KdfParams = KdfParams {
    log_n: 10,
    r: 8,
    p: 1,
};

fn secret(text: &str) -> Secret {
    Secret::new(text.as_bytes().to_vec())
}

fn name(text: &str) -> EntryName {
    EntryName::parse(text).unwrap()
}

fn entry(text: &str) -> Entry {
    let name = name(text);
    Entry {
        metadata: Metadata {
            kind: Kind::ServiceAccount,
            developer: name.developer().map(str::to_string),
            created: 1_700_000_000,
            expires: None,
            fields: BTreeMap::new(),
        },
        name,
    }
}

/// A vault under `pass` holding `A@1` = `s3cret`, and its data key.
fn vault_with_a(random: &SequenceRandom) -> (VaultFile, Secret) {
    let (mut file, key) = new_vault(&secret("pass"), KDF, random).unwrap();
    seal_entry(&mut file, &entry("A@1"), &secret("s3cret"), &key, random).unwrap();
    (file, key)
}

fn edit(text: &str, change: impl FnOnce(&mut Value)) -> String {
    let mut value: Value = serde_json::from_str(text).unwrap();
    change(&mut value);
    serde_json::to_string(&value).unwrap()
}

/// Parses `text`, unwraps the key with `pass` and opens every listed entry.
fn open_all(text: &str) -> droidless_core::Result<Vec<Secret>> {
    let file = VaultFile::parse(text.as_bytes())?;
    let key = unwrap_key(&file, &secret("pass"))?;
    let mut opened = Vec::new();
    for entry in file.entries()? {
        opened.extend(open_entry(&file, &entry.name, &key)?);
    }
    Ok(opened)
}

#[test]
fn open_entry_returns_the_secret_when_the_passphrase_is_right() {
    // Arrange
    let random = SequenceRandom::new();
    let (file, _) = vault_with_a(&random);
    // Act
    let text = file.render().unwrap();
    let parsed = VaultFile::parse(text.as_bytes()).unwrap();
    let key = unwrap_key(&parsed, &secret("pass")).unwrap();
    let opened = open_entry(&parsed, &name("A@1"), &key).unwrap().unwrap();
    // Assert
    assert_eq!(opened.expose(), b"s3cret");
    assert!(!text.contains("s3cret"));
    assert!(open_entry(&parsed, &name("B"), &key).unwrap().is_none());
}

#[test]
fn open_entry_is_a_config_error_when_any_clear_field_was_altered() {
    // Arrange
    let random = SequenceRandom::new();
    let (file, _) = vault_with_a(&random);
    let text = file.render().unwrap();
    let id = file.id().to_string();
    let altered = [
        text.replace("A@1", "A@2"),
        text.replace("service-account", "generic"),
        text.replace(r#"\"expires\":null"#, r#"\"expires\":1"#),
        text.replace(&id, &"0".repeat(32)),
    ];
    // Act
    let results: Vec<_> = altered.iter().map(|text| open_all(text)).collect();
    // Assert
    assert_eq!(open_all(&text).unwrap().len(), 1);
    for (text, result) in altered.iter().zip(results) {
        assert_ne!(text, &file.render().unwrap());
        let error = result.err().unwrap();
        assert_eq!(error.stage(), Stage::Config, "{error}");
    }
}

#[test]
fn open_entry_names_the_entry_when_its_tag_fails() {
    // Arrange
    let random = SequenceRandom::new();
    let (file, key) = vault_with_a(&random);
    let text = file.render().unwrap();
    let altered = edit(&text, |v| {
        let sealed = v["entries"][0]["sealed"].as_str().unwrap();
        let mut bytes = STANDARD.decode(sealed).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        v["entries"][0]["sealed"] = json!(STANDARD.encode(bytes));
    });
    let parsed = VaultFile::parse(altered.as_bytes()).unwrap();
    // Act
    let error = open_entry(&parsed, &name("A@1"), &key).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[config] the entry A@1 was altered and is not used — remove it with droidless secrets rm A@1"
    );
}

#[test]
fn unwrap_key_is_the_same_error_when_the_passphrase_is_wrong_or_the_header_altered() {
    // Arrange
    let random = SequenceRandom::new();
    let (file, _) = vault_with_a(&random);
    let text = file.render().unwrap();
    let altered =
        VaultFile::parse(text.replace("\"logN\": 10", "\"logN\": 11").as_bytes()).unwrap();
    let check = edit(&text, |v| v["keyCheck"] = v["wrappedKey"].clone());
    let check = VaultFile::parse(check.as_bytes()).unwrap();
    // Act
    let wrong = unwrap_key(&file, &secret("wrong")).unwrap_err();
    let header = unwrap_key(&altered, &secret("pass")).unwrap_err();
    let key_check = unwrap_key(&check, &secret("pass")).unwrap_err();
    // Assert
    let expected = "[config] the passphrase is wrong, or the secret store was altered — try again";
    assert_eq!(wrong.to_string(), expected);
    assert_eq!(header.to_string(), expected);
    assert_eq!(key_check.to_string(), expected);
    assert_eq!(wrong.stage(), Stage::Config);
}

#[test]
fn rewrap_opens_with_the_new_passphrase_only_when_the_passphrase_changed() {
    // Arrange
    let random = SequenceRandom::new();
    let (file, key) = vault_with_a(&random);
    let entries_before =
        serde_json::from_str::<Value>(&file.render().unwrap()).unwrap()["entries"].clone();
    // Act
    let rewrapped = rewrap(&file, &key, &secret("new pass"), KDF, &random).unwrap();
    // Assert
    let parsed = VaultFile::parse(rewrapped.render().unwrap().as_bytes()).unwrap();
    assert_eq!(
        unwrap_key(&parsed, &secret("pass")).unwrap_err().stage(),
        Stage::Config
    );
    let new_key = unwrap_key(&parsed, &secret("new pass")).unwrap();
    assert_eq!(new_key.expose(), key.expose());
    let opened = open_entry(&parsed, &name("A@1"), &new_key)
        .unwrap()
        .unwrap();
    assert_eq!(opened.expose(), b"s3cret");
    let entries_after =
        serde_json::from_str::<Value>(&parsed.render().unwrap()).unwrap()["entries"].clone();
    assert_eq!(entries_after, entries_before);
    assert_eq!(parsed.id(), file.id());
}

#[test]
fn seal_entry_is_refused_when_the_file_needs_a_newer_reader() {
    // Arrange
    let random = SequenceRandom::new();
    let (file, key) = vault_with_a(&random);
    let text = edit(&file.render().unwrap(), |v| {
        v["minimumReaderVersion"] = json!(2)
    });
    let mut newer = VaultFile::parse(text.as_bytes()).unwrap();
    // Act
    let sealed = seal_entry(&mut newer, &entry("B"), &secret("b"), &key, &random);
    let rewrapped = rewrap(&newer, &key, &secret("new pass"), KDF, &random);
    // Assert
    let expected = "[config] the secret store is format version 2; this droidless writes version 1 — upgrade droidless";
    assert_eq!(sealed.unwrap_err().to_string(), expected);
    assert_eq!(rewrapped.unwrap_err().to_string(), expected);
    assert!(!newer.writable());
    assert!(file.writable());
    let key = unwrap_key(&newer, &secret("pass")).unwrap();
    let opened = open_entry(&newer, &name("A@1"), &key).unwrap().unwrap();
    assert_eq!(opened.expose(), b"s3cret");
}

#[test]
fn open_entry_is_refused_when_the_entry_was_written_by_a_newer_droidless() {
    // Arrange
    let random = SequenceRandom::new();
    let (file, key) = vault_with_a(&random);
    let text = edit(&file.render().unwrap(), |v| {
        v["entries"][0]["format"] = json!(2)
    });
    let newer = VaultFile::parse(text.as_bytes()).unwrap();
    // Act
    let error = open_entry(&newer, &name("A@1"), &key).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[config] the entry A@1 was written by a newer droidless — upgrade droidless"
    );
    assert_eq!(newer.entries().unwrap(), vec![entry("A@1")]);
}

#[test]
fn verify_key_is_a_config_error_when_the_key_is_another_stores() {
    // Arrange
    let random = SequenceRandom::new();
    let (file, key) = vault_with_a(&random);
    let (_, other_key) = new_vault(&secret("pass"), KDF, &random).unwrap();
    // Act
    let error = verify_key(&file, &other_key).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(verify_key(&file, &key).is_ok());
    assert!(verify_key(&file, &secret("short")).is_err());
}

#[test]
fn seal_entry_replaces_the_secret_when_the_name_is_already_there() {
    // Arrange
    let random = SequenceRandom::new();
    let (mut file, key) = vault_with_a(&random);
    // Act
    seal_entry(&mut file, &entry("A@1"), &secret("other"), &key, &random).unwrap();
    // Assert
    assert_eq!(file.entries().unwrap().len(), 1);
    let opened = open_entry(&file, &name("A@1"), &key).unwrap().unwrap();
    assert_eq!(opened.expose(), b"other");
}

#[test]
fn seal_entry_is_refused_when_the_key_is_another_stores() {
    // Arrange
    let random = SequenceRandom::new();
    let (mut file, _) = vault_with_a(&random);
    let (_, other_key) = new_vault(&secret("pass"), KDF, &random).unwrap();
    // Act
    let error = seal_entry(&mut file, &entry("B"), &secret("b"), &other_key, &random).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert_eq!(file.entries().unwrap().len(), 1);
}

#[test]
fn seal_uses_a_fresh_nonce_when_values_are_sealed_under_one_vault() {
    // Arrange
    let random = SequenceRandom::new();
    let (mut file, key) = vault_with_a(&random);
    // Act
    seal_entry(&mut file, &entry("B"), &secret("s3cret"), &key, &random).unwrap();
    // Assert
    let value: Value = serde_json::from_str(&file.render().unwrap()).unwrap();
    let mut sealed = vec![&value["wrappedKey"], &value["keyCheck"]];
    sealed.extend(
        value["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| &e["sealed"]),
    );
    let nonces: Vec<Vec<u8>> = sealed
        .iter()
        .map(|s| STANDARD.decode(s.as_str().unwrap()).unwrap()[..12].to_vec())
        .collect();
    for (i, nonce) in nonces.iter().enumerate() {
        assert!(!nonces[i + 1..].contains(nonce), "nonce {i} reused");
    }
}

#[test]
fn new_vault_is_a_config_error_when_the_kdf_is_out_of_range() {
    // Arrange
    let random = SequenceRandom::new();
    let bad = [
        KdfParams { log_n: 30, ..KDF },
        KdfParams { log_n: 9, ..KDF },
        KdfParams { r: 0, ..KDF },
        KdfParams { p: 17, ..KDF },
        KdfParams {
            log_n: 22,
            r: 3,
            p: 1,
        },
    ];
    // Act
    let errors: Vec<_> = bad
        .iter()
        .map(|kdf| new_vault(&secret("pass"), *kdf, &random).unwrap_err())
        .collect();
    // Assert
    for error in errors {
        assert_eq!(
            error.to_string(),
            "[config] the secret store's key derivation parameters are out of range \
             — the file is damaged or was not written by droidless; restore it from a backup"
        );
    }
}
