use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{Env, OsRandom, Secret};
use droidless_http::testing::ScriptedTransport;
use droidless_http::{Method, Url, api_error};
use droidless_testkit::{FakeClock, service_account_json};
use tempfile::TempDir;

use super::*;
use crate::service_account::{ServiceAccountKey, ServiceAccountSource};
use crate::user::person;

const SCOPE: &str = "https://www.googleapis.com/auth/androidpublisher";
const EDITS: &str =
    "https://androidpublisher.googleapis.com/androidpublisher/v3/applications/a.b/edits";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";

fn clock() -> Arc<FakeClock> {
    Arc::new(FakeClock::at(
        UNIX_EPOCH + Duration::from_secs(1_796_040_000),
    ))
}

/// A client whose service account trades its assertions at `transport`.
fn client(transport: &Arc<ScriptedTransport>) -> ApiClient {
    let key = ServiceAccountKey::parse(&Secret::from(service_account_json(
        "bot@p1.iam.gserviceaccount.com",
    )))
    .unwrap();
    let source = ServiceAccountSource::new(key, transport.clone(), clock(), Arc::new(OsRandom));
    ApiClient::new(transport.clone(), Box::new(source), clock())
}

fn token(transport: &ScriptedTransport, value: &str) {
    transport.then_json(
        200,
        serde_json::json!({"access_token": value, "expires_in": 3599}),
    );
}

fn get(url: &str) -> Request {
    Request::new(Method::Get, Url::parse(url).unwrap())
}

fn bearer(request: &Request) -> Option<String> {
    request
        .bearer
        .as_ref()
        .map(|token| String::from_utf8(token.expose().to_vec()).unwrap())
}

fn header<'r>(request: &'r Request, name: &str) -> Option<&'r str> {
    request
        .headers
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

#[test]
fn send_gets_one_new_token_and_tries_once_more_when_the_token_is_refused() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    token(&transport, "first");
    transport.then_json(
        401,
        serde_json::json!({"error": {"status": "UNAUTHENTICATED"}}),
    );
    token(&transport, "second");
    transport.then_json(
        401,
        serde_json::json!({"error": {"status": "UNAUTHENTICATED"}}),
    );
    let request = get(EDITS);
    // Act
    let response = client(&transport).send(request.clone(), &[SCOPE]).unwrap();
    // Assert
    let sent = transport.sent();
    assert_eq!(response.status, 401);
    assert_eq!(sent.len(), 4, "one retry, never a loop");
    assert_eq!(sent[0].url.as_str(), TOKEN_URL);
    assert_eq!(bearer(&sent[1]).as_deref(), Some("first"));
    assert_eq!(sent[2].url.as_str(), TOKEN_URL);
    assert_eq!(bearer(&sent[3]).as_deref(), Some("second"));
    assert!(
        api_error(&request, &response)
            .to_string()
            .ends_with("the credential was refused; check it with droidless auth status")
    );
}

#[test]
fn send_reuses_the_token_when_two_requests_follow_each_other() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    token(&transport, "only");
    transport.then_json(200, serde_json::json!({}));
    transport.then_json(200, serde_json::json!({}));
    let client = client(&transport);
    // Act
    client.send(get(EDITS), &[SCOPE]).unwrap();
    client.send(get(EDITS), &[SCOPE]).unwrap();
    // Assert
    let sent = transport.sent();
    assert_eq!(sent.len(), 3);
    assert_eq!(bearer(&sent[2]).as_deref(), Some("only"));
}

#[test]
fn send_adds_the_quota_project_when_the_source_has_one() {
    // Arrange
    let home = TempDir::new().unwrap();
    let login = home.path().join("login.json");
    std::fs::write(
        &login,
        serde_json::json!({
            "type": "authorized_user",
            "client_id": "id",
            "client_secret": "the-client-secret",
            "refresh_token": "the-refresh-token",
            "quota_project_id": "qp",
        })
        .to_string(),
    )
    .unwrap();
    let env = Env::from_pairs([("GOOGLE_APPLICATION_CREDENTIALS", login.to_str().unwrap())]);
    let transport = Arc::new(ScriptedTransport::new());
    let source = person(&env, transport.clone(), clock(), Arc::new(OsRandom))
        .unwrap()
        .unwrap();
    token(&transport, "user-token");
    transport.then_json(200, serde_json::json!({}));
    let client = ApiClient::new(transport.clone(), source, clock());
    // Act
    client.send(get(EDITS), &[SCOPE]).unwrap();
    // Assert
    let sent = transport.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(header(&sent[0], "x-goog-user-project"), None);
    assert_eq!(header(&sent[1], "x-goog-user-project"), Some("qp"));
}

/// A client whose person's login has the quota project `qp`; `transport` trades its refresh token.
fn quota_client(transport: &Arc<ScriptedTransport>, home: &TempDir) -> ApiClient {
    let login = home.path().join("login.json");
    std::fs::write(
        &login,
        serde_json::json!({
            "type": "authorized_user",
            "client_id": "id",
            "client_secret": "the-client-secret",
            "refresh_token": "the-refresh-token",
            "quota_project_id": "qp",
        })
        .to_string(),
    )
    .unwrap();
    let env = Env::from_pairs([("GOOGLE_APPLICATION_CREDENTIALS", login.to_str().unwrap())]);
    let source = person(&env, transport.clone(), clock(), Arc::new(OsRandom))
        .unwrap()
        .unwrap();
    ApiClient::new(transport.clone(), source, clock())
}

fn bytes(status: u16, body: &[u8]) -> Response {
    Response {
        status,
        headers: Vec::new(),
        body: body.to_vec(),
    }
}

fn refused() -> serde_json::Value {
    serde_json::json!({"error": {"status": "UNAUTHENTICATED"}})
}

#[test]
fn send_adds_the_quota_header_once_when_the_token_is_refused_and_retried() {
    // Arrange
    let home = TempDir::new().unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    token(&transport, "first");
    transport.then_json(401, refused());
    token(&transport, "second");
    transport.then_json(200, serde_json::json!({}));
    let client = quota_client(&transport, &home);
    // Act
    client.send(get(EDITS), &[SCOPE]).unwrap();
    // Assert
    let sent = transport.sent();
    let quota: Vec<_> = sent[3]
        .headers
        .iter()
        .filter(|(name, _)| name == "x-goog-user-project")
        .collect();
    assert_eq!(quota.len(), 1, "{:?}", sent[3]);
    assert_eq!(bearer(&sent[3]).as_deref(), Some("second"));
}

#[test]
fn stream_writes_the_body_to_the_sink_when_google_answers_2xx() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    token(&transport, "only");
    transport.then(bytes(200, b"the-bytes"));
    let mut sink = Vec::new();
    // Act
    let response = client(&transport)
        .stream(get(EDITS), &[SCOPE], &mut sink)
        .unwrap();
    // Assert
    assert_eq!(response.status, 200);
    assert_eq!(sink, b"the-bytes");
    assert_eq!(bearer(&transport.sent()[1]).as_deref(), Some("only"));
}

#[test]
fn stream_gets_one_new_token_and_tries_once_more_when_the_token_is_refused() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    token(&transport, "first");
    transport.then_json(401, refused());
    token(&transport, "second");
    transport.then(bytes(200, b"the-bytes"));
    let mut sink = Vec::new();
    // Act
    let response = client(&transport)
        .stream(get(EDITS), &[SCOPE], &mut sink)
        .unwrap();
    // Assert
    let sent = transport.sent();
    assert_eq!(response.status, 200);
    assert_eq!(sent.len(), 4);
    assert_eq!(bearer(&sent[3]).as_deref(), Some("second"));
    assert_eq!(sink, b"the-bytes", "the refused answer wrote nothing");
}

#[test]
fn stream_sends_nothing_when_the_host_is_githubs() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    token(&transport, "never");
    let mut sink = Vec::new();
    // Act
    let error = client(&transport)
        .stream(
            get("https://run-1.actions.githubusercontent.com/t"),
            &[SCOPE],
            &mut sink,
        )
        .unwrap_err();
    // Assert
    assert!(transport.sent().is_empty(), "no token was made");
    assert!(sink.is_empty());
    assert_eq!(error.exit_code(), 20);
}

#[test]
fn send_sends_nothing_when_the_host_is_githubs() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    token(&transport, "never");
    // Act
    let error = client(&transport)
        .send(
            get("https://run-1.actions.githubusercontent.com/t"),
            &[SCOPE],
        )
        .unwrap_err();
    // Assert
    assert!(transport.sent().is_empty(), "no token was made");
    assert_eq!(error.exit_code(), 20);
    assert!(
        error.to_string().starts_with(
            "[account] droidless sends no Google token to run-1.actions.githubusercontent.com — "
        ),
        "{error}"
    );
}

#[test]
fn exchange_refuses_an_image_host_when_a_token_would_follow() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    token(&transport, "never");
    let mut sink = Vec::new();
    let client = client(&transport);
    // Act
    let sent = client.send(get("https://lh3.googleusercontent.com/abc=s0"), &[SCOPE]);
    let streamed = client.stream(
        get("https://lh3.googleusercontent.com/abc=s0"),
        &[SCOPE],
        &mut sink,
    );
    // Assert
    let error = sent.unwrap_err();
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        error.to_string(),
        "[account] droidless sends no Google token to lh3.googleusercontent.com — report this \
         as a bug"
    );
    assert_eq!(streamed.unwrap_err().exit_code(), 20);
    assert!(
        transport.sent().is_empty(),
        "no token was made, nothing sent"
    );
    assert!(sink.is_empty());
}

#[test]
fn transport_is_the_one_the_client_sends_through_when_asked() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let client = client(&transport);
    transport.then_json(200, serde_json::json!({}));
    // Act
    let answer = client
        .transport()
        .send(&get("https://lh3.googleusercontent.com/abc"));
    // Assert
    assert!(answer.is_ok());
    let sent = transport.sent();
    assert_eq!(sent.len(), 1, "no token was made");
    assert!(sent[0].bearer.is_none());
}

#[test]
fn identity_is_the_sources_when_asked() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    // Act
    let identity = client(&transport).identity();
    // Assert
    assert_eq!(identity.kind, "service-account");
    assert_eq!(identity.identity, "bot@p1.iam.gserviceaccount.com");
}
