use std::collections::BTreeMap;
use std::sync::Arc;

use droidless_core::{Env, Secret, Stage};
use droidless_secrets::{
    Adapter, Entry, EntryName, Kind, MemoryStore, Metadata, Resolver, SecretStore,
};

use super::*;

fn env(pairs: &[(&str, &str)]) -> Env {
    Env::from_pairs(pairs.iter().copied())
}

fn entry(name: &str, kind: Kind, fields: &[(&str, &str)]) -> Entry {
    Entry {
        name: EntryName::parse(name).unwrap(),
        metadata: Metadata {
            kind,
            developer: None,
            created: 1,
            expires: None,
            fields: fields
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect::<BTreeMap<_, _>>(),
        },
    }
}

fn store(entries: &[(Entry, &[u8])]) -> Arc<MemoryStore> {
    let store = Arc::new(MemoryStore::new(Adapter::Vault));
    for (entry, value) in entries {
        store.put(entry, &Secret::new(value.to_vec())).unwrap();
    }
    store
}

#[test]
fn resolve_upload_key_decodes_base64_when_the_keystore_is_in_the_environment() {
    // Arrange
    // The start of a PKCS #12 file in base64 without its `==`, broken over lines as `base64`
    // writes it.
    let env = env(&[
        ("DROIDLESS_UPLOAD_KEYSTORE", "MIIK\nHwIB\r\nAw "),
        ("DROIDLESS_UPLOAD_KEYSTORE_PASSWORD", "store-pass\n"),
    ]);
    let resolver = Resolver::new(&env, || panic!("the store must stay closed"));
    // Act
    let key = resolve_upload_key(&resolver, "DROIDLESS_UPLOAD_KEYSTORE", None, None).unwrap();
    // Assert
    assert_eq!(key.keystore.expose(), b"\x30\x82\x0a\x1f\x02\x01\x03");
    assert_eq!(key.password.expose(), b"store-pass");
    assert!(key.key_password.is_none());
    assert_eq!(key.alias, "upload");
    assert_eq!(key.origin, "DROIDLESS_UPLOAD_KEYSTORE");
}

#[test]
fn resolve_upload_key_is_a_sign_error_quoting_nothing_when_the_base64_is_broken() {
    // Arrange
    let env = env(&[
        ("MY_KEY", "not*base64*secret"),
        ("MY_KEY_PASSWORD", "store-pass"),
    ]);
    let resolver = Resolver::new(&env, || panic!("the store must stay closed"));
    // Act
    let error = resolve_upload_key(&resolver, "MY_KEY", None, None).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Sign);
    assert_eq!(
        error.to_string(),
        "[sign] MY_KEY is not a keystore in base64 — set MY_KEY to the keystore file in base64, \
         or MY_KEY_FILE to its path"
    );
}

#[test]
fn resolve_upload_key_is_exit_14_saying_text_lost_bytes_when_the_variable_holds_no_keystore() {
    // Arrange: a PKCS #12 whose first bytes a store of text replaced with U+FFFD (#22).
    let env = env(&[
        ("MY_KEY", "77+977+9Ch8CAQM="),
        ("MY_KEY_PASSWORD", "store-pass"),
    ]);
    let resolver = Resolver::new(&env, || panic!("the store must stay closed"));
    // Act
    let error = resolve_upload_key(&resolver, "MY_KEY", None, None).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 14);
    assert_eq!(
        error.to_string(),
        "[sign] MY_KEY holds no keystore: its bytes are neither PKCS #12 nor JKS — a keystore \
         kept as text loses its bytes; set it again from the keystore file, in base64 in MY_KEY \
         or as the path in MY_KEY_FILE"
    );
}

#[test]
fn resolve_upload_key_is_exit_14_naming_the_entry_when_the_store_holds_no_keystore() {
    // Arrange
    let env = env(&[("MY_KEY_PASSWORD", "store-pass")]);
    let held = store(&[(entry("MY_KEY", Kind::UploadKey, &[]), b"not a keystore")]);
    let resolver = Resolver::new(&env, || Ok(Arc::clone(&held) as Arc<dyn SecretStore>));
    // Act
    let error = resolve_upload_key(&resolver, "MY_KEY", None, None).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 14);
    assert!(
        error
            .to_string()
            .starts_with("[sign] the store entry MY_KEY holds no keystore: its bytes are neither"),
        "{error}"
    );
}

#[test]
fn resolve_upload_key_takes_a_jks_when_its_bytes_start_with_the_jks_magic() {
    // Arrange
    let env = env(&[
        ("MY_KEY", "/u3+7QAAAAI="),
        ("MY_KEY_PASSWORD", "store-pass"),
    ]);
    let resolver = Resolver::new(&env, || panic!("the store must stay closed"));
    // Act
    let key = resolve_upload_key(&resolver, "MY_KEY", None, None).unwrap();
    // Assert
    assert_eq!(key.keystore.expose(), b"\xfe\xed\xfe\xed\0\0\0\x02");
}

#[test]
fn resolve_upload_key_is_exit_14_naming_the_entry_when_nothing_holds_it() {
    // Arrange
    let env = env(&[]);
    let empty = store(&[]);
    let resolver = Resolver::new(&env, || Ok(Arc::clone(&empty) as Arc<dyn SecretStore>));
    // Act
    let error = resolve_upload_key(&resolver, "MY_KEY", None, Some("release")).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 14);
    assert_eq!(
        error.to_string(),
        "[sign] no upload key: droidless found no MY_KEY in the environment or the store — run \
         droidless signing upload-key create or import, or set MY_KEY"
    );
}

#[test]
fn resolve_upload_key_is_exit_14_naming_the_password_when_only_the_keystore_is_found() {
    // Arrange
    let env = env(&[("MY_KEY", "a2V5")]);
    let empty = store(&[]);
    let resolver = Resolver::new(&env, || Ok(Arc::clone(&empty) as Arc<dyn SecretStore>));
    // Act
    let error = resolve_upload_key(&resolver, "MY_KEY", None, None).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 14);
    assert!(
        error.to_string().starts_with(
            "[sign] no password for the upload key: droidless found no MY_KEY_PASSWORD"
        ),
        "{error}"
    );
}

#[test]
fn resolve_upload_key_takes_the_alias_from_metadata_when_droidless_yml_has_none() {
    // Arrange
    let env = env(&[]);
    let held = store(&[
        (
            entry(
                "DROIDLESS_UPLOAD_KEYSTORE",
                Kind::UploadKey,
                &[("alias", "release")],
            ),
            b"\x30\x82raw keystore",
        ),
        (
            entry("DROIDLESS_UPLOAD_KEYSTORE_PASSWORD", Kind::Password, &[]),
            b"stored-pass",
        ),
    ]);
    let resolver = Resolver::new(&env, || Ok(Arc::clone(&held) as Arc<dyn SecretStore>));
    // Act
    let from_metadata =
        resolve_upload_key(&resolver, "DROIDLESS_UPLOAD_KEYSTORE", None, None).unwrap();
    let from_yml =
        resolve_upload_key(&resolver, "DROIDLESS_UPLOAD_KEYSTORE", None, Some("named")).unwrap();
    // Assert
    assert_eq!(from_metadata.alias, "release");
    assert_eq!(from_metadata.keystore.expose(), b"\x30\x82raw keystore");
    assert_eq!(from_metadata.password.expose(), b"stored-pass");
    assert_eq!(
        from_metadata.origin,
        "the store entry DROIDLESS_UPLOAD_KEYSTORE"
    );
    assert_eq!(from_yml.alias, "named");
}

#[test]
fn resolve_upload_key_reads_the_key_password_from_its_file_when_the_variable_names_one() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let keystore = dir.path().join("upload.jks");
    let key_password = dir.path().join("key-password");
    std::fs::write(&keystore, b"\xfe\xed\xfe\xedjks bytes").unwrap();
    std::fs::write(&key_password, b"key-pass\n").unwrap();
    let env = env(&[
        ("DROIDLESS_UPLOAD_KEYSTORE_FILE", keystore.to_str().unwrap()),
        ("DROIDLESS_UPLOAD_KEYSTORE_PASSWORD", "store-pass"),
        (
            "DROIDLESS_UPLOAD_KEY_PASSWORD_FILE",
            key_password.to_str().unwrap(),
        ),
    ]);
    let resolver = Resolver::new(&env, || panic!("the store must stay closed"));
    // Act
    let key = resolve_upload_key(&resolver, "DROIDLESS_UPLOAD_KEYSTORE", None, None).unwrap();
    // Assert
    assert_eq!(key.keystore.expose(), b"\xfe\xed\xfe\xedjks bytes");
    assert_eq!(key.key_password.unwrap().expose(), b"key-pass");
    assert_eq!(key.origin, "DROIDLESS_UPLOAD_KEYSTORE_FILE");
}

#[test]
fn resolve_upload_key_ignores_the_key_password_variable_when_droidless_stored_the_key() {
    // Arrange: a value left from a JKS set up in CI, beside a key droidless made or imported,
    // which `keep` marks with its certificate's hash.
    let env = env(&[("DROIDLESS_UPLOAD_KEY_PASSWORD", "stale-jks-key-pass")]);
    let held = store(&[
        (
            entry(
                "DROIDLESS_UPLOAD_KEYSTORE",
                Kind::UploadKey,
                &[("alias", "upload"), ("certificateSha256", "ab12")],
            ),
            b"\x30\x82pkcs12 keystore",
        ),
        (
            entry("DROIDLESS_UPLOAD_KEYSTORE_PASSWORD", Kind::Password, &[]),
            b"stored-pass",
        ),
    ]);
    let resolver = Resolver::new(&env, || Ok(Arc::clone(&held) as Arc<dyn SecretStore>));
    // Act
    let key = resolve_upload_key(&resolver, "DROIDLESS_UPLOAD_KEYSTORE", None, None).unwrap();
    // Assert
    assert!(key.key_password.is_none());
    assert_eq!(key.password.expose(), b"stored-pass");
}

#[test]
fn resolve_upload_key_takes_the_key_password_variable_when_a_raw_keystore_is_stored() {
    // Arrange: a JKS put in the store with `secrets import`, which writes no fields.
    let env = env(&[("DROIDLESS_UPLOAD_KEY_PASSWORD", "jks-key-pass")]);
    let held = store(&[
        (
            entry("DROIDLESS_UPLOAD_KEYSTORE", Kind::UploadKey, &[]),
            b"\xfe\xed\xfe\xedraw jks",
        ),
        (
            entry("DROIDLESS_UPLOAD_KEYSTORE_PASSWORD", Kind::Password, &[]),
            b"stored-pass",
        ),
    ]);
    let resolver = Resolver::new(&env, || Ok(Arc::clone(&held) as Arc<dyn SecretStore>));
    // Act
    let key = resolve_upload_key(&resolver, "DROIDLESS_UPLOAD_KEYSTORE", None, None).unwrap();
    // Assert
    assert_eq!(key.key_password.unwrap().expose(), b"jks-key-pass");
    assert_eq!(key.keystore.expose(), b"\xfe\xed\xfe\xedraw jks");
}

#[test]
fn resolve_upload_key_takes_the_key_password_variable_when_the_keystore_is_in_the_env() {
    // Arrange
    let env = env(&[
        ("DROIDLESS_UPLOAD_KEYSTORE", "/u3+7WprcyBieXRlcw=="),
        ("DROIDLESS_UPLOAD_KEYSTORE_PASSWORD", "store-pass"),
        ("DROIDLESS_UPLOAD_KEY_PASSWORD", "key-pass"),
    ]);
    let resolver = Resolver::new(&env, || panic!("the store must stay closed"));
    // Act
    let key = resolve_upload_key(&resolver, "DROIDLESS_UPLOAD_KEYSTORE", None, None).unwrap();
    // Assert
    assert_eq!(key.keystore.expose(), b"\xfe\xed\xfe\xedjks bytes");
    assert_eq!(key.key_password.unwrap().expose(), b"key-pass");
}

#[test]
fn upload_key_debug_shows_no_secret_when_every_secret_field_is_set() {
    // Arrange
    let key = UploadKey {
        keystore: Secret::new(b"keystore-bytes".to_vec()),
        password: Secret::new(b"store-pass".to_vec()),
        key_password: Some(Secret::new(b"key-pass".to_vec())),
        alias: "upload".to_owned(),
        origin: "DROIDLESS_UPLOAD_KEYSTORE".to_owned(),
        entry: "DROIDLESS_UPLOAD_KEYSTORE".to_owned(),
    };
    // Act
    let shown = format!("{key:?}");
    // Assert
    assert!(!shown.contains("keystore-bytes"));
    assert!(!shown.contains("store-pass"));
    assert!(!shown.contains("key-pass"));
    assert!(shown.contains("upload"));
}
