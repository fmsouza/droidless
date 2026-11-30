use std::collections::BTreeMap;

use base64::engine::general_purpose::STANDARD;
use droidless_core::{Secret, Stage};
use droidless_secrets::{Entry, EntryName, Kind, Metadata};
use droidless_testkit::SequenceRandom;
use serde_json::{Value, json};

use super::*;
use crate::{KdfParams, new_vault, open_entry, seal_entry, unwrap_key};

const KDF: KdfParams = KdfParams {
    log_n: 10,
    r: 8,
    p: 1,
};

fn secret(text: &str) -> Secret {
    Secret::new(text.as_bytes().to_vec())
}

fn entry(text: &str) -> Entry {
    let name = EntryName::parse(text).unwrap();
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

/// The rendered text of a vault under `pass` holding `A@1` = `s3cret`.
fn vault_text(random: &SequenceRandom) -> String {
    let (mut file, key) = new_vault(&secret("pass"), KDF, random).unwrap();
    seal_entry(&mut file, &entry("A@1"), &secret("s3cret"), &key, random).unwrap();
    file.render().unwrap()
}

fn edit(text: &str, change: impl FnOnce(&mut Value)) -> String {
    let mut value: Value = serde_json::from_str(text).unwrap();
    change(&mut value);
    serde_json::to_string(&value).unwrap()
}

#[test]
fn render_writes_the_documented_shape_when_the_vault_is_new() {
    // Arrange
    let random = SequenceRandom::new();
    let (file, _) = new_vault(&secret("pass"), KDF, &random).unwrap();
    // Act
    let text = file.render().unwrap();
    // Assert
    let value: Value = serde_json::from_str(&text).unwrap();
    let keys: Vec<&str> = value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        [
            "entries",
            "format",
            "id",
            "kdf",
            "keyCheck",
            "minimumReaderVersion",
            "version",
            "wrappedKey"
        ]
    );
    assert_eq!(value["entries"], json!([]));
    assert_eq!(value["format"], "droidless-vault");
    assert_eq!(value["version"], 1);
    assert_eq!(value["minimumReaderVersion"], 1);
    let id = value["id"].as_str().unwrap();
    assert_eq!(id, file.id());
    assert_eq!(id.len(), 32);
    assert!(
        id.chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
    );
    let kdf = &value["kdf"];
    assert_eq!(kdf["algorithm"], "scrypt");
    assert_eq!(
        (kdf["logN"].clone(), kdf["r"].clone(), kdf["p"].clone()),
        (json!(10), json!(8), json!(1))
    );
    assert_eq!(
        STANDARD
            .decode(kdf["salt"].as_str().unwrap())
            .unwrap()
            .len(),
        16
    );
    assert!(text.starts_with("{\n  \"entries\""));
    assert_eq!(VaultFile::parse(text.as_bytes()).unwrap(), file);
}

#[test]
fn parse_is_a_config_error_before_deriving_when_the_kdf_is_out_of_range() {
    // Arrange
    let random = SequenceRandom::new();
    let text = vault_text(&random);
    let altered = [
        edit(&text, |v| v["kdf"]["logN"] = json!(30)),
        edit(&text, |v| v["kdf"]["logN"] = json!(300)),
        edit(&text, |v| v["kdf"]["logN"] = json!(9)),
        edit(&text, |v| v["kdf"]["r"] = json!(0)),
        edit(&text, |v| v["kdf"]["r"] = json!(33)),
        edit(&text, |v| v["kdf"]["p"] = json!(17)),
        edit(&text, |v| v["kdf"]["p"] = json!(0)),
        edit(&text, |v| {
            v["kdf"]["logN"] = json!(21);
            v["kdf"]["r"] = json!(5);
        }),
        edit(&text, |v| v["kdf"]["algorithm"] = json!("argon2")),
        edit(&text, |v| {
            v["kdf"]["salt"] = json!(STANDARD.encode([0u8; 4]))
        }),
        edit(&text, |v| {
            v["kdf"]["salt"] = json!(STANDARD.encode([0u8; 65]))
        }),
        edit(&text, |v| v["kdf"]["salt"] = json!("not base64!")),
    ];
    // Act
    let errors: Vec<_> = altered
        .iter()
        .map(|text| VaultFile::parse(text.as_bytes()).unwrap_err())
        .collect();
    // Assert
    for (text, error) in altered.iter().zip(errors) {
        assert_eq!(error.stage(), Stage::Config);
        assert_eq!(
            error.to_string(),
            "[config] the secret store's key derivation parameters are out of range \
             — the file is damaged or was not written by droidless; restore it from a backup",
            "{text}"
        );
    }
}

#[test]
fn parse_accepts_the_kdf_when_it_is_at_the_edge_of_the_range() {
    // Arrange
    let random = SequenceRandom::new();
    let text = vault_text(&random);
    let edges = [
        edit(&text, |v| {
            v["kdf"]["logN"] = json!(22);
            v["kdf"]["r"] = json!(2);
        }),
        edit(&text, |v| {
            v["kdf"]["logN"] = json!(10);
            v["kdf"]["r"] = json!(32);
            v["kdf"]["p"] = json!(16);
        }),
        edit(&text, |v| {
            v["kdf"]["salt"] = json!(STANDARD.encode([0u8; 64]))
        }),
    ];
    // Act
    let parsed: Vec<_> = edges
        .iter()
        .map(|text| VaultFile::parse(text.as_bytes()))
        .collect();
    // Assert
    for result in parsed {
        assert!(result.is_ok(), "{result:?}");
    }
}

#[test]
fn parse_is_a_config_error_when_the_text_is_not_a_vault() {
    // Arrange
    let random = SequenceRandom::new();
    let text = vault_text(&random);
    let bad = [
        "not json".to_string(),
        "{}".to_string(),
        edit(&text, |v| v["format"] = json!("xless-vault")),
        edit(&text, |v| v["id"] = json!("0123")),
        edit(&text, |v| {
            v["id"] = json!("0123456789ABCDEF0123456789ABCDEF")
        }),
        edit(&text, |v| v["version"] = json!("one")),
    ];
    // Act
    let errors: Vec<_> = bad
        .iter()
        .map(|text| VaultFile::parse(text.as_bytes()).unwrap_err())
        .collect();
    // Assert
    for (text, error) in bad.iter().zip(errors) {
        assert_eq!(error.stage(), Stage::Config, "{text}");
        assert!(
            error
                .to_string()
                .starts_with("[config] the secret store is not a droidless vault file"),
            "{error}"
        );
    }
}

#[test]
fn render_keeps_unknown_keys_when_a_newer_file_is_rewritten() {
    // Arrange
    let random = SequenceRandom::new();
    let text = edit(&vault_text(&random), |v| {
        v["future"] = json!(1);
        v["entries"][0]["note"] = json!("x");
        v["kdf"]["hint"] = json!("y");
    });
    let mut file = VaultFile::parse(text.as_bytes()).unwrap();
    let key = unwrap_key(&file, &secret("pass")).unwrap();
    // Act
    seal_entry(&mut file, &entry("B"), &secret("b"), &key, &random).unwrap();
    // Assert
    let rendered = file.render().unwrap();
    let value: Value = serde_json::from_str(&rendered).unwrap();
    assert_eq!(value["future"], 1);
    assert_eq!(value["entries"][0]["note"], "x");
    assert_eq!(value["kdf"]["hint"], "y");
    let parsed = VaultFile::parse(rendered.as_bytes()).unwrap();
    let opened = open_entry(&parsed, &EntryName::parse("A@1").unwrap(), &key);
    assert_eq!(opened.unwrap().unwrap().expose(), b"s3cret");
}

#[test]
fn entries_lists_every_entry_when_the_file_holds_some() {
    // Arrange
    let random = SequenceRandom::new();
    let (mut file, key) = new_vault(&secret("pass"), KDF, &random).unwrap();
    seal_entry(&mut file, &entry("A@1"), &secret("a"), &key, &random).unwrap();
    seal_entry(&mut file, &entry("B"), &secret("b"), &key, &random).unwrap();
    // Act
    let entries = file.entries().unwrap();
    // Assert
    assert_eq!(entries, vec![entry("A@1"), entry("B")]);
}

#[test]
fn entries_is_a_config_error_when_a_stored_name_is_not_a_name() {
    // Arrange
    let random = SequenceRandom::new();
    let text = edit(&vault_text(&random), |v| {
        v["entries"][0]["name"] = json!("a b")
    });
    let file = VaultFile::parse(text.as_bytes()).unwrap();
    // Act
    let error = file.entries().unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
}

#[test]
fn remove_entry_is_true_only_when_the_entry_was_there() {
    // Arrange
    let random = SequenceRandom::new();
    let text = vault_text(&random);
    let mut file = VaultFile::parse(text.as_bytes()).unwrap();
    let name = EntryName::parse("A@1").unwrap();
    // Act
    let first = remove_entry(&mut file, &name);
    let second = remove_entry(&mut file, &name);
    // Assert
    assert!(first);
    assert!(!second);
    assert_eq!(file.entries().unwrap(), vec![]);
}
