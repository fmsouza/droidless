use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use droidless_core::{OsRandom, Secret, fs};
use droidless_google_auth::{ServiceAccountKey, ServiceAccountSource};
use droidless_http::testing::ScriptedTransport;
use droidless_http::{Body, Method, Response};
use droidless_testkit::{FakeClock, RecordingSleeper, SequenceRandom, service_account_json};
use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::call::Empty;
use crate::generated::{applications, edits, generatedapks};
use crate::types::Bundle;

const BUNDLES: &str = "androidpublisher/v3/applications/com.example.app/edits/e1/bundles";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
/// The SHA-256 of `hello`.
const HELLO: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";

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

fn bundle_call() -> Call<Bundle> {
    Call::new(Method::Get, BUNDLES, Some("Bundle")).unwrap()
}

fn raw(status: u16, body: &[u8]) -> Response {
    Response {
        status,
        headers: Vec::new(),
        body: body.to_vec(),
    }
}

fn names(dir: &TempDir) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn call_returns_the_typed_answer_when_google_answers_2xx() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    transport.then_json(200, json!({"versionCode": 12}));
    // Act
    let bundle = play.call(bundle_call()).unwrap();
    // Assert
    assert_eq!(bundle.version_code, Some(12));
    let sent = transport.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].url.as_str(), TOKEN_URL);
    assert_eq!(sent[1].url.path(), format!("/{BUNDLES}"));
}

#[test]
fn call_is_googles_error_when_google_refuses() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    transport.then_json(404, json!({"error": {"status": "NOT_FOUND"}}));
    // Act
    let error = play.call(bundle_call()).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert!(
        error
            .to_string()
            .starts_with(&format!("[account] GET /{BUNDLES} answered 404 NOT_FOUND")),
        "{error}"
    );
}

#[test]
fn call_is_a_shape_error_without_the_value_when_a_field_has_the_wrong_type() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    transport.then_json(200, json!({"versionCode": "s3cr3t"}));
    // Act
    let error = play.call(bundle_call()).unwrap_err();
    // Assert
    let text = error.to_string();
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        text,
        format!(
            "[account] GET /{BUNDLES} answered in a shape droidless does not know (line 1, column \
             23) — run droidless live-check, and report it"
        )
    );
    assert!(!text.contains("s3cr3t"), "{text}");
}

#[test]
fn call_accepts_an_empty_body_when_the_method_answers_nothing() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    transport.then(raw(204, b""));
    transport.then(raw(200, b" \n"));
    let call = || Call::<Empty>::new(Method::Delete, BUNDLES, None).unwrap();
    // Act
    let empty = play.call(call());
    let blank = play.call_value(call());
    // Assert
    assert!(empty.is_ok(), "{empty:?}");
    assert_eq!(blank.unwrap(), json!({}));
}

#[test]
fn call_value_is_the_answer_as_google_sent_it_when_it_has_fields_the_pin_does_not_list() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    transport.then_json(200, json!({"versionCode": 12, "newField": true}));
    // Act
    let value = play.call_value(bundle_call()).unwrap();
    // Assert
    assert_eq!(value, json!({"versionCode": 12, "newField": true}));
}

#[test]
fn all_follows_every_page_when_the_call_is_paged() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    transport.then_json(
        200,
        json!({"deviceTierConfigs": [{"deviceTierConfigId": "1"}], "nextPageToken": "p2"}),
    );
    transport.then_json(
        200,
        json!({"deviceTierConfigs": [{"deviceTierConfigId": "2"}]}),
    );
    let call = applications::device_tier_configs::list(
        "com.example.app",
        &applications::device_tier_configs::ListParams::default(),
    )
    .unwrap();
    // Act
    let pages = play.all(call, PAGE_LIMIT).unwrap();
    // Assert
    let ids: Vec<Option<String>> = pages
        .iter()
        .flat_map(|page| page.device_tier_configs.iter().flatten())
        .map(|config| config.device_tier_config_id.clone())
        .collect();
    assert_eq!(ids, [Some("1".to_owned()), Some("2".to_owned())]);
    let sent = transport.sent();
    assert_eq!(sent.len(), 3);
    assert_eq!(sent[1].url.query(), None);
    assert_eq!(sent[2].url.query(), Some("pageToken=p2"));
}

#[test]
fn all_is_a_run_error_when_the_call_is_not_paged() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    // Act
    let error = play.all(bundle_call(), PAGE_LIMIT).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 2);
    assert_eq!(transport.sent().len(), 0);
}

#[test]
fn upload_returns_the_typed_answer_when_the_file_is_sent() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("app.aab");
    std::fs::write(&file, b"AAB").unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    transport.then_json(200, json!({"versionCode": 7, "sha256": "x"}));
    let call = edits::bundles::upload(
        "com.example.app",
        "e1",
        &edits::bundles::UploadParams::default(),
    )
    .unwrap();
    // Act
    let bundle = play
        .upload(call, &file, "application/octet-stream", Protocol::Auto)
        .unwrap();
    // Assert
    assert_eq!(bundle.version_code, Some(7));
    let sent = transport.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(
        sent[1].url.path(),
        "/upload/androidpublisher/v3/applications/com.example.app/edits/e1/bundles"
    );
    assert_eq!(sent[1].url.query(), Some("uploadType=media"));
    assert!(sent[1].bearer.is_some());
    match &sent[1].body {
        Body::Bytes {
            content_type,
            bytes,
        } => {
            assert_eq!(content_type, "application/octet-stream");
            assert_eq!(bytes, b"AAB");
        }
        other => panic!("not the file: {other:?}"),
    }
}

#[test]
fn upload_is_a_usage_error_when_the_media_type_is_not_one_the_method_accepts() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("app.aab");
    std::fs::write(&file, b"AAB").unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    let call = edits::bundles::upload(
        "com.example.app",
        "e1",
        &edits::bundles::UploadParams::default(),
    )
    .unwrap();
    // Act
    let error = play
        .upload(call, &file, "image/png", Protocol::Auto)
        .unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 64);
    assert_eq!(
        error.to_string(),
        "[usage] POST /upload/androidpublisher/v3/applications/com.example.app/edits/e1/bundles \
         does not take image/png — send it as application/octet-stream"
    );
    assert_eq!(
        transport.sent().len(),
        0,
        "nothing sent, not even for a token"
    );
}

#[test]
fn upload_refusal_has_one_dash_and_one_line_when_the_media_type_holds_a_dash_and_a_newline() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("app.aab");
    std::fs::write(&file, b"AAB").unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    let call = edits::bundles::upload(
        "com.example.app",
        "e1",
        &edits::bundles::UploadParams::default(),
    )
    .unwrap();
    // Act
    let error = play
        .upload(call, &file, "text/plain — x\r\ny", Protocol::Auto)
        .unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[usage] POST /upload/androidpublisher/v3/applications/com.example.app/edits/e1/bundles \
         does not take text/plain; x y — send it as application/octet-stream"
    );
}

#[test]
fn upload_takes_any_image_when_the_method_accepts_image_star() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("icon.png");
    std::fs::write(&file, b"PNG").unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    transport.then_json(200, json!({}));
    let call = || {
        edits::images::upload(
            "com.example.app",
            "e1",
            "en-US",
            &edits::images::ImageType::Icon,
            &edits::images::UploadParams::default(),
        )
        .unwrap()
    };
    // Act
    let png = play.upload(call(), &file, "image/png", Protocol::Auto);
    let text = play.upload(call(), &file, "text/plain", Protocol::Auto);
    let bare = play.upload(call(), &file, "image/", Protocol::Auto);
    // Assert
    assert!(png.is_ok(), "{png:?}");
    assert_eq!(text.unwrap_err().exit_code(), 64);
    assert_eq!(bare.unwrap_err().exit_code(), 64);
    assert_eq!(transport.sent().len(), 2, "the token, then the one image");
}

#[test]
fn upload_refuses_a_malformed_image_subtype_when_the_method_takes_images() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("icon.png");
    std::fs::write(&file, b"PNG").unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    transport.then_json(200, json!({}));
    let call = || {
        edits::images::upload(
            "com.example.app",
            "e1",
            "en-US",
            &edits::images::ImageType::Icon,
            &edits::images::UploadParams::default(),
        )
        .unwrap()
    };
    let malformed = ["image/", "image/p ng", "image/png/x", "image/\"x\"", "/png"];
    // Act
    let refused: Vec<u8> = malformed
        .iter()
        .map(|kind| {
            play.upload(call(), &file, kind, Protocol::Auto)
                .unwrap_err()
                .exit_code()
        })
        .collect();
    let with_parameter = play.upload(call(), &file, "image/png; q=1", Protocol::Auto);
    // Assert
    assert_eq!(refused, vec![64; malformed.len()]);
    assert!(with_parameter.is_ok(), "{with_parameter:?}");
    assert_eq!(transport.sent().len(), 2, "the token, then the one image");
}

#[test]
fn play_is_sync_when_shared_between_threads() {
    // Arrange
    #[expect(
        clippy::extra_unused_type_parameters,
        reason = "the bound is the assertion: it compiles only for a Sync type"
    )]
    fn shared<T: Sync>() -> bool {
        true
    }
    // Act
    let play = shared::<Play>();
    let edit = shared::<crate::Edit<'static>>();
    // Assert
    assert!(play && edit);
}

#[test]
fn upload_is_a_run_error_when_the_call_takes_no_media() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("app.aab");
    std::fs::write(&file, b"AAB").unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    // Act
    let error = play
        .upload(
            bundle_call(),
            &file,
            "application/octet-stream",
            Protocol::Auto,
        )
        .unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 2);
    assert_eq!(transport.sent().len(), 0);
}

#[test]
fn download_writes_the_file_when_google_answers() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let out = dir.path().join("app.apk");
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    transport.then(raw(200, b"APK BYTES"));
    let call = generatedapks::download("com.example.app", 12, "d1").unwrap();
    // Act
    let written = play.download(call, &out, &SequenceRandom::new()).unwrap();
    // Assert
    assert_eq!(written, 9);
    assert_eq!(names(&dir), ["app.apk"]);
    assert_eq!(fs::read(&out).unwrap(), b"APK BYTES");
    assert_eq!(transport.sent()[1].url.query(), Some("alt=media"));
    assert!(
        transport.sent()[1]
            .url
            .path()
            .starts_with("/download/androidpublisher/v3/")
    );
}

#[test]
fn download_refuses_and_keeps_the_file_when_one_is_already_there() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let out = dir.path().join("app.apk");
    fs::write_new_private(&out, b"MINE").unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    transport.then(raw(200, b"APK BYTES"));
    let call = generatedapks::download("com.example.app", 12, "d1").unwrap();
    // Act
    let error = play
        .download(call, &out, &SequenceRandom::new())
        .unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(error.to_string().contains("exists"), "{error}");
    assert_eq!(fs::read(&out).unwrap(), b"MINE");
    assert_eq!(names(&dir), ["app.apk"]);
}

#[test]
fn download_leaves_nothing_when_google_refuses() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let out = dir.path().join("app.apk");
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    transport.then_json(403, json!({"error": {"status": "PERMISSION_DENIED"}}));
    let call = generatedapks::download("com.example.app", 12, "d1").unwrap();
    // Act
    let error = play
        .download(call, &out, &SequenceRandom::new())
        .unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert!(
        error.to_string().starts_with(
            "[account] GET /download/androidpublisher/v3/applications/com.example.app/generatedApks/12/\
             downloads/d1:download answered 403"
        ),
        "{error}"
    );
    assert!(names(&dir).is_empty(), "{:?}", names(&dir));
}

#[test]
fn sleeper_is_the_one_play_was_given_when_asked() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let sleeper = Arc::new(RecordingSleeper::new());
    let client = play(&transport);
    let play = Play::new(client.client, sleeper.clone());
    // Act
    play.sleeper().sleep(Duration::from_secs(3));
    // Assert
    assert_eq!(sleeper.slept(), [Duration::from_secs(3)]);
}

#[test]
fn file_sha256_is_the_lower_case_hex_digest_when_the_file_is_read() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("hello.txt");
    std::fs::write(&file, b"hello").unwrap();
    // Act
    let digest = file_sha256(&file).unwrap();
    // Assert
    assert_eq!(digest, HELLO);
}

#[test]
fn verify_upload_is_an_account_error_when_the_sha256_differs() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("hello.txt");
    std::fs::write(&file, b"hello").unwrap();
    // Act
    let differs = verify_upload(&file, &json!({"sha256": "00ff"}));
    let same = verify_upload(&file, &json!({"sha256": HELLO.to_uppercase()}));
    let number = verify_upload(&file, &json!({"sha256": 12}));
    let absent = verify_upload(&file, &json!({"versionCode": 3}));
    // Assert
    let error = differs.unwrap_err();
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        error.to_string(),
        format!(
            "[account] Google stored a file whose SHA-256 differs from {} — discard the edit and \
             upload it again",
            file.display()
        )
    );
    assert!(same.is_ok(), "{same:?}");
    assert!(number.is_ok(), "{number:?}");
    assert!(absent.is_ok(), "{absent:?}");
}

/// The `scope` claim of a token request's assertion.
fn token_scope(request: &Request) -> String {
    let Body::SecretForm(fields) = &request.body else {
        panic!("not a token request: {request:?}");
    };
    let (_, assertion) = fields.iter().find(|(name, _)| name == "assertion").unwrap();
    let text = String::from_utf8(assertion.expose().to_vec()).unwrap();
    let claims = text.split('.').nth(1).unwrap();
    let claims = URL_SAFE_NO_PAD.decode(claims).unwrap();
    let claims: serde_json::Value = serde_json::from_slice(&claims).unwrap();
    claims["scope"].as_str().unwrap().to_owned()
}

#[test]
fn call_sends_with_the_storage_scope_when_the_call_is_for_storage() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    transport.then_json(200, json!({"items": []}));
    let call: Call<serde_json::Value> = Call::at(
        crate::call::Api::Storage,
        Method::Get,
        "storage/v1/b/pubsite_prod_1/o",
        None,
    )
    .unwrap();
    // Act
    let answer = play.call_value(call).unwrap();
    // Assert
    assert_eq!(answer, json!({"items": []}));
    let sent = transport.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(
        token_scope(&sent[0]),
        "https://www.googleapis.com/auth/devstorage.read_only"
    );
    assert_eq!(
        sent[1].url.as_str(),
        "https://storage.googleapis.com/storage/v1/b/pubsite_prod_1/o"
    );
}
