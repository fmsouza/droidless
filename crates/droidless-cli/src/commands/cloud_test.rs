use std::collections::BTreeMap;
use std::path::PathBuf;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use droidless_core::{Os, Secret};
use droidless_secrets::{Entry, EntryName, Kind, Metadata, SecretStore, system_adapter};
use droidless_testkit::service_account_json;

use crate::home::{Home, PASS, Ran};

const EMAIL: &str = "droidless@p1.iam.gserviceaccount.com";
const NAME: &str = "DROIDLESS_SERVICE_ACCOUNT@123";
const APIS: &[&str] = &[
    "androidpublisher.googleapis.com",
    "playdeveloperreporting.googleapis.com",
    "iam.googleapis.com",
    "iamcredentials.googleapis.com",
    "sts.googleapis.com",
];

/// A home with a Cloud login and the system's store chosen.
fn home() -> Home {
    let home = Home::new(&[]).with_env("DROIDLESS_GCLOUD_ACCESS_TOKEN", "tok");
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    home
}

/// A home with a Cloud login and a real vault, which `answers` unlock.
fn vault_home(answers: &[&str]) -> Home {
    let home = Home::new(answers).with_env("DROIDLESS_GCLOUD_ACCESS_TOKEN", "tok");
    home.config("secrets:\n  backend: vault\n");
    home.vault(&[]);
    home
}

fn bootstrap(home: &Home, extra: &[&str], terminal: bool) -> Ran {
    let mut args = vec![
        "--developer",
        "123",
        "cloud",
        "bootstrap",
        "--project-id",
        "p1",
    ];
    args.extend_from_slice(extra);
    home.run(&args, terminal)
}

fn enabled() -> serde_json::Value {
    let services: Vec<_> = APIS
        .iter()
        .map(|api| serde_json::json!({"name": format!("projects/42/services/{api}"), "state": "ENABLED"}))
        .collect();
    serde_json::json!({ "services": services })
}

/// The reads of a project that has its APIs and its service account.
fn project_there(home: &Home) {
    home.transport
        .then_json(200, serde_json::json!({"name": "projects/42"}));
    home.transport.then_json(200, enabled());
    home.transport
        .then_json(200, serde_json::json!({"email": EMAIL}));
}

/// Google's answer to the key's creation; returns the key file it holds.
fn key_made(home: &Home) -> String {
    let file = service_account_json(EMAIL);
    home.transport.then_json(
        200,
        serde_json::json!({
            "name": format!("projects/p1/serviceAccounts/{EMAIL}/keys/ab12"),
            "privateKeyData": STANDARD.encode(&file),
        }),
    );
    file
}

fn lines(home: &Home) -> Vec<String> {
    home.transport
        .sent()
        .iter()
        .map(|request| format!("{} {}", request.method.as_str(), request.url.as_str()))
        .collect()
}

fn stored(home: &Home) -> Option<(Entry, Secret)> {
    home.system.get(&EntryName::parse(NAME).unwrap()).unwrap()
}

#[test]
fn bootstrap_prints_the_plan_and_changes_nothing_when_it_is_a_dry_run() {
    // Arrange
    let home = home();
    project_there(&home);
    // Act
    let ran = bootstrap(&home, &["--json", "--dry-run"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["developer"], "123");
    assert_eq!(json["done"], serde_json::json!([]));
    assert_eq!(json["stored"], serde_json::Value::Null);
    assert_eq!(json["federation"], serde_json::Value::Null);
    let steps = json["plan"]["steps"].as_array().unwrap();
    let actions: Vec<&str> = steps
        .iter()
        .map(|step| step["action"].as_str().unwrap())
        .collect();
    assert_eq!(actions, ["none", "none", "none", "create", "manual"]);
    let invitation = steps.last().unwrap();
    assert_eq!(invitation["web"], true);
    assert_eq!(invitation["checked"], false);
    assert_eq!(json["left"].as_array().unwrap().len(), 2);
    assert!(lines(&home).iter().all(|line| line.starts_with("GET ")));
    assert_eq!(home.transport.sent().len(), 3);
    assert!(stored(&home).is_none());
}

#[test]
fn bootstrap_says_in_words_what_it_would_do_when_it_is_a_dry_run() {
    // Arrange
    let home = home();
    home.transport
        .then_json(404, serde_json::json!({"error": {"status": "NOT_FOUND"}}));
    // Act
    let ran = bootstrap(&home, &["--dry-run"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(ran.out.contains("+ create project p1\n"), "{}", ran.out);
    assert!(
        ran.out
            .contains(&format!("+ create service account {EMAIL}\n")),
        "{}",
        ran.out
    );
    assert!(
        ran.out
            .contains(&format!("! invite {EMAIL} to Play [web, by hand]\n")),
        "{}",
        ran.out
    );
    assert!(
        ran.out
            .contains(&format!("A new key will be made and stored as {NAME}.")),
        "{}",
        ran.out
    );
}

#[test]
fn bootstrap_prints_the_steps_by_hand_when_there_is_no_cloud_login() {
    // Arrange
    let dry = Home::new(&[]);
    let real = Home::new(&[]);
    // Act
    let planned = bootstrap(&dry, &["--json", "--dry-run"], false);
    let refused = bootstrap(&real, &[], false);
    // Assert
    assert_eq!(planned.code, 0, "{}", planned.messages);
    let json = planned.json();
    let steps = json["plan"]["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 5);
    assert!(steps.iter().all(|step| step["action"] == "manual"));
    assert!(dry.transport.sent().is_empty());
    assert_eq!(refused.code, 20, "{}", refused.messages);
    assert!(refused.messages.contains("! project p1 [web, by hand]\n"));
    assert!(refused.messages.contains("! key [web, by hand]\n"));
    assert!(
        refused
            .messages
            .contains("gcloud auth application-default login")
    );
    assert!(refused.messages.contains("DROIDLESS_GCLOUD_ACCESS_TOKEN"));
    assert!(
        refused
            .messages
            .contains("droidless auth service-account import")
    );
    assert!(refused.messages.ends_with(
        "[account] no Google Cloud login was found — do the steps above by hand, or log in and \
         run it again\n"
    ));
    assert!(real.transport.sent().is_empty());
}

#[test]
fn bootstrap_is_exit_23_and_creates_nothing_when_it_would_ask_under_no_input() {
    // Arrange
    let home = home();
    project_there(&home);
    // Act
    let ran = bootstrap(&home, &["--no-input"], true);
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(lines(&home).iter().all(|line| line.starts_with("GET ")));
    assert!(stored(&home).is_none());
}

#[test]
fn bootstrap_stores_the_new_key_under_the_developer_when_confirmed() {
    // Arrange
    let home = home();
    project_there(&home);
    let file = key_made(&home);
    // Act
    let ran = bootstrap(&home, &["--json", "--yes"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["stored"], NAME);
    assert_eq!(json["dryRun"], false);
    assert_eq!(json["done"][0]["subject"], "key");
    assert_eq!(
        lines(&home).last().unwrap(),
        &format!("POST https://iam.googleapis.com/v1/projects/p1/serviceAccounts/{EMAIL}/keys")
    );
    let (entry, secret) = stored(&home).unwrap();
    assert_eq!(secret.expose(), file.as_bytes());
    assert_eq!(entry.metadata.kind, Kind::ServiceAccount);
    assert_eq!(entry.metadata.developer.as_deref(), Some("123"));
    let fields = &entry.metadata.fields;
    assert_eq!(fields["clientEmail"], EMAIL);
    assert_eq!(fields["keyId"], "kid1");
    assert_eq!(fields["projectId"], "p1");
    assert_eq!(fields["type"], "service_account");
    for stream in [&ran.out, &ran.messages] {
        assert!(!stream.contains("PRIVATE KEY"), "{stream}");
        assert!(!stream.contains(&STANDARD.encode(&file)), "{stream}");
    }
}

#[test]
fn bootstrap_says_what_it_did_and_what_is_left_when_it_is_done() {
    // Arrange
    let home = home();
    project_there(&home);
    let file = key_made(&home);
    // Act
    let ran = bootstrap(&home, &["--yes", "--verbose"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(ran.out.contains("+ create key"), "{}", ran.out);
    assert!(
        ran.out.contains(&format!("Stored the new key as {NAME}.")),
        "{}",
        ran.out
    );
    assert!(
        ran.out
            .contains(&format!("! invite {EMAIL} to Play [web, by hand]\n")),
        "{}",
        ran.out
    );
    assert!(ran.out.contains("users-and-permissions"), "{}", ran.out);
    assert!(ran.messages.contains("\"privateKeyData\": \"<redacted>\""));
    let encoded = STANDARD.encode(&file);
    for stream in [&ran.out, &ran.messages] {
        assert!(!stream.contains("PRIVATE KEY"), "{stream}");
        assert!(!stream.contains(&encoded[..40]), "{stream}");
    }
}

#[test]
fn bootstrap_asks_the_passphrase_once_when_it_stores_a_new_key() {
    // Arrange
    let home = vault_home(&[PASS]);
    project_there(&home);
    key_made(&home);
    // Act
    let ran = bootstrap(&home, &["--yes"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.asker.asked().len(), 1);
    let names: Vec<String> = home
        .vault_with(&[PASS])
        .list()
        .unwrap()
        .into_iter()
        .map(|entry| entry.name.as_str().to_owned())
        .collect();
    assert_eq!(names, [NAME]);
}

#[test]
fn bootstrap_creates_nothing_at_google_when_the_vault_cannot_be_unlocked() {
    // Arrange
    let home = vault_home(&["wrong horse"]);
    project_there(&home);
    // Act
    let ran = bootstrap(&home, &["--yes"], true);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(ran.messages.contains("[account] "), "{}", ran.messages);
    assert!(lines(&home).iter().all(|line| !line.starts_with("POST ")));
}

#[test]
fn bootstrap_rescues_the_key_to_a_private_file_when_the_store_fails_after_google_made_it() {
    // Arrange
    let home = home();
    home.system.fail_puts(true);
    project_there(&home);
    let file = key_made(&home);
    // Act
    let ran = bootstrap(&home, &["--yes"], false);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    let error = ran
        .messages
        .lines()
        .find(|line| line.starts_with("[account] "))
        .unwrap_or_else(|| panic!("{}", ran.messages));
    assert!(error.contains("droidless-rescued-"), "{error}");
    assert!(error.contains("droidless secrets import"), "{error}");
    let (_, after) = error.split_once("saved to ").unwrap();
    let (path, _) = after.split_once(" — ").unwrap();
    assert_eq!(
        droidless_core::fs::read(&PathBuf::from(path)).unwrap(),
        file.as_bytes()
    );
    for stream in [&ran.out, &ran.messages] {
        assert!(!stream.contains("PRIVATE KEY"), "{stream}");
    }
}

#[test]
fn revoke_deletes_the_key_at_google_when_it_was_stored_by_the_rescue_command() {
    // Arrange
    let home = home();
    home.system.fail_puts(true);
    project_there(&home);
    // Google's file names the key it holds, as the key's own name does.
    let file = service_account_json(EMAIL).replace("\"kid1\"", "\"ab12\"");
    home.transport.then_json(
        200,
        serde_json::json!({
            "name": format!("projects/p1/serviceAccounts/{EMAIL}/keys/ab12"),
            "privateKeyData": STANDARD.encode(&file),
        }),
    );
    let rescued = bootstrap(&home, &["--yes"], false);
    let error = rescued
        .messages
        .lines()
        .find(|line| line.starts_with("[account] "))
        .unwrap_or_else(|| panic!("{}", rescued.messages));
    let (_, command) = error.split_once(" — run droidless ").unwrap();
    let (command, _) = command
        .split_once(" before you log out")
        .unwrap_or((command, ""));
    let (head, kind) = command.split_once(" --kind ").unwrap();
    let (head, file) = head.split_once(" --file ").unwrap();
    let mut import: Vec<&str> = head.split(' ').collect();
    import.extend(["--file", file, "--kind", kind]);
    home.system.fail_puts(false);
    let imported = home.run(&import, false);
    home.transport.then_json(200, serde_json::json!({}));
    let before = home.transport.sent().len();
    // Act
    let ran = home.run(
        &[
            "--developer",
            "123",
            "--yes",
            "auth",
            "service-account",
            "revoke",
        ],
        false,
    );
    // Assert
    assert_eq!(imported.code, 0, "{}", imported.messages);
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let sent = &home.transport.sent()[before..];
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].method.as_str(), "DELETE");
    assert_eq!(
        sent[0].url.as_str(),
        format!("https://iam.googleapis.com/v1/projects/p1/serviceAccounts/{EMAIL}/keys/ab12")
    );
    assert!(stored(&home).is_none());
}

#[test]
fn bootstrap_makes_no_key_when_the_store_already_has_one_for_the_developer() {
    // Arrange
    let home = home();
    let entry = Entry {
        name: EntryName::parse(NAME).unwrap(),
        metadata: Metadata {
            kind: Kind::ServiceAccount,
            developer: Some("123".to_owned()),
            created: 1_700_000_000,
            expires: None,
            fields: BTreeMap::new(),
        },
    };
    home.system
        .put(&entry, &Secret::from("old".to_owned()))
        .unwrap();
    project_there(&home);
    // Act
    let ran = bootstrap(&home, &["--json", "--yes"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(lines(&home).iter().all(|line| !line.contains("/keys")));
    assert_eq!(ran.json()["stored"], serde_json::Value::Null);
    assert_eq!(stored(&home).unwrap().1.expose(), b"old");
}

#[test]
fn bootstrap_prints_what_was_done_and_what_is_left_when_google_refuses_a_step() {
    // Arrange
    let home = home();
    home.transport
        .then_json(404, serde_json::json!({"error": {"status": "NOT_FOUND"}}));
    home.transport
        .then_json(200, serde_json::json!({"done": true}));
    home.transport.then_json(
        403,
        serde_json::json!({"error": {"code": 403, "status": "PERMISSION_DENIED", "message": "no"}}),
    );
    // Act
    let ran = bootstrap(&home, &["--yes"], false);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    let (_, report) = ran
        .messages
        .split_once("Done:\n")
        .unwrap_or_else(|| panic!("{}", ran.messages));
    let (done, left) = report
        .split_once("Left:\n")
        .unwrap_or_else(|| panic!("{}", ran.messages));
    assert!(done.contains("+ create project p1"), "{done}");
    assert!(!done.contains("service account"), "{done}");
    assert!(
        left.contains(&format!("+ create service account {EMAIL}")),
        "{left}"
    );
    assert!(left.contains("+ enable apis"), "{left}");
    assert!(ran.messages.contains("[account] "), "{}", ran.messages);
    assert!(lines(&home).iter().all(|line| !line.contains("/keys")));
}

#[test]
fn bootstrap_prints_the_two_ci_variables_when_github_is_wanted() {
    // Arrange
    let home = home();
    project_there(&home);
    home.transport
        .then_json(404, serde_json::json!({"error": {"status": "NOT_FOUND"}}));
    home.transport
        .then_json(200, serde_json::json!({"etag": "BwX"}));
    for body in [
        serde_json::json!({"done": true}),
        serde_json::json!({"done": true}),
        serde_json::json!({"etag": "BwX"}),
        serde_json::json!({}),
    ] {
        home.transport.then_json(200, body);
    }
    // Act
    let ran = bootstrap(
        &home,
        &[
            "--github",
            "acme/app",
            "--github-repository-id",
            "123456",
            "--yes",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(ran.out.contains("  + grant acme/app\n"), "{}", ran.out);
    assert!(
        ran.out.contains(
            "DROIDLESS_WIF_PROVIDER=projects/42/locations/global/workloadIdentityPools/droidless/providers/github\n"
        ),
        "{}",
        ran.out
    );
    assert!(
        ran.out
            .contains(&format!("DROIDLESS_WIF_SERVICE_ACCOUNT={EMAIL}\n")),
        "{}",
        ran.out
    );
    assert!(stored(&home).is_none());
}

#[test]
fn bootstrap_says_to_run_where_the_store_opens_when_the_store_is_closed() {
    // Arrange
    let home = home().with_env("DROIDLESS_NO_SECRET_STORE", "1");
    // Act
    let ran = bootstrap(&home, &["--dry-run"], false);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert_eq!(
        ran.messages,
        "[account] the secret store is closed here (DROIDLESS_NO_SECRET_STORE=1) — run it where \
         droidless may open the store, or use droidless cloud bootstrap --github <OWNER/REPO> \
         --github-repository-id <ID>\n"
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn bootstrap_plans_the_federation_when_the_store_is_closed_and_github_is_given() {
    // Arrange
    let home = home().with_env("DROIDLESS_NO_SECRET_STORE", "1");
    project_there(&home);
    home.transport
        .then_json(404, serde_json::json!({"error": {"status": "NOT_FOUND"}}));
    home.transport
        .then_json(200, serde_json::json!({"etag": "BwX"}));
    // Act
    let ran = bootstrap(
        &home,
        &[
            "--dry-run",
            "--github",
            "acme/app",
            "--github-repository-id",
            "123456",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
}

#[test]
fn bootstrap_is_exit_64_when_github_is_given_without_its_repository_id() {
    // Arrange
    let home = home();
    // Act
    let ran = bootstrap(&home, &["--github", "acme/app", "--yes"], false);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn bootstrap_is_exit_64_when_the_repository_id_is_zero() {
    // Arrange
    let home = home();
    // Act
    let ran = bootstrap(
        &home,
        &[
            "--github",
            "acme/app",
            "--github-repository-id",
            "0",
            "--yes",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn bootstrap_is_exit_64_when_the_repository_id_is_given_without_github() {
    // Arrange
    let home = home();
    // Act
    let ran = bootstrap(&home, &["--github-repository-id", "123456", "--yes"], false);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

/// The arguments of `cloud bootstrap --project-id p1` with these two options, as clap would never
/// give them alone.
fn github_args(github: Option<&str>, repository_id: Option<u64>) -> crate::cli::BootstrapArgs {
    crate::cli::BootstrapArgs {
        project_id: String::from("p1"),
        parent: None,
        account_id: String::from("droidless"),
        github: github.map(str::to_owned),
        github_repository_id: repository_id,
        dry: crate::cli::DryRun { dry_run: false },
    }
}

#[test]
fn github_repository_is_a_usage_error_when_one_of_the_two_options_is_missing() {
    // Arrange
    let halves = [
        github_args(Some("acme/app"), None),
        github_args(None, Some(123_456)),
    ];
    // Act
    let refused: Vec<_> = halves
        .iter()
        .map(|args| super::github_repository(args).map_err(|error| error.exit_code()))
        .collect();
    // Assert
    assert_eq!(refused, [Err(64), Err(64)]);
}

#[test]
fn github_repository_is_the_pair_when_both_options_are_given() {
    // Arrange
    let args = github_args(Some("acme/app"), Some(123_456));
    // Act
    let pair = super::github_repository(&args).unwrap();
    // Assert
    assert_eq!(pair, Some((String::from("acme/app"), 123_456)));
}

/// Stores an entry for the developer whose metadata holds `fields`.
fn entry_with(home: &Home, fields: &[(&str, &str)]) {
    let entry = Entry {
        name: EntryName::parse(NAME).unwrap(),
        metadata: Metadata {
            kind: Kind::ServiceAccount,
            developer: Some("123".to_owned()),
            created: 1_700_000_000,
            expires: None,
            fields: fields
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
        },
    };
    home.system
        .put(&entry, &Secret::from("old".to_owned()))
        .unwrap();
}

/// `auth service-account create --json --dry-run` for the developer, on a project that has all.
fn create_dry_run(home: &Home) -> serde_json::Value {
    project_there(home);
    let ran = home.run(
        &[
            "--json",
            "--developer",
            "123",
            "auth",
            "service-account",
            "create",
            "--project-id",
            "p1",
            "--dry-run",
        ],
        false,
    );
    assert_eq!(ran.code, 0, "{}", ran.messages);
    ran.json()
}

#[test]
fn create_json_names_the_key_it_replaces_when_the_store_holds_one() {
    // Arrange
    let home = home();
    entry_with(&home, &[("type", "service_account"), ("keyId", "ab12")]);
    // Act
    let document = create_dry_run(&home);
    // Assert
    assert_eq!(
        document["replaces"],
        serde_json::json!({"keyId": "ab12", "type": "service_account"})
    );
}

#[test]
fn create_json_replaces_is_null_when_the_store_holds_no_entry() {
    // Arrange
    let home = home();
    // Act
    let document = create_dry_run(&home);
    // Assert
    assert!(document.as_object().unwrap().contains_key("replaces"));
    assert_eq!(document["replaces"], serde_json::Value::Null);
}

#[test]
fn create_json_replaces_a_workload_identity_file_when_the_store_holds_one() {
    // Arrange
    let home = home();
    entry_with(&home, &[("type", "external_account")]);
    // Act
    let document = create_dry_run(&home);
    // Assert
    assert_eq!(
        document["replaces"],
        serde_json::json!({"keyId": null, "type": "external_account"})
    );
}

#[test]
fn create_json_replaces_an_entry_naming_nothing_when_the_store_holds_one() {
    // Arrange
    let home = home();
    entry_with(&home, &[]);
    // Act
    let document = create_dry_run(&home);
    // Assert
    assert_eq!(
        document["replaces"],
        serde_json::json!({"keyId": null, "type": null})
    );
}

const PACKAGE: &str = "com.example.app";
const CONSOLE_APP: &str = "2222222222222222222";

/// A Play Console session whose developer `123` lists the app, and whose users read answers
/// without the service account, then with it for the app.
fn console_listing_the_app() -> droidless_console::ScriptedConsole {
    let console = droidless_console::ScriptedConsole::new("123");
    console.answer(
        "appSummaries",
        droidless_console::answers::apps("123", &[(CONSOLE_APP, PACKAGE)]),
    );
    console.answer("/users", serde_json::json!({}));
    console.answer(
        "/users",
        serde_json::json!({"1": [{"1": EMAIL, "6": [{"1": {"1": CONSOLE_APP}, "2": [4]}]}]}),
    );
    console
}

#[test]
fn bootstrap_invites_the_service_account_through_play_console_when_a_session_is_held() {
    // Arrange
    let console = console_listing_the_app();
    let home = home().with_console(console.clone());
    project_there(&home);
    key_made(&home);
    // Act
    let ran = bootstrap(&home, &["--yes", "--app", PACKAGE, "--json"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        console
            .actions()
            .contains(&droidless_console::ConsoleAction::Enter(
                "invite email field",
                EMAIL.to_owned()
            )),
        "{:?}",
        console.actions()
    );
    let json = ran.json();
    let left = json["left"].as_array().unwrap();
    assert!(
        left.iter().all(|step| step["action"] != "manual"),
        "{left:?}"
    );
    let done = json["done"].as_array().unwrap();
    assert_eq!(done.last().unwrap()["action"], "invite");
    assert_eq!(
        done.last().unwrap()["subject"],
        format!("{EMAIL} to {PACKAGE}")
    );
}

#[test]
fn bootstrap_says_the_invitation_was_sent_when_a_session_is_held() {
    // Arrange
    let home = home().with_console(console_listing_the_app());
    project_there(&home);
    key_made(&home);
    // Act
    let ran = bootstrap(&home, &["--yes", "--app", PACKAGE], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out.contains(&format!(
            "+ invite {EMAIL} to {PACKAGE} (through Play Console)"
        )),
        "{}",
        ran.out
    );
    assert!(!ran.out.contains("[web, by hand]"), "{}", ran.out);
}

#[test]
fn bootstrap_keeps_the_invitation_by_hand_when_no_app_is_known() {
    // Arrange
    let console = console_listing_the_app();
    let home = home().with_console(console.clone());
    project_there(&home);
    key_made(&home);
    // Act
    let ran = bootstrap(&home, &["--yes"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out
            .contains(&format!("! invite {EMAIL} to Play [web, by hand]\n")),
        "{}",
        ran.out
    );
    assert!(console.actions().is_empty(), "{:?}", console.actions());
    assert!(ran.messages.contains("--app"), "{}", ran.messages);
}

#[test]
fn bootstrap_opens_no_console_when_it_is_a_dry_run() {
    // Arrange
    let console = console_listing_the_app();
    let home = home().with_console(console.clone());
    project_there(&home);
    // Act
    let ran = bootstrap(&home, &["--dry-run", "--app", PACKAGE], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(console.actions().is_empty(), "{:?}", console.actions());
    assert!(ran.out.contains("through Play Console"), "{}", ran.out);
}

#[test]
fn bootstrap_reports_what_it_did_when_the_invitation_fails() {
    // Arrange
    let console = droidless_console::ScriptedConsole::new("123");
    console.answer(
        "appSummaries",
        droidless_console::answers::apps("123", &[(CONSOLE_APP, PACKAGE)]),
    );
    console.answer("/users", serde_json::json!({}));
    console.dialog_after_save();
    let home = home().with_console(console);
    project_there(&home);
    key_made(&home);
    // Act
    let ran = bootstrap(&home, &["--yes", "--app", PACKAGE], false);
    // Assert
    assert_eq!(ran.code, 25, "{}", ran.messages);
    assert!(
        ran.messages
            .contains(&format!("Stored the new key as {NAME}.")),
        "{}",
        ran.messages
    );
    assert!(stored(&home).is_some());
}

/// A home whose store already holds the developer's key: the Cloud plan has nothing to change.
fn keyed_home() -> Home {
    let home = home();
    let entry = Entry {
        name: EntryName::parse(NAME).unwrap(),
        metadata: Metadata {
            kind: Kind::ServiceAccount,
            developer: Some("123".to_owned()),
            created: 1_700_000_000,
            expires: None,
            fields: BTreeMap::new(),
        },
    };
    home.system
        .put(&entry, &Secret::from("old".to_owned()))
        .unwrap();
    home
}

#[test]
fn bootstrap_asks_about_the_play_invitation_when_the_cloud_plan_has_no_changes() {
    // Arrange
    let console = console_listing_the_app();
    let home = keyed_home().with_console(console.clone());
    project_there(&home);
    // Act
    let args = [
        "--developer",
        "123",
        "cloud",
        "bootstrap",
        "--project-id",
        "p1",
        "--app",
        PACKAGE,
    ];
    let ran = home.run_typing(&args, true, "y\n");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "Invite {EMAIL} to {PACKAGE} through Play Console, granting it app permissions?"
        )),
        "{}",
        ran.messages
    );
    assert!(
        console
            .actions()
            .contains(&droidless_console::ConsoleAction::Press("Invite button")),
        "{:?}",
        console.actions()
    );
}

#[test]
fn bootstrap_is_exit_23_before_the_play_invitation_when_no_input_is_set_without_yes() {
    // Arrange
    let console = console_listing_the_app();
    let home = keyed_home().with_console(console.clone());
    project_there(&home);
    // Act
    let ran = bootstrap(&home, &["--no-input", "--app", PACKAGE], true);
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(console.actions().is_empty(), "{:?}", console.actions());
}

#[test]
fn bootstrap_names_the_play_invitation_in_its_question_when_the_cloud_plan_has_changes() {
    // Arrange
    let home = home().with_console(console_listing_the_app());
    project_there(&home);
    key_made(&home);
    // Act
    let args = [
        "--developer",
        "123",
        "cloud",
        "bootstrap",
        "--project-id",
        "p1",
        "--app",
        PACKAGE,
    ];
    let ran = home.run_typing(&args, true, "y\n");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "Make these changes in the Google Cloud project p1, then invite {EMAIL} to {PACKAGE} through Play Console, granting it app permissions?"
        )),
        "{}",
        ran.messages
    );
}

#[test]
fn bootstrap_leaves_the_invitation_by_hand_when_the_account_is_listed_without_the_app() {
    // Arrange
    let console = droidless_console::ScriptedConsole::new("123");
    console.answer(
        "appSummaries",
        droidless_console::answers::apps("123", &[(CONSOLE_APP, PACKAGE)]),
    );
    console.answer(
        "/users",
        serde_json::json!({"1": [{"1": EMAIL, "6": [{"1": {"1": "3333333333333333333"}, "2": [4]}]}]}),
    );
    let home = keyed_home().with_console(console.clone());
    project_there(&home);
    // Act
    let ran = bootstrap(&home, &["--yes", "--app", PACKAGE], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out
            .contains(&format!("! invite {EMAIL} to Play [web, by hand]\n")),
        "{}",
        ran.out
    );
    assert!(
        ran.messages
            .contains(&format!("is listed without permissions for {PACKAGE}")),
        "{}",
        ran.messages
    );
    assert!(
        !console
            .actions()
            .iter()
            .any(|action| matches!(action, droidless_console::ConsoleAction::Open(_))),
        "{:?}",
        console.actions()
    );
}
