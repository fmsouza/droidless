use droidless_core::Os;
use droidless_secrets::{EntryName, SecretStore, system_adapter};
use droidless_testkit::service_account_json;

use crate::home::{Home, Ran};

const EMAIL: &str = "bot@p1.iam.gserviceaccount.com";
const NAME: &str = "DROIDLESS_SERVICE_ACCOUNT@123";

fn home() -> Home {
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    home
}

fn accepted(home: &Home) {
    home.transport.then_json(
        200,
        serde_json::json!({"access_token": "ya29.abc", "expires_in": 3600}),
    );
}

fn import(home: &Home, extra: &[&str], terminal: bool) -> Ran {
    let key = home.file("key.json", &service_account_json(EMAIL));
    let path = key.display().to_string();
    let mut args = vec![
        "--json",
        "--developer",
        "123",
        "auth",
        "service-account",
        "import",
        "--file",
        &path,
    ];
    args.extend_from_slice(extra);
    home.run(&args, terminal)
}

fn stored(home: &Home) -> Vec<droidless_secrets::Entry> {
    home.system.list().unwrap()
}

#[test]
fn import_verifies_then_stores_the_key_under_the_developer_when_google_accepts_it() {
    // Arrange
    let home = home();
    accepted(&home);
    // Act
    let ran = import(&home, &[], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["verified"], true);
    assert_eq!(json["name"], NAME);
    assert_eq!(json["clientEmail"], EMAIL);
    assert_eq!(json["keyId"], "kid1");
    assert_eq!(json["projectId"], "p1");
    assert_eq!(json["replaced"], false);
    assert_eq!(json["deletedFile"], false);
    assert_eq!(json["dryRun"], false);
    assert_eq!(home.transport.sent().len(), 1);
    let entries = stored(&home);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name.as_str(), NAME);
    assert_eq!(entries[0].metadata.fields["clientEmail"], EMAIL);
    assert_eq!(entries[0].metadata.fields["keyId"], "kid1");
    assert_eq!(entries[0].metadata.fields["type"], "service_account");
    let (_, secret) = home
        .system
        .get(&EntryName::parse(NAME).unwrap())
        .unwrap()
        .unwrap();
    assert!(secret.expose().starts_with(b"{"));
}

#[test]
fn import_stores_nothing_when_google_refuses_the_key() {
    // Arrange
    let home = home();
    home.transport
        .then_json(400, serde_json::json!({"error": "invalid_grant"}));
    // Act
    let ran = import(&home, &[], false);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(ran.messages.starts_with("[account] "), "{}", ran.messages);
    assert!(stored(&home).is_empty());
}

#[test]
fn import_asks_google_nothing_when_told_not_to_verify() {
    // Arrange
    let home = home();
    // Act
    let ran = import(&home, &["--no-verify"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["verified"], false);
    assert!(home.transport.sent().is_empty());
    assert_eq!(stored(&home).len(), 1);
}

#[test]
fn import_sends_and_stores_nothing_when_it_is_a_dry_run() {
    // Arrange
    let home = home();
    // Act
    let ran = import(&home, &["--dry-run"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["verified"], false);
    assert_eq!(json["name"], NAME);
    assert!(home.transport.sent().is_empty());
    assert!(stored(&home).is_empty());
}

#[test]
fn import_is_a_usage_error_when_no_developer_is_known() {
    // Arrange
    let home = home();
    let key = home.file("key.json", &service_account_json(EMAIL));
    // Act
    let ran = home.run(
        &[
            "auth",
            "service-account",
            "import",
            "--file",
            &key.display().to_string(),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .starts_with("[usage] which developer account is this for?"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn import_uses_the_configs_developer_when_the_option_is_absent() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "developer: \"123\"\nsecrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    let key = home.file("key.json", &service_account_json(EMAIL));
    // Act
    let ran = home.run(
        &[
            "--json",
            "auth",
            "service-account",
            "import",
            "--no-verify",
            "--file",
            &key.display().to_string(),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(stored(&home)[0].name.as_str(), NAME);
}

#[test]
fn import_is_a_config_error_when_the_key_names_another_token_endpoint() {
    // Arrange
    let home = home();
    let mut json: serde_json::Value = serde_json::from_str(&service_account_json(EMAIL)).unwrap();
    json["token_uri"] = "https://evil.example/token".into();
    let key = home.file("evil.json", &json.to_string());
    let path = key.display().to_string();
    // Act
    let ran = home.run(
        &[
            "--developer",
            "123",
            "auth",
            "service-account",
            "import",
            "--file",
            &path,
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(ran.messages.contains(&path), "{}", ran.messages);
    assert!(ran.messages.contains("evil.example"), "{}", ran.messages);
    assert!(!ran.messages.contains("PRIVATE KEY"), "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
    assert!(stored(&home).is_empty());
}

#[test]
fn import_is_exit_20_when_the_store_refuses_the_key() {
    // Arrange
    let home = home();
    home.system.fail_puts(true);
    // Act
    let ran = import(&home, &["--no-verify"], false);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(ran.messages.starts_with("[account] "), "{}", ran.messages);
}

#[test]
fn import_leaves_the_entry_when_a_person_declines_to_replace_it() {
    // Arrange
    let home = home();
    let first = import(&home, &["--no-verify"], false);
    assert_eq!(first.code, 0, "{}", first.messages);
    accepted(&home);
    let key = home.file(
        "other.json",
        &service_account_json("new@p1.iam.gserviceaccount.com"),
    );
    // Act
    let ran = home.run_typing(
        &[
            "--json",
            "--developer",
            "123",
            "auth",
            "service-account",
            "import",
            "--file",
            &key.display().to_string(),
        ],
        true,
        "n\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(stored(&home)[0].metadata.fields["clientEmail"], EMAIL);
    assert!(
        ran.messages.contains("Replace the entry"),
        "{}",
        ran.messages
    );
    let json = ran.json();
    assert_eq!(json["replaced"], false);
    assert_eq!(json["verified"], false);
    assert_eq!(json["clientEmail"], serde_json::Value::Null);
    assert_eq!(json["keyId"], serde_json::Value::Null);
    assert_eq!(json["projectId"], serde_json::Value::Null);
}

#[test]
fn import_deletes_the_file_when_asked_to() {
    // Arrange
    let home = home();
    let key = home.file("key.json", &service_account_json(EMAIL));
    // Act
    let ran = home.run(
        &[
            "--json",
            "--developer",
            "123",
            "auth",
            "service-account",
            "import",
            "--no-verify",
            "--delete-file",
            "--file",
            &key.display().to_string(),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["deletedFile"], true);
    assert!(!key.exists());
}

#[test]
fn no_stream_shows_the_private_key_when_a_key_is_imported_verbosely() {
    // Arrange
    let home = home();
    accepted(&home);
    // Act
    let ran = import(&home, &["--verbose"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("> POST https://oauth2.googleapis.com/token"),
        "{}",
        ran.messages
    );
    for stream in [&ran.out, &ran.messages] {
        assert!(!stream.contains("PRIVATE KEY"), "{stream}");
        assert!(!stream.contains("eyJ"), "{stream}");
    }
}

#[test]
fn list_shows_the_accounts_without_opening_a_secret_when_the_vault_is_locked() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["DROIDLESS_SERVICE_ACCOUNT@123"]);
    // Act
    let ran = home.run(&["--json", "auth", "service-account", "list"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let accounts = &ran.json()["serviceAccounts"];
    assert_eq!(accounts[0]["name"], NAME);
    assert_eq!(accounts[0]["clientEmail"], "a@b");
    assert_eq!(accounts[0]["developer"], "123");
    assert_eq!(accounts[0]["created"], "2023-11-14T22:13:20Z");
    assert!(home.asker.asked().is_empty());
}

#[test]
fn list_says_so_when_no_service_account_is_stored() {
    // Arrange
    let home = home();
    // Act
    let ran = home.run(&["auth", "service-account", "list"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "No service accounts are stored.\n");
}

/// A workload identity file whose token file is an absolute path on every system.
fn workload_identity() -> String {
    let token = if cfg!(windows) {
        r"C:\run\token"
    } else {
        "/run/token"
    };
    serde_json::json!({
        "type": "external_account",
        "audience": "//iam.googleapis.com/projects/1/locations/global/workloadIdentityPools/droidless/providers/github",
        "subject_token_type": "urn:ietf:params:oauth:token-type:id_token",
        "token_url": "https://sts.googleapis.com/v1/token",
        "credential_source": {"file": token},
    })
    .to_string()
}

fn import_text(home: &Home, text: &str) -> Ran {
    let key = home.file("other.json", text);
    home.run(
        &[
            "--json",
            "--developer",
            "123",
            "auth",
            "service-account",
            "import",
            "--no-verify",
            "--file",
            &key.display().to_string(),
        ],
        false,
    )
}

#[test]
fn import_stores_the_type_only_when_the_file_is_a_workload_identity() {
    // Arrange
    let home = home();
    // Act
    let ran = import_text(&home, &workload_identity());
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["clientEmail"], serde_json::Value::Null);
    assert_eq!(json["keyId"], serde_json::Value::Null);
    assert_eq!(json["projectId"], serde_json::Value::Null);
    let entries = stored(&home);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name.as_str(), NAME);
    assert_eq!(entries[0].metadata.fields["type"], "external_account");
    assert_eq!(entries[0].metadata.fields.len(), 1);
}

#[test]
fn import_is_a_config_error_naming_the_file_when_the_type_is_unknown() {
    // Arrange
    let home = home();
    // Act
    let ran = import_text(
        &home,
        r#"{"type": "authorized_user", "refresh_token": "LEAK"}"#,
    );
    // Assert
    let path = home.dir.path().join("other.json").display().to_string();
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(ran.messages.starts_with("[config] "), "{}", ran.messages);
    assert!(ran.messages.contains(&path), "{}", ran.messages);
    assert!(!ran.messages.contains("LEAK"), "{}", ran.messages);
    assert!(stored(&home).is_empty());
    assert!(home.transport.sent().is_empty());
}

/// The developer's entry as an import of a key for `REVOKED` leaves it, under `type`.
fn entry_of(home: &Home, kind: &str) {
    let mut fields = std::collections::BTreeMap::from([("type".to_owned(), kind.to_owned())]);
    if kind == "service_account" {
        fields.insert("clientEmail".to_owned(), REVOKED.to_owned());
        fields.insert("keyId".to_owned(), "ab12".to_owned());
        fields.insert("projectId".to_owned(), "p1".to_owned());
    }
    let entry = droidless_secrets::Entry {
        name: EntryName::parse(NAME).unwrap(),
        metadata: droidless_secrets::Metadata {
            kind: droidless_secrets::Kind::ServiceAccount,
            developer: Some("123".to_owned()),
            created: 1_700_000_000,
            expires: None,
            fields,
        },
    };
    home.system
        .put(&entry, &droidless_core::Secret::from("{}".to_owned()))
        .unwrap();
}

fn revoke(home: &Home, extra: &[&str], terminal: bool) -> Ran {
    let mut args = vec![
        "--json",
        "--developer",
        "123",
        "auth",
        "service-account",
        "revoke",
    ];
    args.extend_from_slice(extra);
    home.run(&args, terminal)
}

fn logged_in() -> Home {
    home().with_env("DROIDLESS_GCLOUD_ACCESS_TOKEN", "tok")
}

/// The account of the entry `revoke` deletes a key of: Google accepts its ID.
const REVOKED: &str = "droidless@p1.iam.gserviceaccount.com";
const KEY_URL: &str = "https://iam.googleapis.com/v1/projects/p1/serviceAccounts/droidless@p1.iam.gserviceaccount.com/keys/ab12";

#[test]
fn create_is_a_usage_error_when_github_is_given() {
    // Arrange
    let home = logged_in();
    // Act
    let ran = home.run(
        &[
            "--developer",
            "123",
            "auth",
            "service-account",
            "create",
            "--project-id",
            "p1",
            "--github",
            "acme/app",
            "--github-repository-id",
            "123456",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert_eq!(
        ran.messages,
        "[usage] a workload identity has no key to store — use droidless cloud bootstrap --github \
         <OWNER/REPO> --github-repository-id <ID>\n"
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn create_makes_a_new_key_even_when_the_store_has_one_for_the_developer() {
    // Arrange
    let home = logged_in();
    entry_of(&home, "service_account");
    home.transport
        .then_json(200, serde_json::json!({"name": "projects/42"}));
    let services: Vec<_> = [
        "androidpublisher.googleapis.com",
        "playdeveloperreporting.googleapis.com",
        "iam.googleapis.com",
        "iamcredentials.googleapis.com",
        "sts.googleapis.com",
    ]
    .iter()
    .map(|api| serde_json::json!({"name": format!("projects/42/services/{api}"), "state": "ENABLED"}))
    .collect();
    home.transport
        .then_json(200, serde_json::json!({ "services": services }));
    home.transport.then_json(200, serde_json::json!({}));
    let file = service_account_json("droidless@p1.iam.gserviceaccount.com");
    home.transport.then_json(
        200,
        serde_json::json!({
            "name": "projects/p1/serviceAccounts/droidless@p1.iam.gserviceaccount.com/keys/cd34",
            "privateKeyData": base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &file),
        }),
    );
    // Act
    let ran = home.run(
        &[
            "--json",
            "--yes",
            "--developer",
            "123",
            "auth",
            "service-account",
            "create",
            "--project-id",
            "p1",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["stored"], NAME);
    let (_, secret) = home
        .system
        .get(&EntryName::parse(NAME).unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(secret.expose(), file.as_bytes());
}

#[test]
fn create_names_the_replaced_key_in_the_plan_and_the_result_when_the_store_has_one() {
    // Arrange
    let home = logged_in();
    entry_of(&home, "service_account");
    home.transport
        .then_json(200, serde_json::json!({"name": "projects/42"}));
    let services: Vec<_> = [
        "androidpublisher.googleapis.com",
        "playdeveloperreporting.googleapis.com",
        "iam.googleapis.com",
        "iamcredentials.googleapis.com",
        "sts.googleapis.com",
    ]
    .iter()
    .map(|api| serde_json::json!({"name": format!("projects/42/services/{api}"), "state": "ENABLED"}))
    .collect();
    home.transport
        .then_json(200, serde_json::json!({ "services": services }));
    home.transport.then_json(200, serde_json::json!({}));
    let file = service_account_json(REVOKED);
    home.transport.then_json(
        200,
        serde_json::json!({
            "name": format!("projects/p1/serviceAccounts/{REVOKED}/keys/cd34"),
            "privateKeyData": base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &file),
        }),
    );
    let replacing =
        "replacing the stored key ab12, which stays valid at Google until you delete it.";
    // Act
    let ran = home.run(
        &[
            "--yes",
            "--developer",
            "123",
            "auth",
            "service-account",
            "create",
            "--project-id",
            "p1",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "A new key will be made and stored as {NAME}, {replacing}"
        )),
        "{}",
        ran.messages
    );
    assert!(
        ran.out
            .contains(&format!("Stored the new key as {NAME}, {replacing}")),
        "{}",
        ran.out
    );
}

#[test]
fn revoke_deletes_at_google_then_removes_the_entry_when_confirmed() {
    // Arrange
    let home = logged_in();
    entry_of(&home, "service_account");
    home.transport.then_json(200, serde_json::json!({}));
    // Act
    let ran = revoke(&home, &["--yes"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json(),
        serde_json::json!({
            "deletedAtGoogle": true,
            "dryRun": false,
            "keyId": "ab12",
            "name": NAME,
            "removed": true,
        })
    );
    let sent = home.transport.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].method.as_str(), "DELETE");
    assert_eq!(sent[0].url.as_str(), KEY_URL);
    assert!(stored(&home).is_empty());
}

#[test]
fn revoke_removes_the_entry_when_google_no_longer_has_the_key() {
    // Arrange
    let home = logged_in();
    entry_of(&home, "service_account");
    home.transport
        .then_json(404, serde_json::json!({"error": {"status": "NOT_FOUND"}}));
    // Act
    let ran = revoke(&home, &["--yes"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["deletedAtGoogle"], true);
    assert_eq!(ran.json()["removed"], true);
    assert!(stored(&home).is_empty());
}

#[test]
fn revoke_keeps_the_entry_when_google_refuses() {
    // Arrange
    let home = logged_in();
    entry_of(&home, "service_account");
    home.transport.then_json(
        403,
        serde_json::json!({"error": {"code": 403, "status": "PERMISSION_DENIED", "message": "no"}}),
    );
    // Act
    let ran = revoke(&home, &["--yes"], false);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(ran.messages.starts_with("[account] "), "{}", ran.messages);
    assert_eq!(stored(&home).len(), 1);
}

#[test]
fn revoke_is_exit_23_when_there_is_no_terminal_and_no_yes() {
    // Arrange
    let home = logged_in();
    entry_of(&home, "service_account");
    // Act
    let ran = revoke(&home, &[], false);
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
    assert_eq!(stored(&home).len(), 1);
}

#[test]
fn revoke_sends_nothing_when_it_is_a_dry_run() {
    // Arrange
    let home = logged_in();
    entry_of(&home, "service_account");
    // Act
    let ran = revoke(&home, &["--dry-run"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json(),
        serde_json::json!({
            "deletedAtGoogle": false,
            "dryRun": true,
            "keyId": "ab12",
            "name": NAME,
            "removed": false,
        })
    );
    assert!(home.transport.sent().is_empty());
    assert_eq!(stored(&home).len(), 1);
}

#[test]
fn revoke_deletes_nothing_when_a_person_declines_the_question() {
    // Arrange
    let home = logged_in();
    entry_of(&home, "service_account");
    // Act
    let ran = home.run_typing(
        &["--developer", "123", "auth", "service-account", "revoke"],
        true,
        "n\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "Delete the key ab12 of {REVOKED} at Google and remove it from the store? It cannot be undone."
        )),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
    assert_eq!(stored(&home).len(), 1);
}

#[test]
fn revoke_is_an_account_error_naming_the_console_page_when_there_is_no_cloud_login() {
    // Arrange
    let home = home();
    entry_of(&home, "service_account");
    // Act
    let ran = revoke(&home, &["--yes"], false);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages
            .starts_with("[account] no Google Cloud login was found — "),
        "{}",
        ran.messages
    );
    assert!(
        ran.messages
            .contains("https://console.cloud.google.com/iam-admin/serviceaccounts?project=p1"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
    assert_eq!(stored(&home).len(), 1);
}

#[test]
fn revoke_only_removes_a_workload_identity_entry_when_confirmed() {
    // Arrange
    let home = home();
    entry_of(&home, "external_account");
    // Act
    let ran = revoke(&home, &["--yes"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["deletedAtGoogle"], false);
    assert_eq!(json["removed"], true);
    assert_eq!(json["keyId"], serde_json::Value::Null);
    assert!(home.transport.sent().is_empty());
    assert!(stored(&home).is_empty());
}

#[test]
fn revoke_is_an_account_error_when_the_developer_has_no_entry() {
    // Arrange
    let home = logged_in();
    // Act
    let ran = revoke(&home, &["--yes"], false);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(ran.messages.contains(NAME), "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

/// The developer's service account entry, with `fields` and `type: service_account`.
fn entry_with(home: &Home, fields: &[(&str, &str)]) {
    let mut fields: std::collections::BTreeMap<String, String> = fields
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    fields.insert("type".to_owned(), "service_account".to_owned());
    let entry = droidless_secrets::Entry {
        name: EntryName::parse(NAME).unwrap(),
        metadata: droidless_secrets::Metadata {
            kind: droidless_secrets::Kind::ServiceAccount,
            developer: Some("123".to_owned()),
            created: 1_700_000_000,
            expires: None,
            fields,
        },
    };
    home.system
        .put(&entry, &droidless_core::Secret::from("{}".to_owned()))
        .unwrap();
}

#[test]
fn revoke_deletes_under_the_emails_project_when_the_entry_names_no_project() {
    // Arrange
    let home = logged_in();
    entry_with(&home, &[("clientEmail", REVOKED), ("keyId", "ab12")]);
    home.transport.then_json(200, serde_json::json!({}));
    // Act
    let ran = revoke(&home, &["--yes"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let sent = home.transport.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].method.as_str(), "DELETE");
    assert_eq!(sent[0].url.as_str(), KEY_URL);
    assert!(stored(&home).is_empty());
}

#[test]
fn revoke_is_an_account_error_and_keeps_the_entry_when_its_email_is_not_a_service_accounts() {
    // Arrange
    let home = logged_in();
    entry_with(
        &home,
        &[("clientEmail", "someone@example.com"), ("keyId", "ab12")],
    );
    // Act
    let ran = revoke(&home, &["--yes"], false);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(ran.messages.starts_with("[account] "), "{}", ran.messages);
    assert!(
        ran.messages.ends_with(&format!(
            " — the stored entry {NAME} names no service account droidless can revoke; delete the \
             key in the Google Cloud console and run droidless secrets rm {NAME}\n"
        )),
        "{}",
        ran.messages
    );
    assert_eq!(ran.messages.matches(" — ").count(), 1, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
    assert_eq!(stored(&home).len(), 1);
}

/// The developer's service account entry with no fields, as `secrets import` made it before it
/// recorded them, holding `secret`.
fn bare_entry(home: &Home, secret: &str) {
    let entry = droidless_secrets::Entry {
        name: EntryName::parse(NAME).unwrap(),
        metadata: droidless_secrets::Metadata {
            kind: droidless_secrets::Kind::ServiceAccount,
            developer: Some("123".to_owned()),
            created: 1_700_000_000,
            expires: None,
            fields: std::collections::BTreeMap::new(),
        },
    };
    home.system
        .put(&entry, &droidless_core::Secret::from(secret.to_owned()))
        .unwrap();
}

/// The key file of `REVOKED`, whose ID Google accepts.
fn revoked_key() -> String {
    service_account_json(REVOKED).replace("\"kid1\"", "\"ab12\"")
}

#[test]
fn revoke_reads_the_stored_key_and_deletes_it_at_google_when_the_entry_names_no_key() {
    // Arrange
    let home = logged_in();
    bare_entry(&home, &revoked_key());
    home.transport.then_json(200, serde_json::json!({}));
    // Act
    let ran = revoke(&home, &["--yes"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["deletedAtGoogle"], true);
    assert_eq!(ran.json()["keyId"], "ab12");
    let sent = home.transport.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].method.as_str(), "DELETE");
    assert_eq!(sent[0].url.as_str(), KEY_URL);
    assert!(stored(&home).is_empty());
}

#[test]
fn revoke_only_removes_an_entry_naming_no_key_when_it_holds_a_workload_identity() {
    // Arrange
    let home = logged_in();
    bare_entry(&home, &workload_identity());
    // Act
    let ran = revoke(&home, &["--yes"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["deletedAtGoogle"], false);
    assert_eq!(ran.json()["removed"], true);
    assert!(home.transport.sent().is_empty());
    assert!(stored(&home).is_empty());
}

#[test]
fn revoke_is_an_account_error_and_keeps_an_entry_naming_no_key_when_it_holds_no_key() {
    // Arrange
    let home = logged_in();
    bare_entry(&home, r#"{"type":"service_account","private_key":"LEAK"}"#);
    // Act
    let ran = revoke(&home, &["--yes"], false);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert_eq!(
        ran.messages,
        format!(
            "[account] the stored entry {NAME} holds no service account key droidless can read — \
             delete the key in the Google Cloud console and run droidless secrets rm {NAME}\n"
        )
    );
    assert!(home.transport.sent().is_empty());
    assert_eq!(stored(&home).len(), 1);
}

#[test]
fn revoke_reads_no_secret_when_an_entry_naming_no_key_is_revoked_in_a_dry_run() {
    // Arrange
    let home = logged_in();
    bare_entry(&home, &revoked_key());
    // Act
    let ran = home.run(
        &[
            "--developer",
            "123",
            "auth",
            "service-account",
            "revoke",
            "--dry-run",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        format!(
            "Would read the entry stored as {NAME}; if it holds a key, delete that key at \
             Google; remove the entry from the store.\n"
        )
    );
    assert!(home.transport.sent().is_empty());
    assert_eq!(stored(&home).len(), 1);
}

#[test]
fn revoke_dry_run_says_if_it_holds_a_key_when_the_entry_names_no_key() {
    // Arrange
    let home = logged_in();
    bare_entry(&home, &revoked_key());
    // Act
    let ran = home.run(
        &[
            "--developer",
            "123",
            "auth",
            "service-account",
            "revoke",
            "--dry-run",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        format!(
            "Would read the entry stored as {NAME}; if it holds a key, delete that key at \
             Google; remove the entry from the store.\n"
        )
    );
}

#[test]
fn status_reports_the_stored_account_without_asking_when_the_vault_is_locked() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&[NAME]);
    // Act
    let ran = home.run(&["--json", "--developer", "123", "auth", "status"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["credential"]["origin"], "store");
    assert_eq!(json["credential"]["kind"], "service-account");
    assert_eq!(json["credential"]["clientEmail"], "a@b");
    assert_eq!(json["developer"], "123");
    assert_eq!(json["held"], serde_json::json!([]));
    assert_eq!(json["session"], serde_json::Value::Null);
    assert_eq!(json["store"]["adapter"], "vault");
    assert_eq!(json["store"]["locked"], true);
    assert!(home.asker.asked().is_empty());
    assert!(home.transport.sent().is_empty());
}

#[test]
fn status_prefers_the_variable_when_ci_gives_the_key() {
    // Arrange
    let home = Home::new(&[]);
    let key = home.file("key.json", &service_account_json(EMAIL));
    let home = home
        .with_env("DROIDLESS_NO_SECRET_STORE", "1")
        .with_env("DROIDLESS_SERVICE_ACCOUNT_FILE", &key.display().to_string());
    // Act
    let ran = home.run(&["--json", "auth", "status"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["credential"]["origin"], "file");
    assert_eq!(json["credential"]["clientEmail"], EMAIL);
    assert_eq!(json["credential"]["keyId"], "kid1");
    assert_eq!(json["store"], serde_json::Value::Null);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn status_says_how_to_get_a_credential_when_there_is_none() {
    // Arrange
    let home = home();
    // Act
    let ran = home.run(&["auth", "status"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out.contains(
            "No API credential. Run droidless auth service-account import, or droidless auth \
             service-account create."
        ),
        "{}",
        ran.out
    );
}

#[test]
fn auth_status_names_the_broken_file_when_droidless_yml_cannot_be_read() {
    // Arrange
    let home = home();
    let project = home.project(&[("droidless.yml", b"unknownKey: x\n")]);
    let project = project.display().to_string();
    // Act
    let ran = home.run(&["--project", &project, "auth", "status"], false);
    let json = home.run(&["--project", &project, "--json", "auth", "status"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out
            .contains("developer: droidless.yml cannot be read: droidless.yml: "),
        "{}",
        ran.out
    );
    assert!(ran.out.contains("store: "), "{}", ran.out);
    assert_eq!(json.code, 0, "{}", json.messages);
    assert_eq!(json.json()["developer"], serde_json::Value::Null);
}

#[test]
fn status_shows_no_key_material_when_the_store_holds_a_key() {
    // Arrange
    let home = home();
    accepted(&home);
    assert_eq!(import(&home, &[], false).code, 0);
    // Act
    let json = home.run(&["--json", "--developer", "123", "auth", "status"], false);
    let human = home.run(&["--developer", "123", "auth", "status"], false);
    // Assert
    assert_eq!(json.code, 0, "{}", json.messages);
    assert_eq!(json.json()["credential"]["clientEmail"], EMAIL);
    assert!(human.out.contains(EMAIL), "{}", human.out);
    for stream in [&json.out, &json.messages, &human.out, &human.messages] {
        assert!(!stream.contains("PRIVATE KEY"), "{stream}");
    }
}

#[test]
fn status_is_a_config_error_naming_the_variable_when_the_key_in_it_is_not_one() {
    // Arrange
    let home = Home::new(&[]).with_env("DROIDLESS_SERVICE_ACCOUNT", "LEAK");
    // Act
    let ran = home.run(&["auth", "status"], false);
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(
        ran.messages.contains("DROIDLESS_SERVICE_ACCOUNT"),
        "{}",
        ran.messages
    );
    assert!(!ran.messages.contains("LEAK"), "{}", ran.messages);
}

#[test]
fn status_names_the_github_identity_when_the_provider_is_set() {
    // Arrange
    let home = Home::new(&[])
        .with_env("DROIDLESS_NO_SECRET_STORE", "1")
        .with_env(
            "DROIDLESS_WIF_PROVIDER",
            "projects/1/locations/global/workloadIdentityPools/p/providers/github",
        )
        .with_env("DROIDLESS_WIF_SERVICE_ACCOUNT", EMAIL);
    // Act
    let ran = home.run(&["--json", "auth", "status"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let credential = &ran.json()["credential"];
    assert_eq!(credential["kind"], "workload-identity");
    assert_eq!(credential["origin"], "github");
    assert_eq!(credential["clientEmail"], EMAIL);
}

#[test]
fn status_names_the_entries_in_several_when_several_fit_and_no_developer_is_given() {
    // Arrange
    let home = home();
    home.system_with(&["DROIDLESS_SERVICE_ACCOUNT@1", "DROIDLESS_SERVICE_ACCOUNT@2"]);
    // Act
    let ran = home.run(&["--json", "auth", "status"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["credential"], serde_json::Value::Null);
    assert_eq!(
        json["several"],
        serde_json::json!(["DROIDLESS_SERVICE_ACCOUNT@1", "DROIDLESS_SERVICE_ACCOUNT@2"])
    );
}

#[test]
fn status_gives_an_empty_several_when_one_credential_is_found() {
    // Arrange
    let home = home();
    home.system_with(&["DROIDLESS_SERVICE_ACCOUNT@1", NAME]);
    // Act
    let ran = home.run(&["--json", "--developer", "123", "auth", "status"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["credential"]["origin"], "store");
    assert_eq!(json["several"], serde_json::json!([]));
}
