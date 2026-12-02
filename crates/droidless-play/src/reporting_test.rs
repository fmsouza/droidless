use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use droidless_core::{OsRandom, Secret};
use droidless_google_auth::{ApiClient, ServiceAccountKey, ServiceAccountSource};
use droidless_http::testing::ScriptedTransport;
use droidless_http::{Body, Request};
use droidless_testkit::{FakeClock, RecordingSleeper, service_account_json};
use serde_json::json;

use super::*;
use crate::client::PAGE_LIMIT;

fn clock() -> Arc<FakeClock> {
    Arc::new(FakeClock::at(
        UNIX_EPOCH + Duration::from_secs(1_796_040_000),
    ))
}

/// A `Play` whose service account trades its assertion at `transport`, which answers the token
/// first.
fn play(transport: &Arc<ScriptedTransport>) -> Play {
    let key = ServiceAccountKey::parse(&Secret::from(service_account_json(
        "bot@p1.iam.gserviceaccount.com",
    )))
    .unwrap();
    let source = ServiceAccountSource::new(key, transport.clone(), clock(), Arc::new(OsRandom));
    transport.then_json(200, json!({"access_token": "ya29.abc", "expires_in": 3599}));
    Play::new(
        ApiClient::new(transport.clone(), Box::new(source), clock()),
        Arc::new(RecordingSleeper::new()),
    )
}

/// The `scope` claim of a token request's assertion.
fn scope(request: &Request) -> String {
    let Body::SecretForm(fields) = &request.body else {
        panic!("not a token request: {request:?}");
    };
    let (_, assertion) = fields.iter().find(|(name, _)| name == "assertion").unwrap();
    let text = String::from_utf8(assertion.expose().to_vec()).unwrap();
    let claims = text.split('.').nth(1).unwrap();
    let claims: serde_json::Value =
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(claims).unwrap()).unwrap();
    claims["scope"].as_str().unwrap().to_owned()
}

#[test]
fn search_apps_follows_pages_on_the_reporting_host_when_asked() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    transport.then_json(
        200,
        json!({
            "apps": [{"name": "apps/com.example.a", "packageName": "com.example.a", "displayName": "A"}],
            "nextPageToken": "n2",
        }),
    );
    transport.then_json(200, json!({"apps": [{"packageName": "com.example.b"}]}));
    // Act
    let apps = play.search_apps(PAGE_LIMIT).unwrap();
    // Assert
    let found: Vec<(&str, Option<&str>)> = apps
        .iter()
        .map(|app| (app.package_name.as_str(), app.display_name.as_deref()))
        .collect();
    assert_eq!(
        found,
        [("com.example.a", Some("A")), ("com.example.b", None)]
    );
    let sent = transport.sent();
    assert_eq!(sent.len(), 3);
    assert_eq!(
        scope(&sent[0]),
        "https://www.googleapis.com/auth/playdeveloperreporting"
    );
    for request in &sent[1..] {
        assert_eq!(request.url.host(), "playdeveloperreporting.googleapis.com");
        assert_eq!(request.url.path(), "/v1beta1/apps:search");
    }
    assert_eq!(sent[1].url.query(), Some("pageSize=1000"));
    assert_eq!(sent[2].url.query(), Some("pageSize=1000&pageToken=n2"));
}

#[test]
fn search_apps_is_empty_when_the_account_has_no_apps() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    transport.then_json(200, json!({}));
    // Act
    let apps = play.search_apps(PAGE_LIMIT).unwrap();
    // Assert
    assert!(apps.is_empty());
}

#[test]
fn search_apps_is_a_shape_error_when_an_app_has_no_package_name() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    transport.then_json(200, json!({"apps": [{"displayName": "A"}]}));
    // Act
    let error = play.search_apps(PAGE_LIMIT).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert!(
        error.to_string().starts_with(
            "[account] GET /v1beta1/apps:search answered in a shape droidless does not know"
        ),
        "{error}"
    );
}

#[test]
fn search_apps_sends_the_generated_search_when_listing() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    transport.then_json(200, json!({"apps": [{"packageName": "com.example.a"}]}));
    let generated = crate::generated::reporting::apps::search(
        &crate::generated::reporting::apps::SearchParams {
            page_size: Some(1000),
            page_token: None,
        },
    )
    .unwrap();
    // Act
    let apps = play.search_apps(PAGE_LIMIT).unwrap();
    // Assert
    assert_eq!(apps.len(), 1);
    let sent = transport.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(
        scope(&sent[0]),
        "https://www.googleapis.com/auth/playdeveloperreporting"
    );
    assert_eq!(sent[1].method, droidless_http::Method::Get);
    assert_eq!(sent[1].url.as_str(), generated.request.url.as_str());
    assert_eq!(
        sent[1].url.as_str(),
        "https://playdeveloperreporting.googleapis.com/v1beta1/apps:search?pageSize=1000"
    );
    assert_eq!(generated.api.scope(), scope(&sent[0]));
}
