use droidless_core::Stage;
use serde_json::{Value, json};

use super::*;

fn apps(path: &str, body: Option<Value>) -> Rpc {
    Rpc {
        host: Host::Apps,
        method: "POST",
        path: path.to_owned(),
        body,
    }
}

#[test]
fn url_joins_the_host_and_the_path_when_the_path_starts_with_a_slash() {
    // Arrange
    let rpc = Rpc {
        host: Host::Platform,
        method: "GET",
        path: "/v1/developers/1111111111111111111".to_owned(),
        body: None,
    };
    // Act
    let url = rpc.url(None);
    // Assert
    assert_eq!(
        url,
        "https://playconsoleplatform-pa.clients6.google.com/v1/developers/1111111111111111111"
    );
}

#[test]
fn url_puts_the_given_origin_in_the_host_place_when_one_is_given() {
    // Arrange
    let rpc = apps("v1/apps/2222222222222222222", None);
    // Act
    let url = rpc.url(Some("http://127.0.0.1:4000"));
    // Assert
    assert_eq!(url, "http://127.0.0.1:4000/v1/apps/2222222222222222222");
}

#[test]
fn script_fetches_with_the_page_credentials_and_headers_when_the_call_has_a_body() {
    // Arrange
    let rpc = apps("v1/apps/2222222222222222222:list", Some(json!([1, "a\"b"])));
    // Act
    let script = rpc.script(None);
    // Assert
    assert!(script.contains(READ));
    assert!(script.contains(CONSOLE_HEADERS_JS));
    assert!(script.contains(r#"credentials: "include""#));
    assert!(script.contains(
        r#""https://playconsoleapps-pa.clients6.google.com/v1/apps/2222222222222222222:list""#
    ));
    assert!(script.contains(r#"method: "POST""#));
    assert!(script.contains(r#"body: "[1,\"a\\\"b\"]""#));
}

#[test]
fn script_sends_no_body_when_the_call_has_none() {
    // Arrange
    let rpc = Rpc {
        host: Host::Apps,
        method: "GET",
        path: "v1/apps".to_owned(),
        body: None,
    };
    // Act
    let script = rpc.script(None);
    // Assert
    assert!(script.contains("body: null"));
}

#[test]
fn answer_returns_the_parsed_body_when_the_status_is_2xx() {
    // Arrange
    let rpc = apps("v1/apps", None);
    // Act
    let body = rpc
        .answer(&json!({"status": 204, "body": "[[\"2222222222222222222\"]]"}))
        .unwrap();
    // Assert
    assert_eq!(body, json!([["2222222222222222222"]]));
}

#[test]
fn answer_reports_the_session_gone_when_the_status_is_403() {
    // Arrange
    let rpc = apps("v1/apps", None);
    // Act
    let refused = rpc
        .answer(&json!({"status": 403, "body": "{}"}))
        .unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::WebSession);
    assert_eq!(
        refused.cause(),
        "the Console answered 403 to v1/apps: the session is gone"
    );
    assert_eq!(refused.fix(), Some("run droidless auth login"));
}

#[test]
fn answer_refuses_naming_the_path_when_the_body_is_not_json() {
    // Arrange
    let rpc = apps("v1/apps", None);
    // Act
    let refused = rpc
        .answer(&json!({"status": 200, "body": "<html>"}))
        .unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "the Console's answer to v1/apps is not JSON"
    );
}

#[test]
fn answer_refuses_when_the_script_answers_without_a_status() {
    // Arrange
    let rpc = apps("v1/apps", None);
    // Act
    let refused = rpc.answer(&json!({"body": "[]"})).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "the page answered the read of v1/apps in a shape droidless does not know"
    );
}
