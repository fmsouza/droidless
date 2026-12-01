use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{Env, OsRandom};
use droidless_http::testing::ScriptedTransport;
use droidless_http::{Body, Method, Request};
use droidless_testkit::FakeClock;
use tempfile::TempDir;

use super::*;

const NOW: u64 = 1_796_040_000;

fn clock() -> Arc<FakeClock> {
    Arc::new(FakeClock::at(UNIX_EPOCH + Duration::from_secs(NOW)))
}

fn find(env: &Env, transport: &Arc<ScriptedTransport>) -> Result<Option<Box<dyn TokenSource>>> {
    person(env, transport.clone(), clock(), Arc::new(OsRandom))
}

fn user_file(dir: &Path, name: &str, client_id: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(
        &path,
        serde_json::json!({
            "type": "authorized_user",
            "client_id": client_id,
            "client_secret": "the-client-secret",
            "refresh_token": "the-refresh-token",
            "account": "me@example.com",
            "quota_project_id": "qp",
        })
        .to_string(),
    )
    .unwrap();
    path
}

fn form(request: &Request) -> Vec<(String, String)> {
    let Body::SecretForm(fields) = &request.body else {
        panic!("not a form: {request:?}");
    };
    fields
        .iter()
        .map(|(name, value)| {
            (
                name.clone(),
                String::from_utf8(value.expose().to_vec()).unwrap(),
            )
        })
        .collect()
}

fn pair(name: &str, value: &str) -> (String, String) {
    (name.to_string(), value.to_string())
}

fn refreshed(transport: &ScriptedTransport) {
    transport.then_json(
        200,
        serde_json::json!({"access_token": "fresh", "expires_in": 3599}),
    );
}

#[test]
fn person_uses_the_access_token_variable_without_a_request_when_it_is_set() {
    // Arrange
    let home = TempDir::new().unwrap();
    user_file(home.path(), "application_default_credentials.json", "id");
    let env = Env::from_pairs([
        ("DROIDLESS_GCLOUD_ACCESS_TOKEN", "ya29.given"),
        ("CLOUDSDK_CONFIG", home.path().to_str().unwrap()),
    ]);
    let transport = Arc::new(ScriptedTransport::new());
    // Act
    let source = find(&env, &transport).unwrap().unwrap();
    let first = source.token(&["a"]).unwrap();
    let second = source.token(&["b", "c"]).unwrap();
    // Assert
    assert!(transport.sent().is_empty());
    assert_eq!(first.token.expose(), b"ya29.given");
    assert_eq!(second.token.expose(), b"ya29.given");
    assert_eq!(
        first.expires_at,
        UNIX_EPOCH + Duration::from_secs(NOW + 300)
    );
    assert_eq!(source.identity().kind, "access-token");
    assert_eq!(source.quota_project(), None);
    assert!(!format!("{source:?}").contains("ya29"));
}

#[test]
fn person_is_none_when_the_access_token_variable_is_empty() {
    // Arrange
    let env = Env::from_pairs([("DROIDLESS_GCLOUD_ACCESS_TOKEN", "")]);
    let transport = Arc::new(ScriptedTransport::new());
    // Act
    let found = find(&env, &transport).unwrap();
    // Assert
    assert!(found.is_none());
}

#[test]
fn person_refreshes_an_authorized_user_file_when_gcloud_wrote_one() {
    // Arrange
    let config = TempDir::new().unwrap();
    user_file(config.path(), "application_default_credentials.json", "cid");
    let env = Env::from_pairs([("CLOUDSDK_CONFIG", config.path().to_str().unwrap())]);
    let transport = Arc::new(ScriptedTransport::new());
    refreshed(&transport);
    // Act
    let source = find(&env, &transport).unwrap().unwrap();
    let got = source.token(&["s"]).unwrap();
    // Assert
    let sent = transport.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].method, Method::Post);
    assert_eq!(sent[0].url.as_str(), TOKEN_URL);
    assert_eq!(
        form(&sent[0]),
        vec![
            pair("grant_type", "refresh_token"),
            pair("client_id", "cid"),
            pair("client_secret", "the-client-secret"),
            pair("refresh_token", "the-refresh-token"),
        ]
    );
    assert_eq!(got.token.expose(), b"fresh");
    assert_eq!(got.expires_at, UNIX_EPOCH + Duration::from_secs(NOW + 3599));
    assert_eq!(source.quota_project(), Some(String::from("qp")));
    let identity = source.identity();
    assert_eq!(identity.kind, "user");
    assert_eq!(identity.identity, "me@example.com");
    assert!(!format!("{source:?}").contains("the-refresh-token"));
}

#[test]
fn person_finds_the_file_under_home_when_nothing_else_names_one() {
    // Arrange
    let home = TempDir::new().unwrap();
    let dir = home.path().join(".config").join("gcloud");
    std::fs::create_dir_all(&dir).unwrap();
    user_file(&dir, "application_default_credentials.json", "from-home");
    let env = Env::for_os(
        droidless_core::Os::Linux,
        [("HOME", home.path().to_str().unwrap())],
    );
    let transport = Arc::new(ScriptedTransport::new());
    refreshed(&transport);
    // Act
    let source = find(&env, &transport).unwrap().unwrap();
    source.token(&["s"]).unwrap();
    // Assert
    assert_eq!(
        form(&transport.sent()[0])[1],
        pair("client_id", "from-home")
    );
}

#[test]
fn person_prefers_the_named_file_when_google_application_credentials_is_set() {
    // Arrange
    let config = TempDir::new().unwrap();
    user_file(
        config.path(),
        "application_default_credentials.json",
        "config",
    );
    let named = TempDir::new().unwrap();
    let path = user_file(named.path(), "mine.json", "named");
    let env = Env::from_pairs([
        ("GOOGLE_APPLICATION_CREDENTIALS", path.to_str().unwrap()),
        ("CLOUDSDK_CONFIG", config.path().to_str().unwrap()),
    ]);
    let transport = Arc::new(ScriptedTransport::new());
    refreshed(&transport);
    // Act
    let source = find(&env, &transport).unwrap().unwrap();
    source.token(&["s"]).unwrap();
    // Assert
    assert_eq!(form(&transport.sent()[0])[1], pair("client_id", "named"));
}

#[test]
fn person_is_none_when_nothing_is_found() {
    // Arrange
    let empty = TempDir::new().unwrap();
    let env = Env::from_pairs([
        ("HOME", empty.path().to_str().unwrap()),
        ("CLOUDSDK_CONFIG", empty.path().to_str().unwrap()),
        (
            "GOOGLE_APPLICATION_CREDENTIALS",
            empty.path().join("gone.json").to_str().unwrap(),
        ),
    ]);
    let transport = Arc::new(ScriptedTransport::new());
    // Act
    let found = find(&env, &transport).unwrap();
    // Assert
    assert!(found.is_none());
    assert!(transport.sent().is_empty());
}

#[test]
fn person_shows_no_refresh_token_when_google_refuses_it() {
    // Arrange
    let config = TempDir::new().unwrap();
    user_file(config.path(), "application_default_credentials.json", "cid");
    let env = Env::from_pairs([("CLOUDSDK_CONFIG", config.path().to_str().unwrap())]);
    let transport = Arc::new(ScriptedTransport::new());
    transport.then_json(
        400,
        serde_json::json!({
            "error": "invalid_grant",
            "error_description": "Token has been expired or revoked.",
            "echo": "the-refresh-token",
        }),
    );
    // Act
    let error = find(&env, &transport)
        .unwrap()
        .unwrap()
        .token(&["s"])
        .unwrap_err();
    // Assert
    let text = error.to_string();
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        text,
        "[account] Google refused your Cloud login (invalid_grant: Token has been expired or revoked.) — run gcloud auth application-default login again"
    );
    assert!(!text.contains("the-refresh-token") && !text.contains("the-client-secret"));
}

#[test]
fn person_is_an_account_error_when_google_answers_without_an_access_token() {
    // Arrange
    let config = TempDir::new().unwrap();
    user_file(config.path(), "application_default_credentials.json", "cid");
    let env = Env::from_pairs([("CLOUDSDK_CONFIG", config.path().to_str().unwrap())]);
    let transport = Arc::new(ScriptedTransport::new());
    transport.then_json(200, serde_json::json!({"expires_in": 3599}));
    // Act
    let error = find(&env, &transport)
        .unwrap()
        .unwrap()
        .token(&["s"])
        .unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(error.to_string().matches(" — ").count(), 1);
}

#[test]
fn person_is_a_config_error_that_names_the_file_when_it_lacks_a_field_or_has_another_type() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    let missing = dir.path().join("missing.json");
    std::fs::write(
        &missing,
        r#"{"type":"authorized_user","client_id":"x","client_secret":"LEAK-secret"}"#,
    )
    .unwrap();
    let other = dir.path().join("other.json");
    std::fs::write(
        &other,
        r#"{"type":"gdch_service_account","private_key":"LEAK-key"}"#,
    )
    .unwrap();
    // Act
    let results = [&missing, &other].map(|path| {
        let env = Env::from_pairs([("GOOGLE_APPLICATION_CREDENTIALS", path.to_str().unwrap())]);
        (path.clone(), find(&env, &transport).unwrap_err())
    });
    // Assert
    for (path, error) in results {
        let text = error.to_string();
        assert_eq!(error.exit_code(), 10);
        assert!(text.starts_with("[config] "));
        assert!(text.contains(path.to_str().unwrap()));
        assert!(!text.contains("LEAK"));
        assert_eq!(text.matches(" — ").count(), 1);
    }
    assert!(transport.sent().is_empty());
}

#[test]
fn person_says_to_run_again_later_when_google_fails_to_refresh_the_login() {
    // Arrange
    let config = TempDir::new().unwrap();
    user_file(config.path(), "application_default_credentials.json", "cid");
    let env = Env::from_pairs([("CLOUDSDK_CONFIG", config.path().to_str().unwrap())]);
    let transport = Arc::new(ScriptedTransport::new());
    transport.then_json(503, serde_json::json!({"error": "internal_failure"}));
    // Act
    let error = find(&env, &transport)
        .unwrap()
        .unwrap()
        .token(&["s"])
        .unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        error.to_string(),
        "[account] Google failed to refresh your Cloud login (503) — run it again later"
    );
}

#[test]
fn person_is_a_config_error_naming_the_field_when_the_login_has_an_empty_one() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    let files = [
        ("client_id", ""),
        ("client_secret", "  "),
        ("refresh_token", ""),
    ]
    .map(|(field, empty)| {
        let mut login = serde_json::json!({
            "type": "authorized_user",
            "client_id": "LEAK-client_id",
            "client_secret": "LEAK-client_secret",
            "refresh_token": "LEAK-refresh_token",
        });
        login[field] = serde_json::Value::from(empty);
        let path = dir.path().join(format!("{field}.json"));
        std::fs::write(&path, login.to_string()).unwrap();
        (path, field)
    });
    // Act
    let results = files.map(|(path, field)| {
        let env = Env::from_pairs([("GOOGLE_APPLICATION_CREDENTIALS", path.to_str().unwrap())]);
        let error = find(&env, &transport).map(|_| ()).unwrap_err();
        (path, field, error)
    });
    // Assert
    for (path, field, error) in results {
        assert_eq!(error.exit_code(), 10);
        assert_eq!(
            error.to_string(),
            format!(
                "[config] {} has an empty {field} — run gcloud auth application-default login again, or point GOOGLE_APPLICATION_CREDENTIALS at a service account or workload identity file",
                path.display()
            )
        );
        assert!(!error.to_string().contains("LEAK"));
    }
    assert!(transport.sent().is_empty());
}
