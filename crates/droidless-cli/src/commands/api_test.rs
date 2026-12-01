use droidless_http::Body;
use droidless_testkit::service_account_json;
use serde_json::json;

use crate::home::{Home, Ran};

const EDITS: &str = "/androidpublisher/v3/applications/com.example/edits";

fn home() -> Home {
    let home = Home::new(&[]).with_env(
        "DROIDLESS_SERVICE_ACCOUNT",
        &service_account_json("bot@p1.iam.gserviceaccount.com"),
    );
    home.transport
        .then_json(200, json!({"access_token": "ya29.abc", "expires_in": 3600}));
    home
}

fn run(home: &Home, args: &[&str]) -> Ran {
    home.run(args, false)
}

fn bytes(home: &Home, index: usize) -> Vec<u8> {
    match &home.transport.sent()[index].body {
        Body::Json(value) => value.to_string().into_bytes(),
        other => panic!("not a JSON body: {other:?}"),
    }
}

#[test]
fn api_sends_nothing_when_the_host_is_foreign() {
    // Arrange
    let home = home();
    // Act
    let ran = run(
        &home,
        &["api", "GET", "https://example.com/androidpublisher/"],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
    assert!(ran.out.is_empty());
}

#[test]
fn api_prints_the_answer_with_sorted_keys_when_google_answers_json() {
    // Arrange
    let home = home();
    home.transport.then(droidless_http::Response {
        status: 200,
        headers: Vec::new(),
        body: br#"{"b":1,"a":2}"#.to_vec(),
    });
    // Act
    let ran = run(&home, &["api", "get", &format!("{EDITS}/1")]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "{\n  \"a\": 2,\n  \"b\": 1\n}\n");
    let sent = home.transport.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1].url.host(), "androidpublisher.googleapis.com");
    assert_eq!(sent[1].url.path(), format!("{EDITS}/1"));
}

#[test]
fn api_sends_the_file_as_the_json_body_when_input_is_given() {
    // Arrange
    let home = home();
    home.transport.then_json(200, json!({"id": "2"}));
    let file = home.file("body.json", r#"{"track":"internal"}"#);
    // Act
    let ran = run(
        &home,
        &["api", "POST", EDITS, "--input", &file.display().to_string()],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(bytes(&home, 1), br#"{"track":"internal"}"#);
    assert_eq!(ran.json()["id"], "2");
}

#[test]
fn api_reads_the_body_from_its_input_when_input_is_a_dash() {
    // Arrange
    let home = home();
    home.transport.then_json(200, json!({}));
    // Act
    let ran = home.run_typing(&["api", "PUT", EDITS, "--input", "-"], false, r#"{"x":2}"#);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(bytes(&home, 1), br#"{"x":2}"#);
    assert_eq!(ran.out, "{}\n");
}

#[test]
fn api_is_a_usage_error_when_the_input_is_not_json() {
    // Arrange
    let home = home();
    let file = home.file("body.txt", "not json");
    let path = file.display().to_string();
    // Act
    let ran = run(&home, &["api", "POST", EDITS, "--input", &path]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .starts_with(&format!("[usage] {path} is not JSON")),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn api_prints_every_page_in_one_array_when_paginating() {
    // Arrange
    let home = home();
    home.transport
        .then_json(200, json!({"items": [1], "nextPageToken": "n2"}));
    home.transport.then_json(200, json!({"items": [2]}));
    // Act
    let ran = run(&home, &["api", "GET", EDITS, "--paginate"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let documents = ran.json();
    assert_eq!(documents.as_array().unwrap().len(), 2);
    assert_eq!(documents[0]["items"], json!([1]));
    assert_eq!(documents[1]["items"], json!([2]));
    assert_eq!(home.transport.sent()[2].url.query(), Some("pageToken=n2"));
}

#[test]
fn api_is_exit_20_with_googles_reason_when_refused() {
    // Arrange
    let home = home();
    home.transport.then_json(
        404,
        json!({"error": {"code": 404, "message": "no such edit", "status": "NOT_FOUND"}}),
    );
    // Act
    let ran = run(&home, &["api", "GET", &format!("{EDITS}/9")]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages
            .starts_with("[account] GET /androidpublisher/v3/"),
        "{}",
        ran.messages
    );
    assert!(ran.messages.contains("no such edit"), "{}", ran.messages);
    assert!(ran.out.is_empty());
}

#[test]
fn api_shows_no_purchase_token_when_googles_message_echoes_it() {
    // Arrange
    let home = home();
    home.transport.then_json(
        400,
        json!({"error": {"code": 400, "message": "token SECRET is invalid", "status": "INVALID_ARGUMENT"}}),
    );
    let target = "/androidpublisher/v3/applications/a/purchases/products/p/tokens/SECRET";
    // Act
    let ran = run(&home, &["--verbose", "api", "GET", target]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(!ran.messages.contains("SECRET"), "{}", ran.messages);
    assert!(!ran.out.contains("SECRET"), "{}", ran.out);
}

#[test]
fn api_sends_nothing_when_a_post_is_a_dry_run() {
    // Arrange
    let home = home();
    // Act
    let ran = run(&home, &["--json", "api", "POST", EDITS, "--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
    assert_eq!(
        ran.json(),
        json!({
            "dryRun": true,
            "method": "POST",
            "url": format!("https://androidpublisher.googleapis.com{EDITS}"),
        })
    );
}

#[test]
fn api_sends_nothing_when_a_get_is_a_dry_run() {
    // Arrange
    let home = home();
    // Act
    let ran = run(&home, &["--json", "api", "GET", EDITS, "--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
    assert_eq!(ran.json()["method"], "GET");
}

#[test]
fn api_is_exit_23_when_a_delete_would_ask_under_no_input() {
    // Arrange
    let home = home();
    // Act
    let ran = home.run(
        &["--no-input", "api", "DELETE", &format!("{EDITS}/1")],
        true,
    );
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(
        ran.messages.contains("Send DELETE /androidpublisher/v3/"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn api_sends_the_delete_when_the_user_says_yes() {
    // Arrange
    let home = home();
    home.transport.then(droidless_http::Response {
        status: 204,
        headers: Vec::new(),
        body: Vec::new(),
    });
    // Act
    let ran = run(&home, &["--yes", "api", "DELETE", &format!("{EDITS}/1")]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "{}\n");
    assert_eq!(home.transport.sent().len(), 2);
}

#[test]
fn api_sends_nothing_when_the_user_declines_a_delete() {
    // Arrange
    let home = home();
    // Act
    let ran = home.run_typing(&["api", "DELETE", &format!("{EDITS}/1")], true, "n\n");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn api_is_a_usage_error_when_the_method_is_unknown_or_paginate_is_not_a_get() {
    // Arrange
    let home = home();
    // Act
    let unknown = run(&home, &["api", "FETCH", EDITS]);
    let paginated = run(&home, &["api", "POST", EDITS, "--paginate"]);
    // Assert
    assert_eq!(unknown.code, 64, "{}", unknown.messages);
    assert_eq!(paginated.code, 64, "{}", paginated.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn api_writes_the_answer_as_it_is_when_it_is_not_json() {
    // Arrange
    let home = home();
    home.transport.then(droidless_http::Response {
        status: 200,
        headers: Vec::new(),
        body: b"plain text\n".to_vec(),
    });
    // Act
    let ran = run(&home, &["api", "GET", EDITS]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "plain text\n");
}

#[test]
fn api_is_an_account_error_when_the_answer_is_not_json_under_json() {
    // Arrange
    let home = home();
    home.transport.then(droidless_http::Response {
        status: 200,
        headers: Vec::new(),
        body: b"plain text\n".to_vec(),
    });
    // Act
    let ran = run(&home, &["--json", "api", "GET", EDITS]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages
            .starts_with("[account] the answer is not JSON — leave out --json"),
        "{}",
        ran.messages
    );
    assert!(ran.out.is_empty());
}

#[test]
fn api_writes_the_bytes_exactly_when_the_answer_is_not_text() {
    // Arrange
    let home = home();
    let raw = vec![0xff, 0x00, 0x89, b'P'];
    home.transport.then(droidless_http::Response {
        status: 200,
        headers: Vec::new(),
        body: raw.clone(),
    });
    // Act
    let ran = run(&home, &["api", "GET", EDITS]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out_bytes, raw);
}

#[test]
fn api_is_a_usage_error_naming_the_entries_when_several_fit_and_no_developer_is_given() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        droidless_secrets::system_adapter(droidless_core::Os::current()).label()
    ));
    home.system_with(&["DROIDLESS_SERVICE_ACCOUNT@1", "DROIDLESS_SERVICE_ACCOUNT@2"]);
    // Act
    let ran = run(&home, &["api", "GET", &format!("{EDITS}/1")]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert_eq!(
        ran.messages,
        "[usage] several entries are named DROIDLESS_SERVICE_ACCOUNT (DROIDLESS_SERVICE_ACCOUNT@1, \
         DROIDLESS_SERVICE_ACCOUNT@2) — pass --developer\n"
    );
    assert!(home.transport.sent().is_empty());
}
