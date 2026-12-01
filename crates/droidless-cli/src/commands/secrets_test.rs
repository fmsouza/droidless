use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{Os, Secret, fs};
use droidless_secrets::{
    Adapter, Entry, EntryName, Kind, SecretStore, remember, remembered, system_adapter,
};
use droidless_testkit::{MemoryStore, SequenceRandom, service_account_json};
use serde_json::Value;

use super::*;
use crate::home::{Home, PASS, Ran};

const NEW_PASS: &str = "battery staple";
const HINT: &str = "Run droidless unlock to be asked once per terminal.";

#[test]
fn status_names_the_adapter_and_why_when_asked_as_json() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    // Act
    let ran = home.run(&["--json", "secrets", "status"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["adapter"], "vault");
    assert_eq!(json["reason"], "secrets.backend in config.yml");
    assert_eq!(json["entries"], 0);
    assert_eq!(json["locked"], true);
    assert_eq!(json["held"], Value::Array(Vec::new()));
    assert!(home.asker.asked().is_empty());
}

#[test]
fn status_names_the_adapter_in_a_sentence_when_asked_as_text() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["P"]);
    // Act
    let ran = home.run(&["secrets", "status"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out
            .starts_with("Secrets are kept in vault (secrets.backend in config.yml).\n"),
        "{}",
        ran.out
    );
    assert!(home.asker.asked().is_empty());
}

#[test]
fn status_is_exit_10_naming_migrate_when_the_remembered_store_is_gone() {
    // Arrange
    let home = Home::new(&[]);
    let adapter = system_adapter(Os::current());
    remember(
        &home.dirs,
        adapter,
        UNIX_EPOCH + Duration::from_secs(1_700_000_000),
        &SequenceRandom::new(),
    )
    .unwrap();
    home.system.answer(false);
    // Act
    let ran = home.run(&["secrets", "status"], true);
    // Assert
    assert_eq!(ran.code, 10);
    assert!(ran.messages.starts_with("[config] "), "{}", ran.messages);
    assert!(ran.messages.contains("migrate"), "{}", ran.messages);
}

#[test]
fn screen_lock_ends_an_unlock_when_the_system_is_macos_and_the_config_leaves_it_on() {
    // Arrange / Act
    let texts = [Os::Macos, Os::Linux, Os::Windows].map(|os| screen_lock(os, true));
    // Assert
    assert_eq!(
        texts,
        [
            "ends an unlock",
            "no effect on this system",
            "no effect on this system"
        ]
    );
}

#[test]
fn screen_lock_is_off_when_the_config_turns_it_off_on_any_system() {
    // Arrange / Act
    let texts = [Os::Macos, Os::Linux, Os::Windows].map(|os| screen_lock(os, false));
    // Assert
    assert_eq!(texts, ["off", "off", "off"]);
}

#[test]
fn list_prints_names_and_never_a_value_when_the_store_has_entries() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["NAME@123", "OTHER"]);
    // Act
    let text = home.run(&["secrets", "list"], true);
    let json = home.run(&["--json", "secrets", "list"], true);
    // Assert
    for ran in [&text, &json] {
        assert_eq!(ran.code, 0, "{}", ran.messages);
        assert!(!ran.out.contains("s3cret"));
        assert!(!ran.messages.contains("s3cret"));
    }
    assert!(home.asker.asked().is_empty());
    assert_eq!(
        text.out,
        "NAME@123  service-account  2023-11-14  clientEmail=a@b\n\
         OTHER  service-account  2023-11-14  clientEmail=a@b\n"
    );
}

#[test]
fn list_is_a_sorted_array_of_entries_when_asked_as_json() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["NAME@123"]);
    // Act
    let ran = home.run(&["--json", "secrets", "list"], true);
    // Assert
    let expected: Value = serde_json::json!({"entries": [{
        "created": "2023-11-14T22:13:20Z",
        "developer": "123",
        "expires": null,
        "fields": {"clientEmail": "a@b"},
        "kind": "service-account",
        "name": "NAME@123"
    }]});
    assert_eq!(ran.json(), expected);
}

#[test]
fn list_shows_the_named_adapters_entries_when_store_is_given() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    home.system_with(&["B"]);
    home.vault(&["A"]);
    // Act
    let ran = home.run(&["--json", "secrets", "list", "--store", "vault"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let document = ran.json();
    let names: Vec<&str> = document["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["A"]);
    assert!(home.asker.asked().is_empty());
}

#[test]
fn list_is_a_usage_error_when_the_adapter_is_unknown() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    // Act
    let ran = home.run(&["secrets", "list", "--store", "nowhere"], true);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .starts_with("[usage] \"nowhere\" is not an adapter"),
        "{}",
        ran.messages
    );
}

#[test]
fn init_creates_the_vault_and_remembers_it_when_no_system_store_answers() {
    // Arrange
    let home = Home::new(&[PASS, PASS]);
    home.system.answer(false);
    // Act
    let ran = home.run(&["--json", "secrets", "init"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.location().file().exists());
    assert_eq!(remembered(&home.dirs).unwrap(), Some(Adapter::Vault));
    let json = ran.json();
    assert_eq!(json["adapter"], "vault");
    assert_eq!(json["created"], true);
    assert_eq!(json["dryRun"], false);
    assert_eq!(
        json["location"],
        home.location().file().display().to_string()
    );
}

#[test]
fn init_creates_nothing_and_asks_nothing_when_it_is_a_dry_run() {
    // Arrange
    let home = Home::new(&[]);
    home.system.answer(false);
    // Act
    let ran = home.run(&["--json", "secrets", "init", "--dry-run"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.asker.asked().is_empty());
    assert!(!home.location().dir.exists());
    assert_eq!(remembered(&home.dirs).unwrap(), None);
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["created"], false);
}

#[test]
fn init_needs_no_setup_when_the_system_store_answers() {
    // Arrange
    let home = Home::new(&[]);
    let label = system_adapter(Os::current()).label();
    // Act
    let ran = home.run(&["secrets", "init"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, format!("The {label} needs no setup.\n"));
    assert!(!home.location().dir.exists());
    assert!(home.asker.asked().is_empty());
}

#[test]
fn init_is_exit_23_and_creates_nothing_when_run_with_no_input() {
    // Arrange
    let home = Home::new(&[]);
    home.system.answer(false);
    // Act
    let ran = home.run(&["--no-input", "secrets", "init"], true);
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(home.asker.asked().is_empty());
    assert!(!home.location().dir.exists());
    assert_eq!(remembered(&home.dirs).unwrap(), None);
}

#[test]
fn init_is_exit_23_when_stdin_is_not_a_terminal() {
    // Arrange
    let home = Home::new(&[]);
    home.system.answer(false);
    // Act
    let ran = home.run(&["secrets", "init"], false);
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(home.asker.asked().is_empty());
    assert!(!home.location().dir.exists());
}

#[test]
fn passwd_changes_nothing_when_it_is_a_dry_run() {
    // Arrange
    let home = Home::new(&[PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["P"]);
    // Act
    let ran = home.run(&["--json", "secrets", "passwd", "--dry-run"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.asker.asked().len(), 1);
    let json = ran.json();
    assert_eq!(json["changed"], false);
    assert_eq!(json["dryRun"], true);
    let opened = home
        .vault_with(&[PASS])
        .get(&EntryName::parse("P").unwrap());
    assert!(opened.unwrap().is_some());
}

#[test]
fn passwd_dry_run_is_exit_10_when_the_passphrase_is_wrong() {
    // Arrange
    let home = Home::new(&["wrong passphrase"]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["P"]);
    let before = fs::read(&home.location().file()).unwrap();
    // Act
    let ran = home.run(&["--json", "secrets", "passwd", "--dry-run"], true);
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(ran.out.is_empty(), "{}", ran.out);
    assert_eq!(fs::read(&home.location().file()).unwrap(), before);
    let name = EntryName::parse("P").unwrap();
    assert!(home.vault_with(&[PASS]).get(&name).unwrap().is_some());
}

#[test]
fn passwd_changes_the_passphrase_when_the_new_one_is_given_twice() {
    // Arrange
    let home = Home::new(&[PASS, NEW_PASS, NEW_PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["P"]);
    // Act
    let ran = home.run(&["--json", "secrets", "passwd"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["changed"], true);
    let name = EntryName::parse("P").unwrap();
    assert!(home.vault_with(&[NEW_PASS]).get(&name).unwrap().is_some());
    assert!(home.vault_with(&[PASS]).get(&name).is_err());
}

#[test]
fn passwd_is_a_config_error_when_the_store_is_the_systems() {
    // Arrange
    let home = Home::new(&[]);
    let label = system_adapter(Os::current()).label();
    home.config(&format!("secrets:\n  backend: {label}\n"));
    // Act
    let ran = home.run(&["secrets", "passwd"], true);
    // Assert
    assert_eq!(ran.code, 10);
    assert_eq!(
        ran.messages,
        format!(
            "[config] the {label} has no passphrase of droidless's — change it with the \
             system's own tool\n"
        )
    );
    assert!(home.asker.asked().is_empty());
}

#[test]
fn the_unlock_hint_follows_a_command_when_it_asked_the_passphrase() {
    // Arrange
    let home = Home::new(&[PASS, PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["P"]);
    // Act
    let text = home.run(&["secrets", "passwd", "--dry-run"], true);
    let json = home.run(&["--json", "secrets", "passwd", "--dry-run"], true);
    // Assert
    assert_eq!(text.code, 0, "{}", text.messages);
    assert!(
        text.messages.ends_with(&format!("{HINT}\n")),
        "{}",
        text.messages
    );
    assert!(!json.messages.contains(HINT), "{}", json.messages);
}

#[test]
fn nothing_is_written_to_the_streams_apart_from_the_result_when_status_is_asked() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    // Act
    let ran = home.run(&["secrets", "status"], true);
    // Assert
    assert_eq!(ran.messages, "");
}

/// A service account key file, as Google makes one.
fn key_json() -> String {
    service_account_json(KEY_EMAIL)
}

const KEY_EMAIL: &str = "bot@p1.iam.gserviceaccount.com";

fn display(path: &std::path::Path) -> String {
    path.display().to_string()
}

#[test]
fn import_stores_the_file_and_keeps_it_when_there_is_no_terminal() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    let key = home.file("key.json", &key_json());
    // Act
    let ran = home.run(
        &[
            "--developer",
            "123",
            "--json",
            "secrets",
            "import",
            "DROIDLESS_SERVICE_ACCOUNT",
            "--file",
            &display(&key),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["name"], "DROIDLESS_SERVICE_ACCOUNT@123");
    assert_eq!(json["kind"], "service-account");
    assert_eq!(json["replaced"], false);
    assert_eq!(json["deletedFile"], false);
    assert_eq!(json["dryRun"], false);
    assert!(key.exists());
    let name = EntryName::parse("DROIDLESS_SERVICE_ACCOUNT@123").unwrap();
    let (entry, secret) = home.system.get(&name).unwrap().unwrap();
    assert_eq!(entry.metadata.kind, Kind::ServiceAccount);
    assert_eq!(entry.metadata.developer.as_deref(), Some("123"));
    assert_eq!(secret.expose(), key_json().as_bytes());
}

#[test]
fn import_deletes_the_file_when_asked_to() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    let key = home.file("key.json", &key_json());
    // Act
    let ran = home.run(
        &[
            "--json",
            "secrets",
            "import",
            "DROIDLESS_SERVICE_ACCOUNT",
            "--file",
            &display(&key),
            "--delete-file",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["deletedFile"], true);
    assert!(!key.exists());
    let name = EntryName::parse("DROIDLESS_SERVICE_ACCOUNT").unwrap();
    assert!(home.system.get(&name).unwrap().is_some());
}

#[test]
fn import_is_exit_23_when_it_would_replace_an_entry_under_no_input() {
    // Arrange
    let home = Home::new(&[PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["DROIDLESS_SERVICE_ACCOUNT"]);
    let key = home.file("key.json", &key_json());
    // Act
    let ran = home.run(
        &[
            "--no-input",
            "secrets",
            "import",
            "DROIDLESS_SERVICE_ACCOUNT",
            "--file",
            &display(&key),
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("this would ask: Replace the entry DROIDLESS_SERVICE_ACCOUNT?"),
        "{}",
        ran.messages
    );
    let name = EntryName::parse("DROIDLESS_SERVICE_ACCOUNT").unwrap();
    let (_, secret) = home.vault_with(&[PASS]).get(&name).unwrap().unwrap();
    assert_eq!(secret.expose(), b"s3cret");
}

#[test]
fn import_changes_nothing_when_it_is_a_dry_run() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&[]);
    let key = home.file("key.json", &key_json());
    // Act
    let ran = home.run(
        &[
            "--json",
            "secrets",
            "import",
            "DROIDLESS_SERVICE_ACCOUNT",
            "--file",
            &display(&key),
            "--delete-file",
            "--dry-run",
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["deletedFile"], false);
    assert!(key.exists());
    assert!(home.vault_with(&[]).list().unwrap().is_empty());
    assert!(home.asker.asked().is_empty());
}

#[test]
fn import_is_a_config_error_when_a_service_account_file_is_not_one() {
    // Arrange
    let home = Home::new(&[PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&[]);
    let file = home.file("bad.json", "hello");
    // Act
    let ran = home.run(
        &[
            "secrets",
            "import",
            "DROIDLESS_SERVICE_ACCOUNT",
            "--file",
            &display(&file),
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(
        ran.messages.starts_with(&format!(
            "[config] {} is not a service account key",
            file.display()
        )),
        "{}",
        ran.messages
    );
    assert!(!ran.messages.contains("hello"));
    assert!(home.vault_with(&[]).list().unwrap().is_empty());
}

/// A system-store home in which `file` is imported as the developer's service account, with
/// `extra` arguments.
fn import_service_account(home: &Home, file: &std::path::Path, extra: &[&str]) -> Ran {
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    let path = display(file);
    let mut args = vec![
        "--json",
        "secrets",
        "import",
        "DROIDLESS_SERVICE_ACCOUNT@123",
        "--file",
        &path,
        "--kind",
        "service-account",
    ];
    args.extend_from_slice(extra);
    home.run(&args, false)
}

fn fields_of(home: &Home, name: &str) -> std::collections::BTreeMap<String, String> {
    let name = EntryName::parse(name).unwrap();
    let (entry, _) = home.system.get(&name).unwrap().unwrap();
    entry.metadata.fields
}

#[test]
fn import_records_the_accounts_fields_when_the_file_is_a_service_account_key() {
    // Arrange
    let home = Home::new(&[]);
    let key = home.file("key.json", &key_json());
    // Act
    let ran = import_service_account(&home, &key, &["--field", "keyId=mine", "--field", "x=y"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let fields = fields_of(&home, "DROIDLESS_SERVICE_ACCOUNT@123");
    let expected: std::collections::BTreeMap<String, String> = [
        ("clientEmail", KEY_EMAIL),
        ("keyId", "kid1"),
        ("projectId", "p1"),
        ("type", "service_account"),
        ("x", "y"),
    ]
    .iter()
    .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
    .collect();
    assert_eq!(fields, expected);
}

#[test]
fn import_records_only_the_type_when_the_file_is_a_workload_identity() {
    // Arrange
    let home = Home::new(&[]);
    let token = home.dir.path().join("token");
    let file = home.file(
        "wif.json",
        &serde_json::json!({
            "type": "external_account",
            "audience": "//iam.googleapis.com/projects/1/locations/global/workloadIdentityPools/p/providers/github",
            "subject_token_type": "urn:ietf:params:oauth:token-type:id_token",
            "token_url": "https://sts.googleapis.com/v1/token",
            "credential_source": {"file": display(&token)},
        })
        .to_string(),
    );
    // Act
    let ran = import_service_account(&home, &file, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let fields = fields_of(&home, "DROIDLESS_SERVICE_ACCOUNT@123");
    assert_eq!(fields.len(), 1, "{fields:?}");
    assert_eq!(fields["type"], "external_account");
}

#[test]
fn import_is_a_config_error_naming_the_file_when_a_service_account_key_is_broken() {
    // Arrange
    let home = Home::new(&[]);
    let file = home.file(
        "bad.json",
        r#"{"type":"service_account","client_email":"a@b","private_key":"LEAK"}"#,
    );
    // Act
    let ran = import_service_account(&home, &file, &[]);
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(
        ran.messages
            .starts_with(&format!("[config] {}: ", file.display())),
        "{}",
        ran.messages
    );
    assert!(!ran.messages.contains("LEAK"), "{}", ran.messages);
    assert!(home.system.list().unwrap().is_empty());
}

#[test]
fn import_is_a_usage_error_when_the_kind_is_a_google_session() {
    // Arrange
    let home = Home::new(&[PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&[]);
    let file = home.file("s.txt", "x");
    // Act
    let ran = home.run(
        &[
            "secrets",
            "import",
            "SESSION",
            "--kind",
            "google-session",
            "--file",
            &display(&file),
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .starts_with("[usage] google-session entries are made by droidless auth login"),
        "{}",
        ran.messages
    );
}

#[test]
fn import_records_the_expiry_and_the_fields_when_they_are_given() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    let file = home.file("t.txt", "hunter22");
    // Act
    let ran = home.run(
        &[
            "secrets",
            "import",
            "API_TOKEN",
            "--file",
            &display(&file),
            "--expires",
            "2030-01-01",
            "--field",
            "owner=me",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let name = EntryName::parse("API_TOKEN").unwrap();
    let (entry, _) = home.system.get(&name).unwrap().unwrap();
    assert_eq!(entry.metadata.kind, Kind::Generic);
    assert_eq!(entry.metadata.expires, Some(1_893_456_000));
    assert_eq!(entry.metadata.fields["owner"], "me");
}

#[test]
fn no_stream_shows_the_value_when_a_secret_is_imported_verbosely() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    let file = home.file("t.txt", "hunter22");
    // Act
    let ran = home.run(
        &[
            "--verbose",
            "--json",
            "secrets",
            "import",
            "API_TOKEN",
            "--file",
            &display(&file),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!ran.out.contains("hunter22"));
    assert!(!ran.messages.contains("hunter22"));
}

#[test]
fn export_writes_a_private_new_file_when_the_path_is_free() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    home.system_with(&["NAME"]);
    let out = home.file("unused", "").with_file_name("copy.txt");
    // Act
    let ran = home.run(
        &[
            "--json",
            "secrets",
            "export",
            "NAME",
            "--out",
            &display(&out),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "s3cret");
    #[cfg(unix)]
    assert_eq!(
        fs::owner_and_mode(&out)
            .unwrap()
            .map(|(_, mode)| mode & 0o777),
        Some(0o600)
    );
    let json = ran.json();
    assert_eq!(json["name"], "NAME");
    assert_eq!(json["out"], display(&out));
    assert_eq!(json["dryRun"], false);
    assert!(ran.messages.contains("in clear"), "{}", ran.messages);
    assert!(!ran.out.contains("s3cret"));
    assert!(!ran.messages.contains("s3cret"));
}

#[test]
fn export_is_a_config_error_and_overwrites_nothing_when_the_path_exists() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    home.system_with(&["NAME"]);
    let out = home.file("copy.txt", "old");
    // Act
    let ran = home.run(
        &["secrets", "export", "NAME", "--out", &display(&out)],
        false,
    );
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "old");
    assert!(!ran.messages.contains("s3cret"));
}

#[test]
fn export_is_a_config_error_when_there_is_no_such_entry() {
    // Arrange
    let home = Home::new(&[PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["NAME"]);
    let out = home.file("unused", "").with_file_name("copy.txt");
    // Act
    let ran = home.run(
        &["secrets", "export", "OTHER", "--out", &display(&out)],
        false,
    );
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert_eq!(
        ran.messages,
        "[config] there is no entry OTHER — see droidless secrets list\n"
    );
    assert!(!out.exists());
}

#[test]
fn export_writes_nothing_when_it_is_a_dry_run() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    home.system_with(&["NAME"]);
    let out = home.file("unused", "").with_file_name("copy.txt");
    // Act
    let ran = home.run(
        &[
            "--json",
            "secrets",
            "export",
            "NAME",
            "--out",
            &display(&out),
            "--dry-run",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["dryRun"], true);
    assert!(!out.exists());
}

#[test]
fn rm_is_exit_23_when_there_is_no_terminal() {
    // Arrange
    let home = Home::new(&[PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["NAME"]);
    // Act
    let ran = home.run(&["secrets", "rm", "NAME"], false);
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("this would ask: Remove the entry NAME? It cannot be recovered."),
        "{}",
        ran.messages
    );
    let name = EntryName::parse("NAME").unwrap();
    assert!(home.vault_with(&[PASS]).get(&name).unwrap().is_some());
}

#[test]
fn rm_removes_the_entry_when_yes_is_given() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    home.system_with(&["NAME"]);
    // Act
    let ran = home.run(&["--yes", "--json", "secrets", "rm", "NAME"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["removed"], true);
    assert_eq!(json["dryRun"], false);
    assert_eq!(json["name"], "NAME");
    assert!(home.system.list().unwrap().is_empty());
}

#[test]
fn rm_asks_and_removes_nothing_when_it_is_a_dry_run() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["NAME"]);
    // Act
    let ran = home.run(&["--json", "secrets", "rm", "NAME", "--dry-run"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["removed"], false);
    assert_eq!(json["dryRun"], true);
    assert_eq!(home.vault_with(&[]).list().unwrap().len(), 1);
}

#[test]
fn rm_is_a_config_error_when_there_is_no_such_entry() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["NAME"]);
    // Act
    let ran = home.run(&["--yes", "secrets", "rm", "OTHER"], false);
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert_eq!(
        ran.messages,
        "[config] there is no entry OTHER — see droidless secrets list\n"
    );
}

#[test]
fn migrate_moves_the_entries_and_remembers_the_target_when_confirmed() {
    // Arrange
    let home = Home::new(&[PASS, PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.system_with(&["ONE", "TWO"]);
    remember(
        &home.dirs,
        system_adapter(Os::current()),
        UNIX_EPOCH + Duration::from_secs(1_700_000_000),
        &SequenceRandom::new(),
    )
    .unwrap();
    // Act
    let ran = home.run(
        &["--yes", "--json", "secrets", "migrate", "--to", "vault"],
        true,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["from"], system_adapter(Os::current()).label());
    assert_eq!(json["to"], "vault");
    assert_eq!(json["copied"], serde_json::json!(["ONE", "TWO"]));
    assert_eq!(json["removed"], serde_json::json!(["ONE", "TWO"]));
    assert_eq!(json["kept"], serde_json::json!([]));
    assert_eq!(json["dryRun"], false);
    assert_eq!(home.vault_with(&[PASS]).list().unwrap().len(), 2);
    assert!(home.system.list().unwrap().is_empty());
    assert_eq!(remembered(&home.dirs).unwrap(), Some(Adapter::Vault));
}

#[test]
fn migrate_copies_nothing_when_it_is_a_dry_run() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    home.system_with(&["ONE"]);
    remember(
        &home.dirs,
        system_adapter(Os::current()),
        UNIX_EPOCH + Duration::from_secs(1_700_000_000),
        &SequenceRandom::new(),
    )
    .unwrap();
    // Act
    let ran = home.run(
        &["--json", "secrets", "migrate", "--to", "vault", "--dry-run"],
        true,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["dryRun"], true);
    assert_eq!(home.system.list().unwrap().len(), 1);
    assert!(!home.location().dir.exists());
    assert_eq!(
        remembered(&home.dirs).unwrap(),
        Some(system_adapter(Os::current()))
    );
    assert!(home.asker.asked().is_empty());
}

#[test]
fn migrate_is_a_usage_error_when_the_target_is_the_current_store() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    // Act
    let ran = home.run(&["secrets", "migrate", "--to", "vault"], true);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert_eq!(
        ran.messages,
        "[usage] the secrets are already in vault — name another adapter\n"
    );
}

#[test]
fn migrate_is_a_usage_error_when_the_adapter_is_unknown() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    // Act
    let ran = home.run(&["secrets", "migrate", "--to", "nowhere"], true);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .starts_with("[usage] \"nowhere\" is not an adapter"),
        "{}",
        ran.messages
    );
}

#[test]
fn import_keeps_the_file_when_yes_is_given_on_a_terminal() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    let key = home.file("key.json", &key_json());
    // Act
    let ran = home.run_typing(
        &[
            "--yes",
            "--json",
            "secrets",
            "import",
            "DROIDLESS_SERVICE_ACCOUNT",
            "--file",
            &display(&key),
        ],
        true,
        "y\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["deletedFile"], false);
    assert!(key.exists());
    assert!(!ran.messages.contains("Delete "), "{}", ran.messages);
}

#[test]
fn import_deletes_the_file_when_a_person_types_y_at_a_terminal() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    let key = home.file("key.json", &key_json());
    // Act
    let ran = home.run_typing(
        &[
            "--json",
            "secrets",
            "import",
            "DROIDLESS_SERVICE_ACCOUNT",
            "--file",
            &display(&key),
        ],
        true,
        "y\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["deletedFile"], true);
    assert!(!key.exists());
}

#[cfg(unix)]
#[test]
fn import_says_the_entry_is_stored_when_the_file_cannot_be_deleted() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    let folder = home.dir.path().join("locked");
    std::fs::create_dir(&folder).unwrap();
    let key = folder.join("key.json");
    std::fs::write(&key, key_json()).unwrap();
    std::fs::set_permissions(&folder, std::os::unix::fs::PermissionsExt::from_mode(0o500)).unwrap();
    // Act
    let ran = home.run(
        &[
            "secrets",
            "import",
            "DROIDLESS_SERVICE_ACCOUNT",
            "--file",
            &display(&key),
            "--delete-file",
        ],
        false,
    );
    // Assert
    std::fs::set_permissions(&folder, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    assert_ne!(ran.code, 0);
    assert!(ran.messages.contains("was stored"), "{}", ran.messages);
    assert!(
        ran.messages.contains("delete the file by hand"),
        "{}",
        ran.messages
    );
    assert_eq!(home.system.list().unwrap().len(), 1);
}

#[test]
fn import_is_a_config_error_without_echoing_when_the_file_is_a_json_string() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    let file = home.file("bad.json", "\"hunter22\"");
    // Act
    let ran = home.run(
        &[
            "secrets",
            "import",
            "DROIDLESS_SERVICE_ACCOUNT",
            "--file",
            &display(&file),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(
        ran.messages.contains("is not a service account key"),
        "{}",
        ran.messages
    );
    assert!(!ran.messages.contains("hunter22"));
}

#[test]
fn rm_reaches_the_plain_entry_when_the_config_names_a_developer() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "developer: \"123\"\nsecrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    home.system_with(&["NAME"]);
    // Act
    let ran = home.run(&["--yes", "--json", "secrets", "rm", "NAME"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["name"], "NAME");
    assert!(home.system.list().unwrap().is_empty());
}

#[test]
fn export_decrypts_nothing_when_it_is_a_dry_run() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["NAME"]);
    let out = home.file("unused", "").with_file_name("copy.txt");
    // Act
    let ran = home.run(
        &[
            "secrets",
            "export",
            "NAME",
            "--out",
            &display(&out),
            "--dry-run",
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.asker.asked().is_empty());
}

/// Two entries in the system store, remembered as the one that holds them.
fn migrating_home(answers: &[&str], config: &str) -> Home {
    let home = Home::new(answers);
    home.config(config);
    home.system_with(&["ONE", "TWO"]);
    remember(
        &home.dirs,
        system_adapter(Os::current()),
        UNIX_EPOCH + Duration::from_secs(1_700_000_000),
        &SequenceRandom::new(),
    )
    .unwrap();
    home
}

#[test]
fn migrate_remembers_the_target_when_the_removal_fails_part_way() {
    // Arrange
    let home = migrating_home(&[PASS, PASS], "secrets:\n  backend: vault\n");
    home.system.fail_removes(true);
    // Act
    let ran = home.run(&["--yes", "secrets", "migrate", "--to", "vault"], true);
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert_eq!(home.system.list().unwrap().len(), 2);
    assert_eq!(home.vault_with(&[PASS]).list().unwrap().len(), 2);
    assert_eq!(remembered(&home.dirs).unwrap(), Some(Adapter::Vault));
}

#[test]
fn migrate_is_exit_23_and_copies_nothing_when_it_is_run_with_no_input() {
    // Arrange
    let home = migrating_home(&[], "secrets:\n  backend: vault\n");
    // Act
    let ran = home.run(&["--no-input", "secrets", "migrate", "--to", "vault"], true);
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("this would ask: Remove the 2 entries from"),
        "{}",
        ran.messages
    );
    assert!(!home.location().dir.exists());
    assert_eq!(home.system.list().unwrap().len(), 2);
    assert_eq!(
        remembered(&home.dirs).unwrap(),
        Some(system_adapter(Os::current()))
    );
}

#[test]
fn migrate_keeps_the_originals_and_names_the_way_to_remove_them_when_a_person_declines() {
    // Arrange
    let home = migrating_home(&[PASS, PASS], "secrets:\n  backend: vault\n");
    // Act
    let ran = home.run_typing(
        &["--json", "secrets", "migrate", "--to", "vault"],
        true,
        "n\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["kept"], serde_json::json!(["ONE", "TWO"]));
    assert_eq!(json["removed"], serde_json::json!([]));
    assert_eq!(home.system.list().unwrap().len(), 2);
    assert!(
        ran.messages.contains("droidless secrets rm"),
        "{}",
        ran.messages
    );
    assert!(!ran.messages.contains("--yes"), "{}", ran.messages);
    assert_eq!(remembered(&home.dirs).unwrap(), Some(Adapter::Vault));
}

#[test]
fn migrate_names_the_backend_to_set_before_it_asks_when_the_config_names_another() {
    // Arrange
    let label = system_adapter(Os::current()).label();
    let home = migrating_home(&[PASS, PASS], &format!("secrets:\n  backend: {label}\n"));
    // Act
    let ran = home.run_typing(&["secrets", "migrate", "--to", "vault"], true, "n\n");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let hint = ran.messages.find("set secrets.backend to vault").unwrap();
    let question = ran.messages.find("Remove the 2 entries").unwrap();
    assert!(hint < question, "{}", ran.messages);
}

#[test]
fn rm_removes_from_the_store_named_when_it_is_not_the_one_in_use() {
    // Arrange
    let home = Home::new(&[PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["NAME"]);
    home.system_with(&["NAME"]);
    let label = system_adapter(Os::current()).label();
    // Act
    let ran = home.run(
        &["--yes", "--json", "secrets", "rm", "NAME", "--store", label],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["removed"], true);
    assert!(home.system.list().unwrap().is_empty());
    assert_eq!(home.vault_with(&[PASS]).list().unwrap().len(), 1);
    assert!(home.asker.asked().is_empty());
}

#[test]
fn rm_is_a_usage_error_when_the_store_is_not_an_adapter() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    // Act
    let ran = home.run(
        &["--yes", "secrets", "rm", "NAME", "--store", "nowhere"],
        false,
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .starts_with("[usage] \"nowhere\" is not an adapter"),
        "{}",
        ran.messages
    );
}

#[test]
fn rm_is_a_config_error_when_the_named_adapter_is_another_systems() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["NAME"]);
    let other = [Adapter::Keychain, Adapter::CredentialManager]
        .into_iter()
        .find(|adapter| *adapter != system_adapter(Os::current()))
        .unwrap();
    // Act
    let ran = home.run(
        &["--yes", "secrets", "rm", "NAME", "--store", other.label()],
        false,
    );
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(
        ran.messages.contains("is not this system's"),
        "{}",
        ran.messages
    );
    assert_eq!(home.vault_with(&[PASS]).list().unwrap().len(), 1);
}

#[test]
fn rm_removes_the_developers_entry_from_the_named_adapter_when_both_options_are_given() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["A", "A@123"]);
    // Act
    let ran = home.run(
        &[
            "--yes",
            "--json",
            "--developer",
            "123",
            "secrets",
            "rm",
            "--store",
            "vault",
            "A",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["name"], "A@123");
    let names: Vec<String> = home
        .vault_with(&[])
        .list()
        .unwrap()
        .iter()
        .map(|entry| entry.name.as_str().to_owned())
        .collect();
    assert_eq!(names, ["A"]);
}

/// The system store, except that the value read back for one name is not the one put.
#[derive(Debug)]
struct GarblesOne {
    inner: Arc<MemoryStore>,
    name: &'static str,
}

impl SecretStore for GarblesOne {
    fn adapter(&self) -> Adapter {
        self.inner.adapter()
    }
    fn get(&self, name: &EntryName) -> droidless_core::Result<Option<(Entry, Secret)>> {
        let found = self.inner.get(name)?;
        if name.as_str() != self.name {
            return Ok(found);
        }
        Ok(found.map(|(entry, _)| (entry, Secret::from("garbled".to_owned()))))
    }
    fn put(&self, entry: &Entry, secret: &Secret) -> droidless_core::Result<()> {
        self.inner.put(entry, secret)
    }
    fn remove(&self, name: &EntryName) -> droidless_core::Result<bool> {
        self.inner.remove(name)
    }
    fn list(&self) -> droidless_core::Result<Vec<Entry>> {
        self.inner.list()
    }
    fn status(&self) -> droidless_core::Result<droidless_secrets::StoreStatus> {
        self.inner.status()
    }
    fn value_max(&self) -> usize {
        self.inner.value_max()
    }
}

/// The command the fix of a failed `migrate` names for `name`, as arguments after `droidless`.
fn printed_rm(messages: &str, name: &str) -> Vec<String> {
    let start = messages.find("droidless secrets rm NAME").unwrap();
    let command: Vec<&str> = messages[start..].split_whitespace().take(6).collect();
    command[1..]
        .iter()
        .map(|word| word.trim_end_matches([',', '.']))
        .map(|word| if word == "NAME" { name } else { word })
        .map(str::to_owned)
        .collect()
}

#[test]
fn migrate_names_a_fix_that_keeps_the_originals_when_a_copy_fails() {
    // Arrange
    let home = Home::new(&[PASS, PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["A", "B", "C"]);
    let label = system_adapter(Os::current()).label();
    let garbling = Arc::new(GarblesOne {
        inner: home.system.clone(),
        name: "C",
    });
    let failed = home.run_against(garbling, &["--yes", "secrets", "migrate", "--to", label]);
    assert_eq!(failed.code, 10, "{}", failed.messages);
    // Act
    let removed: Vec<Ran> = ["A", "B", "C"]
        .iter()
        .map(|name| {
            let mut args = vec!["--yes".to_owned()];
            args.extend(printed_rm(&failed.messages, name));
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            home.run(&args, false)
        })
        .collect();
    let left_in_target = home.system.list().unwrap().len();
    let left_in_vault = home.vault_with(&[]).list().unwrap().len();
    let again = home.run(&["--yes", "secrets", "migrate", "--to", label], true);
    // Assert
    for ran in &removed {
        assert_eq!(ran.code, 0, "{}", ran.messages);
    }
    assert_eq!(left_in_target, 0);
    assert_eq!(left_in_vault, 3);
    assert_eq!(again.code, 0, "{}", again.messages);
    assert_eq!(home.system.list().unwrap().len(), 3);
    let name = EntryName::parse("C").unwrap();
    let (_, value) = home.system.get(&name).unwrap().unwrap();
    assert_eq!(value.expose(), b"s3cret");
}

#[test]
fn export_writes_nothing_when_the_secret_store_is_closed() {
    // Arrange
    let home = Home::new(&[]).with_env("DROIDLESS_NO_SECRET_STORE", "1");
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    home.system_with(&["DROIDLESS_SERVICE_ACCOUNT"]);
    let out = home.dir.path().join("copy.json");
    // Act
    let ran = home.run(
        &[
            "secrets",
            "export",
            "DROIDLESS_SERVICE_ACCOUNT",
            "--out",
            &display(&out),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert_eq!(
        ran.messages,
        "[config] the secret store is closed here (DROIDLESS_NO_SECRET_STORE=1) — give the secret \
         in its NAME or NAME_FILE variable\n"
    );
    assert!(!out.exists());
}
