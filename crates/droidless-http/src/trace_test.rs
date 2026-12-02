use std::time::Duration;

use droidless_core::Secret;
use droidless_testkit::FakeClock;

use super::*;
use crate::testing::ScriptedTransport;
use crate::{Body, Method, Url};

const SECRETS: [&str; 5] = ["K3Y", "B3ARER", "eyJ.ASSERT", "ya29.SECRET", "QkFTRTY0"];

fn url(text: &str) -> Url {
    Url::parse(text).unwrap()
}

/// A traced scripted transport, the lines it wrote and the transport underneath.
fn traced() -> (
    Traced<Arc<ScriptedTransport>>,
    droidless_core::Captured,
    Arc<ScriptedTransport>,
    Arc<FakeClock>,
) {
    let (messages, captured) = Messages::capture();
    let scripted = Arc::new(ScriptedTransport::new());
    let clock = Arc::new(FakeClock::at(std::time::UNIX_EPOCH));
    let traced = Traced::new(Arc::clone(&scripted), Arc::new(messages), clock.clone());
    (traced, captured, scripted, clock)
}

#[test]
fn nothing_secret_is_traced_when_a_token_is_requested_and_answered() {
    // Arrange
    let (traced, captured, scripted, _clock) = traced();
    scripted.then_json(
        200,
        serde_json::json!({
            "access_token": "ya29.SECRET",
            "nested": [{"privateKeyData": "QkFTRTY0"}],
            "name": "projects/p",
        }),
    );
    let request = Request::new(
        Method::Post,
        url("https://oauth2.googleapis.com/token?key=K3Y"),
    )
    .bearer(Secret::from("B3ARER".to_string()))
    .body(Body::SecretForm(vec![(
        "assertion".to_string(),
        Secret::from("eyJ.ASSERT".to_string()),
    )]));
    // Act
    traced.send(&request).unwrap();
    // Assert
    let text = captured.text();
    for secret in SECRETS {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
    assert!(
        text.contains("> POST https://oauth2.googleapis.com/token?key=<redacted>"),
        "{text}"
    );
    assert!(text.contains("\"name\": \"projects/p\""), "{text}");
    assert!(text.contains("<form: assertion>"), "{text}");
}

#[test]
fn a_purchase_token_is_redacted_but_a_page_token_is_not_when_an_api_answer_is_traced() {
    // Arrange
    let (traced, captured, scripted, _clock) = traced();
    scripted.then_json(
        200,
        serde_json::json!({"purchaseToken": "P", "linkedPurchaseToken": "L", "nextPageToken": "N"}),
    );
    let request = Request::new(Method::Get, url("https://iam.googleapis.com/v1/x"));
    // Act
    traced.send(&request).unwrap();
    // Assert
    let text = captured.text();
    assert!(!text.contains("\"P\""), "{text}");
    assert!(!text.contains("\"L\""), "{text}");
    assert!(text.contains("\"N\""), "{text}");
}

#[test]
fn redact_json_redacts_the_value_when_a_key_ends_in_a_secret_word_or_is_value() {
    // Arrange
    let body = br#"{"client_secret":"a","signing-key":"b","passwords":"c","value":"d",
        "tokenUri":"e","pageToken":"f","list":[{"externalTransactionToken":"g"}]}"#;
    // Act
    let text = redact_json(body);
    // Assert
    for hidden in ["\"a\"", "\"b\"", "\"c\"", "\"d\"", "\"g\""] {
        assert!(!text.contains(hidden), "{hidden} in {text}");
    }
    assert!(text.contains("\"e\""), "{text}");
    assert!(text.contains("\"f\""), "{text}");
}

#[test]
fn redact_json_gives_the_length_when_the_body_is_not_json() {
    // Arrange
    let body = b"<html>nope</html>";
    // Act
    let text = redact_json(body);
    // Assert
    assert_eq!(text, "<17 bytes, not JSON>");
}

#[test]
fn redact_json_gives_the_length_when_the_body_is_over_16_kib() {
    // Arrange
    let body = format!("{{\"a\":\"{}\"}}", "x".repeat(16 * 1024));
    // Act
    let text = redact_json(body.as_bytes());
    // Assert
    assert_eq!(text, format!("<{} bytes, too long to show>", body.len()));
}

/// A transport that takes 85 ms to answer with 1234 bytes.
#[derive(Debug)]
struct Slow(Arc<FakeClock>);

impl Transport for Slow {
    fn send(&self, _request: &Request) -> core::result::Result<Response, Failure> {
        self.0.advance(Duration::from_millis(85));
        Ok(Response {
            status: 200,
            headers: Vec::new(),
            body: vec![b'x'; 1234],
        })
    }

    fn stream(
        &self,
        request: &Request,
        _sink: &mut dyn Write,
    ) -> core::result::Result<Response, Failure> {
        self.send(request)
    }
}

#[test]
fn the_response_line_has_status_size_and_time_when_a_request_is_answered() {
    // Arrange
    let (messages, captured) = Messages::capture();
    let clock = Arc::new(FakeClock::at(std::time::UNIX_EPOCH));
    let traced = Traced::new(Slow(clock.clone()), Arc::new(messages), clock);
    let request = Request::new(Method::Get, url("https://iam.googleapis.com/v1/x"));
    // Act
    traced.send(&request).unwrap();
    // Assert
    let text = captured.text();
    assert!(
        text.contains("> GET https://iam.googleapis.com/v1/x\n"),
        "{text}"
    );
    assert!(text.contains("< 200 1234 bytes 85 ms\n"), "{text}");
}

#[test]
fn a_failed_send_is_traced_without_the_request_body_when_the_transport_errors() {
    // Arrange
    let (traced, captured, scripted, _clock) = traced();
    scripted.then_failure(Failure::Network(
        droidless_core::Error::new(droidless_core::Stage::Account, "the connection dropped")
            .with_fix("try again"),
    ));
    let request = Request::new(Method::Post, url("https://iam.googleapis.com/v1/x"))
        .body(Body::Json(serde_json::json!({"note": "BODYTEXT"})));
    // Act
    let result = traced.send(&request);
    // Assert
    let text = captured.text();
    assert!(result.is_err());
    assert!(text.contains("< failed: "), "{text}");
    assert!(text.contains("the connection dropped"), "{text}");
    assert!(!text.contains("BODYTEXT"), "{text}");
}

#[test]
fn headers_are_traced_but_not_the_value_of_a_credential_header_when_a_request_is_sent() {
    // Arrange
    let (traced, captured, scripted, _clock) = traced();
    scripted.then(Response {
        status: 200,
        headers: vec![
            ("Set-Cookie".to_string(), "SESSION=C00KIE".to_string()),
            ("Content-Type".to_string(), "text/plain".to_string()),
        ],
        body: Vec::new(),
    });
    let request = Request::new(Method::Get, url("https://iam.googleapis.com/v1/x"))
        .header("Authorization", "Bearer H3ADER")
        .header("Cookie", "SESSION=C00KIE")
        .header("Accept", "application/json");
    // Act
    traced.send(&request).unwrap();
    // Assert
    let text = captured.text();
    for secret in ["H3ADER", "C00KIE"] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
    assert!(text.contains("Accept: application/json"), "{text}");
    assert!(text.contains("Content-Type: text/plain"), "{text}");
}

#[test]
fn a_streamed_body_is_counted_but_not_shown_when_a_download_is_traced() {
    // Arrange
    let (traced, captured, scripted, _clock) = traced();
    scripted.then(Response {
        status: 200,
        headers: Vec::new(),
        body: b"DOWNLOADED".to_vec(),
    });
    let request = Request::new(Method::Get, url("https://iam.googleapis.com/v1/x"));
    let mut sink = Vec::new();
    // Act
    traced.stream(&request, &mut sink).unwrap();
    // Assert
    let text = captured.text();
    assert_eq!(sink, b"DOWNLOADED");
    assert!(text.contains("< 200 10 bytes "), "{text}");
    assert!(!text.contains("DOWNLOADED"), "{text}");
}

#[test]
fn the_secret_words_match_when_the_secret_fields_rule_is_read() {
    // Arrange
    let rule = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../lanekeep/rules/secret-fields.rule.ts"
    ))
    .unwrap();
    let start = rule.find("(?:^|_)(?:").unwrap() + "(?:^|_)(?:".len();
    let end = start + rule[start..].find(")s?$").unwrap();
    let mut from_rule: Vec<String> = rule[start..end]
        .split('|')
        .map(|word| word.replace('_', ""))
        .collect();
    from_rule.sort();
    from_rule.dedup();
    // Act
    let mut ours: Vec<String> = SECRET_WORDS.iter().map(ToString::to_string).collect();
    ours.sort();
    // Assert
    assert_eq!(ours, from_rule);
}

#[test]
fn the_public_names_match_when_the_secret_fields_rule_is_read() {
    // Arrange
    let rule = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../lanekeep/rules/secret-fields.rule.ts"
    ))
    .unwrap();
    let start = rule.find("PUBLIC_NAMES = new Set([").unwrap() + "PUBLIC_NAMES = new Set([".len();
    let end = start + rule[start..].find("])").unwrap();
    let mut from_rule: Vec<String> = rule[start..end]
        .split(',')
        .map(|name| name.trim().trim_matches('\'').replace('_', ""))
        .collect();
    from_rule.sort();
    // Act
    let mut ours: Vec<String> = PUBLIC_NAMES.iter().map(ToString::to_string).collect();
    ours.sort();
    // Assert
    assert_eq!(ours, from_rule);
}

#[test]
fn a_header_value_is_redacted_unless_it_is_allowed_when_headers_are_traced() {
    // Arrange
    let (traced, captured, scripted, _clock) = traced();
    scripted.then(Response {
        status: 200,
        headers: vec![
            (
                "Location".to_string(),
                "https://up.googleapis.com/u?token=L0CATION".to_string(),
            ),
            ("Retry-After".to_string(), "7".to_string()),
        ],
        body: Vec::new(),
    });
    let request = Request::new(Method::Get, url("https://iam.googleapis.com/v1/x"))
        .header("Proxy-Authorization", "Basic PR0XY")
        .header("User-Agent", "droidless");
    // Act
    traced.send(&request).unwrap();
    // Assert
    let text = captured.text();
    for secret in ["L0CATION", "PR0XY"] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
    assert!(text.contains("Location: <redacted>"), "{text}");
    assert!(text.contains("Proxy-Authorization: <redacted>"), "{text}");
    assert!(text.contains("Retry-After: 7"), "{text}");
    assert!(text.contains("User-Agent: droidless"), "{text}");
}

#[test]
fn a_path_token_is_redacted_when_the_url_names_a_purchase_token() {
    // Arrange
    let (traced, captured, scripted, _clock) = traced();
    scripted.then_json(200, serde_json::json!({}));
    let request = Request::new(
        Method::Get,
        url("https://androidpublisher.googleapis.com/p/purchases/products/app/tokens/PT0KEN?a=1"),
    );
    // Act
    traced.send(&request).unwrap();
    // Assert
    let text = captured.text();
    assert!(!text.contains("PT0KEN"), "{text}");
    assert!(
        text.contains("/purchases/products/app/tokens/<redacted>?a=1"),
        "{text}"
    );
}

#[test]
fn a_path_token_is_redacted_when_googles_answer_echoes_it() {
    // Arrange
    let (traced, captured, scripted, _clock) = traced();
    scripted.then_json(
        400,
        serde_json::json!({"error": {"message": "token PT0KEN is invalid"}}),
    );
    let request = Request::new(
        Method::Get,
        url("https://androidpublisher.googleapis.com/p/purchases/products/app/tokens/PT0KEN"),
    );
    // Act
    traced.send(&request).unwrap();
    // Assert
    let text = captured.text();
    assert!(!text.contains("PT0KEN"), "{text}");
    assert!(text.contains("token <redacted> is invalid"), "{text}");
}

#[test]
fn a_path_token_is_redacted_when_the_path_ends_in_a_verb_and_the_answer_echoes_it() {
    // Arrange
    let (traced, captured, scripted, _clock) = traced();
    scripted.then_json(
        400,
        serde_json::json!({"error": {"message": "token PT0KEN is invalid"}}),
    );
    let request = Request::new(
        Method::Post,
        url(
            "https://androidpublisher.googleapis.com/p/purchases/products/app/tokens/PT0KEN:acknowledge",
        ),
    );
    // Act
    traced.send(&request).unwrap();
    // Assert
    let text = captured.text();
    assert!(!text.contains("PT0KEN"), "{text}");
    assert!(text.contains("tokens/<redacted>:acknowledge"), "{text}");
}

#[test]
fn upload_id_is_hidden_when_an_upload_url_is_traced() {
    // Arrange
    let (traced, captured, scripted, _clock) = traced();
    scripted.then_json(200, serde_json::json!({}));
    let target = url(
        "https://androidpublisher.googleapis.com/upload/androidpublisher/v3/x?uploadType=resumable&upload_id=UPL0AD",
    );
    let request = Request::new(Method::Put, target.clone());
    // Act
    traced.send(&request).unwrap();
    // Assert
    let text = captured.text();
    let expected = "https://androidpublisher.googleapis.com/upload/androidpublisher/v3/x?uploadType=resumable&upload_id=<redacted>";
    assert!(text.contains(&format!("> PUT {expected}")), "{text}");
    assert!(!text.contains("UPL0AD"), "{text}");
    assert_eq!(shown_url(&target), expected);
}

#[test]
fn is_secret_field_matches_the_lanekeep_vocabulary_when_asked() {
    // Arrange
    let secret = ["purchaseToken", "client_secret", "api-key"];
    let public = [
        "pageToken",
        "nextPageToken",
        "previousPageToken",
        "value",
        "tokenPagination",
        "packageName",
    ];
    // Act
    let found: Vec<bool> = secret
        .iter()
        .chain(&public)
        .map(|n| is_secret_field(n))
        .collect();
    // Assert
    let mut expected = vec![true; secret.len()];
    expected.extend(vec![false; public.len()]);
    assert_eq!(found, expected);
}

#[test]
fn hide_path_secrets_hides_only_whole_occurrences_when_the_token_is_short() {
    // Arrange
    let one = "/androidpublisher/v3/applications/a/purchases/products/p/tokens/1:acknowledge";
    let long = "/androidpublisher/v3/applications/a/purchases/products/p/tokens/PT0KEN";
    // Act
    let short = hide_path_secrets(
        "token 1 is not in app 12 or v1 (tokens/1:acknowledge).",
        one,
    );
    let ended = hide_path_secrets("token PT0KEN.", long);
    // Assert
    assert_eq!(
        short,
        "token <redacted> is not in app 12 or v1 (tokens/<redacted>:acknowledge)."
    );
    assert_eq!(ended, "token <redacted>.");
}

#[test]
fn redact_where_keeps_a_value_key_when_only_secret_fields_are_named() {
    // Arrange
    let mut value = serde_json::json!({"value": "5", "purchaseToken": "T"});
    // Act
    redact_where(&mut value, is_secret_field);
    // Assert
    assert_eq!(
        value,
        serde_json::json!({"value": "5", "purchaseToken": "<redacted>"})
    );
}
