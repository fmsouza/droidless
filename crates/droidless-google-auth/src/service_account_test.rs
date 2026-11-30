use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{OsRandom, Secret, Stage};
use droidless_http::testing::ScriptedTransport;
use droidless_http::{Body, Method};
use droidless_testkit::{FakeClock, service_account_json};
use rsa::PrivateKey;
use rsa::pkcs8::{EncodePrivateKey, LineEnding};

use super::*;
use crate::token::{TOKEN_URL, TokenSource};
use crate::{Rng, assertion};

const EMAIL: &str = "bot@p1.iam.gserviceaccount.com";

fn parse_with(
    change: impl FnOnce(&mut serde_json::Value),
) -> droidless_core::Result<ServiceAccountKey> {
    let mut json: serde_json::Value = serde_json::from_str(&service_account_json(EMAIL)).unwrap();
    change(&mut json);
    ServiceAccountKey::parse(&Secret::from(json.to_string()))
}

fn source(transport: &Arc<ScriptedTransport>, clock: &Arc<FakeClock>) -> ServiceAccountSource {
    let key = parse_with(|_| {}).unwrap();
    ServiceAccountSource::new(key, transport.clone(), clock.clone(), Arc::new(OsRandom))
}

fn clock() -> Arc<FakeClock> {
    Arc::new(FakeClock::at(
        UNIX_EPOCH + Duration::from_secs(1_796_040_000),
    ))
}

#[test]
fn token_is_an_account_error_that_shows_no_assertion_when_google_echoes_the_request() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    transport.then_json(
        400,
        serde_json::json!({
            "error": "invalid_grant",
            "error_description": "Invalid JWT Signature.",
            "echo": "eyJhbGciOi.LEAK",
        }),
    );
    // Act
    let error = source(&transport, &clock()).token(&["s"]).unwrap_err();
    // Assert
    let text = error.to_string();
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        text,
        format!(
            "[account] Google refused the service account {EMAIL} (invalid_grant: Invalid JWT Signature.) — the key was deleted or this machine's clock is wrong; import a new key with droidless auth service-account import"
        )
    );
    assert!(!text.contains("LEAK") && !text.contains("eyJ"));
}

#[test]
fn token_shows_no_part_in_parentheses_when_google_answers_without_the_oauth_shape() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    transport.then_json(503, serde_json::json!({"secret": "LEAK"}));
    // Act
    let error = source(&transport, &clock()).token(&["s"]).unwrap_err();
    // Assert
    let text = error.to_string();
    assert!(text.starts_with(&format!(
        "[account] Google refused the service account {EMAIL}"
    )));
    assert!(!text.contains('(') && !text.contains("LEAK"));
    assert_eq!(text.matches(" — ").count(), 1);
}

#[test]
fn parse_is_a_config_error_when_the_key_names_another_token_endpoint() {
    // Arrange / Act
    let other = parse_with(|json| json["token_uri"] = "https://evil.example/token".into());
    let old = parse_with(|json| {
        json["token_uri"] = "https://accounts.google.com/o/oauth2/token".into();
    });
    // Assert
    let other = other.unwrap_err();
    assert_eq!(other.exit_code(), 10);
    assert_eq!(
        other.to_string(),
        "[config] this key names evil.example as its token endpoint, not Google's — do not use this file"
    );
    let old = old.unwrap_err();
    assert_eq!(old.stage(), Stage::Config);
    assert!(old.to_string().contains("make a new key"));
    assert!(old.to_string().contains("before 2018"));
}

#[test]
fn parse_is_a_config_error_when_the_file_is_not_a_service_account_key() {
    // Arrange
    let rng_source = OsRandom;
    let mut rng = Rng::new(&rng_source);
    let small = PrivateKey::new(&mut rng, 1024).unwrap();
    let small_pem = small.to_pkcs8_pem(LineEnding::LF).unwrap().to_string();
    let almost = PrivateKey::new(&mut rng, 2047).unwrap();
    let almost_pem = almost.to_pkcs8_pem(LineEnding::LF).unwrap().to_string();
    let cases = [
        parse_with(|json| json["private_key"] = almost_pem.into()),
        parse_with(|json| *json = serde_json::json!({})),
        parse_with(|json| json["type"] = "authorized_user".into()),
        parse_with(|json| json["private_key"] = "not a pem".into()),
        parse_with(|json| json["private_key"] = small_pem.into()),
        ServiceAccountKey::parse(&Secret::from(String::from("not json at all"))),
    ];
    // Act / Assert
    for case in cases {
        let error = case.unwrap_err();
        assert_eq!(error.stage(), Stage::Config);
        assert_eq!(error.exit_code(), 10);
        assert!(!error.to_string().contains("not a pem"));
        assert!(!error.to_string().contains("not json at all"));
    }
}

#[test]
fn debug_shows_no_private_key_when_a_key_is_formatted_with_debug() {
    // Arrange
    let key = parse_with(|_| {}).unwrap();
    // Act
    let text = format!("{key:?}");
    // Assert
    assert!(text.contains("<redacted>"));
    assert!(text.contains(EMAIL));
    assert!(!text.contains("PRIVATE KEY"));
    let body: String = droidless_testkit::rsa_key_pem()
        .lines()
        .filter(|line| !line.starts_with("-----"))
        .collect();
    assert!(!text.contains(&body[..40]));
}

#[test]
fn token_posts_the_assertion_to_googles_endpoint_when_asked() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    transport.then_json(
        200,
        serde_json::json!({"access_token": "ya29.abc", "expires_in": 3600, "token_type": "Bearer"}),
    );
    let clock = clock();
    // Act
    let token = source(&transport, &clock).token(&["s1", "s2"]).unwrap();
    // Assert
    assert_eq!(token.token.expose(), b"ya29.abc");
    assert_eq!(token.expires_at, clock.now() + Duration::from_secs(3600));
    let sent = transport.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].method, Method::Post);
    assert_eq!(sent[0].url.as_str(), TOKEN_URL);
    let Body::SecretForm(fields) = &sent[0].body else {
        panic!("the body is not a secret form");
    };
    let names: Vec<&str> = fields.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["grant_type", "assertion"]);
    assert_eq!(
        fields[0].1.expose(),
        b"urn:ietf:params:oauth:grant-type:jwt-bearer"
    );
    let key = parse_with(|_| {}).unwrap();
    let expected = assertion(&key, &["s1", "s2"], clock.now(), &OsRandom).unwrap();
    let parts = |secret: &Secret| String::from_utf8(secret.expose().to_vec()).unwrap();
    let sent_text = parts(&fields[1].1);
    let expected_text = parts(&expected);
    // The signature is the same for the same input; the first two parts are the claims.
    assert_eq!(
        sent_text.rsplit_once('.').unwrap().0,
        expected_text.rsplit_once('.').unwrap().0
    );
}

#[test]
fn identity_names_the_account_and_the_key_when_asked() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    // Act
    let identity = source(&transport, &clock()).identity();
    // Assert
    assert_eq!(identity.kind, "service-account");
    assert_eq!(identity.identity, EMAIL);
    assert_eq!(identity.key_id.as_deref(), Some("kid1"));
}

#[test]
fn token_is_an_account_error_when_the_lifetime_is_too_long_to_add_to_the_time() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    transport.then_json(
        200,
        serde_json::json!({"access_token": "ya29.abc", "expires_in": u64::MAX}),
    );
    // Act
    let error = source(&transport, &clock()).token(&["s"]).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Account);
    assert!(error.to_string().contains("has no access token"));
}
