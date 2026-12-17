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
    assert!(script.contains(r#"headers: {"Accept-Language": "en"}"#));
    assert!(script.contains(r#""$httpHeaders=" + encodeURIComponent(built.headers)"#));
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

#[test]
fn headers_follow_the_consoles_recipe_when_the_page_builds_them() {
    // Arrange
    let recipe = CONSOLE_HEADERS_JS;
    // Act
    let names: Vec<&str> = [
        "Content-Type:application/json+protobuf",
        "X-Goog-AuthUser:",
        "Authorization:SAPISIDHASH ",
        "X-Goog-Api-Key:",
        "X-Play-Console-Session-Id:",
    ]
    .into_iter()
    .filter(|name| !recipe.contains(name))
    .collect();
    // Assert
    assert!(names.is_empty(), "the recipe lacks {names:?}");
    assert!(recipe.contains(r#"meta.initialChunks[itemprop="startupData"]"#));
    assert!(recipe.contains("window.serializedInitialChunks"));
    assert!(recipe.contains(r#"page["8"]"#));
    assert!(recipe.contains(r#"page["27"]"#));
    assert!(recipe.contains(r#"crypto.subtle.digest("SHA-1""#));
    assert!(recipe.contains(r#"ts + " " + cookie.slice(8) + " " + location.origin"#));
    assert!(recipe.contains(r#".join("\r\n")"#));
}

#[test]
fn answer_is_a_console_shape_error_when_the_page_has_no_startup_data() {
    // Arrange
    let rpc = apps("v1/apps", None);
    // Act
    let refused = rpc.answer(&json!({"missing": "startup data"})).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(refused.exit_code(), 25);
    assert_eq!(refused.cause(), "the Console page has no startup data");
    assert_eq!(refused.fix(), Some(CONSOLE_FIX));
}

#[test]
fn answer_is_a_console_shape_error_when_the_page_is_not_under_an_account() {
    // Arrange
    let rpc = apps("v1/apps", None);
    // Act
    let refused = rpc.answer(&json!({"missing": "account"})).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "the page droidless reads from is not under a Console account (/u/N/)"
    );
}

#[test]
fn answer_reports_the_session_gone_when_the_page_holds_no_sign_in() {
    // Arrange
    let rpc = apps("v1/apps", None);
    // Act
    let refused = rpc.answer(&json!({"missing": "sign-in"})).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::WebSession);
    assert_eq!(refused.exit_code(), 24);
    assert_eq!(refused.cause(), "the Console page holds no Google sign-in");
    assert_eq!(refused.fix(), Some("run droidless auth login"));
}

#[test]
fn startup_data_posts_the_app_to_the_page_read_when_given_the_ids() {
    // Arrange
    let page = "appContent/privacyPolicy";
    // Act
    let rpc = Rpc::startup_data(page, "1111111111111111111", "2222222222222222222");
    // Assert
    assert_eq!(
        rpc,
        Rpc {
            host: Host::Apps,
            method: "POST",
            path: "v1/developers/apps/appContent/privacyPolicy:startupData".to_owned(),
            body: Some(json!({"2": {
                "1": {"1": "1111111111111111111"},
                "2": {"1": "2222222222222222222"},
            }})),
        }
    );
}

#[test]
fn startup_data_with_sends_the_given_body_when_the_page_takes_its_own() {
    // Arrange
    let body = json!({"13": {"1": app_ref("1111111111111111111", "2222222222222222222"), "2": 3}});
    // Act
    let rpc = Rpc::startup_data_with("appContent/policyDeclarations", body.clone());
    // Assert
    assert_eq!(
        rpc.path,
        "v1/developers/apps/appContent/policyDeclarations:startupData"
    );
    assert_eq!(rpc.method, "POST");
    assert_eq!(rpc.host, Host::Apps);
    assert_eq!(rpc.body, Some(body));
    assert_eq!(
        app_ref("1111111111111111111", "2222222222222222222"),
        json!({"1": {"1": "1111111111111111111"}, "2": {"1": "2222222222222222222"}})
    );
}
