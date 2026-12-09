use std::path::PathBuf;
use std::sync::Arc;

use droidless_artifact::{
    Attr, BundleInfo, LibraryAlignment, Manifest, PageSize, Sdk, Signer, ZipAlignment,
};
use droidless_core::{Stage, parse_date};
use droidless_http::testing::ScriptedTransport;
use droidless_http::{Body, Method, Response};
use droidless_play::{Change, Play};
use droidless_testkit::sha256_hex;
use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::fixture_test::{PACKAGE, play_over};

const CONTENTS: &[u8] = b"an app bundle";

fn info(path: PathBuf) -> BundleInfo {
    BundleInfo {
        path,
        sha256: sha256_hex(CONTENTS),
        modules: vec![String::from("base")],
        manifest: Manifest {
            package: String::from(PACKAGE),
            version_code: Attr::Value(42),
            version_name: Attr::Absent,
            min_sdk: Attr::Value(Sdk::Level(24)),
            target_sdk: Attr::Value(Sdk::Level(36)),
            debuggable: false,
            permissions: Vec::new(),
        },
        abis: vec![String::from("arm64-v8a")],
        page_size: PageSize {
            libraries: vec![LibraryAlignment {
                path: String::from("base/lib/arm64-v8a/libx.so"),
                smallest_align: 16384,
                ok: true,
            }],
            zip: ZipAlignment::Aligned16K,
        },
        signer: Some(Signer {
            certificate_sha256: String::from("AA:BB"),
            files: vec![String::from("META-INF/UPLOAD.SF")],
        }),
    }
}

/// A bundle file in a scratch directory, and what is read of it.
fn bundle() -> (TempDir, BundleInfo) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.aab");
    std::fs::write(&path, CONTENTS).unwrap();
    let info = info(path);
    (dir, info)
}

fn now() -> SystemTime {
    parse_date("2026-12-01").unwrap()
}

fn empty() -> Response {
    Response {
        status: 200,
        headers: Vec::new(),
        body: Vec::new(),
    }
}

/// Scripts an edit with the answer of `bundles.list`, then `answers`, then its deletion.
fn script(transport: &ScriptedTransport, listed: serde_json::Value, answers: &[serde_json::Value]) {
    transport.then_json(200, json!({"id": "e1", "expiryTimeSeconds": "1"}));
    transport.then_json(200, listed);
    for answer in answers {
        transport.then_json(200, answer.clone());
    }
    transport.then(empty());
}

/// `<METHOD> <path>[?<query>]` of every request after the token's.
fn calls(transport: &ScriptedTransport) -> Vec<String> {
    transport
        .sent()
        .iter()
        .skip(1)
        .map(|request| {
            let method = request.method.as_str();
            match request.url.query() {
                Some(query) => format!("{method} {}?{query}", request.url.path()),
                None => format!("{method} {}", request.url.path()),
            }
        })
        .collect()
}

const BUNDLES: &str = "/androidpublisher/v3/applications/com.example.app/edits/e1/bundles";

/// A transport that answers the token first, and the `Play` over it.
fn world() -> (Arc<ScriptedTransport>, Play) {
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    (transport, play)
}

fn send(play: &Play, info: &BundleInfo) -> Result<SentBundle> {
    play.change(PACKAGE, droidless_play::CommitOptions::default(), |edit| {
        send_bundle(edit, info).map(Change::Discard)
    })
    .map(|changed| changed.value)
}

#[test]
fn send_bundle_uploads_and_compares_the_hash_when_play_lacks_the_bundle() {
    // Arrange
    let (_dir, info) = bundle();
    let (transport, play) = world();
    script(
        &transport,
        json!({"bundles": [{"versionCode": 41, "sha256": sha256_hex(b"older")}]}),
        &[json!({"versionCode": 42, "sha256": sha256_hex(CONTENTS).to_uppercase()})],
    );
    // Act
    let sent = send(&play, &info).unwrap();
    // Assert
    assert!(!sent.reused);
    assert_eq!(sent.version_code, 42);
    assert_eq!(sent.sha256, sha256_hex(CONTENTS));
    assert_eq!(
        calls(&transport),
        [
            "POST /androidpublisher/v3/applications/com.example.app/edits".to_owned(),
            format!("GET {BUNDLES}"),
            format!(
                "POST {}?uploadType=media",
                BUNDLES.replace("/androidpublisher", "/upload/androidpublisher")
            ),
            "DELETE /androidpublisher/v3/applications/com.example.app/edits/e1".to_owned(),
        ]
    );
    let upload = &transport.sent()[3];
    assert_eq!(upload.method, Method::Post);
    match &upload.body {
        Body::Bytes {
            content_type,
            bytes,
        } => {
            assert_eq!(content_type, "application/octet-stream");
            assert_eq!(bytes, CONTENTS);
        }
        other => panic!("not the file: {other:?}"),
    }
}

#[test]
fn send_bundle_reuses_the_bundle_when_play_holds_its_hash_in_another_case() {
    // Arrange
    let (_dir, info) = bundle();
    let (transport, play) = world();
    script(
        &transport,
        json!({"bundles": [{"versionCode": 42, "sha256": sha256_hex(CONTENTS).to_uppercase()}]}),
        &[],
    );
    // Act
    let sent = send(&play, &info).unwrap();
    // Assert
    assert!(sent.reused);
    assert_eq!(sent.version_code, 42);
    assert_eq!(
        calls(&transport),
        [
            "POST /androidpublisher/v3/applications/com.example.app/edits".to_owned(),
            format!("GET {BUNDLES}"),
            "DELETE /androidpublisher/v3/applications/com.example.app/edits/e1".to_owned(),
        ]
    );
}

#[test]
fn send_bundle_is_exit_13_when_the_version_code_is_on_play_with_other_contents() {
    // Arrange
    let (_dir, info) = bundle();
    let (transport, play) = world();
    script(
        &transport,
        json!({"bundles": [{"versionCode": 42, "sha256": sha256_hex(b"other")}]}),
        &[],
    );
    // Act
    let error = send(&play, &info).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Check);
    assert_eq!(error.exit_code(), 13);
    assert_eq!(
        error.cause(),
        "version code 42 is on Play with other contents"
    );
    assert_eq!(
        error.fix(),
        Some("build it with droidless next-build's code")
    );
    assert!(
        calls(&transport)
            .iter()
            .all(|call| !call.contains("/upload/"))
    );
}

#[test]
fn send_bundle_is_an_account_error_when_plays_hash_differs_from_the_file() {
    // Arrange
    let (_dir, info) = bundle();
    let (transport, play) = world();
    script(
        &transport,
        json!({}),
        &[json!({"versionCode": 42, "sha256": "00ff"})],
    );
    // Act
    let error = send(&play, &info).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Account);
    assert!(
        error
            .cause()
            .starts_with("Google stored a file whose SHA-256 differs from "),
        "{}",
        error.cause()
    );
    assert_eq!(error.fix(), Some("discard the edit and upload it again"));
}

#[test]
fn version_code_is_a_check_error_when_the_manifest_sets_none() {
    // Arrange
    let (_dir, mut info) = bundle();
    info.manifest.version_code = Attr::Absent;
    // Act
    let error = version_code(&info).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 13);
    assert!(
        error
            .cause()
            .ends_with("has no versionCode in its manifest")
    );
    assert_eq!(error.fix(), Some("set versionCode in the app's build"));
}

#[test]
fn version_code_is_a_check_error_when_the_manifest_sets_a_reference() {
    // Arrange
    let (_dir, mut info) = bundle();
    info.manifest.version_code = Attr::Unresolved(String::from("@integer/version"));
    // Act
    let error = version_code(&info).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 13);
    assert_eq!(
        error.cause(),
        "versionCode is a resource reference droidless does not resolve"
    );
    assert_eq!(error.fix(), Some("set it as a literal in the manifest"));
}

#[test]
fn version_code_is_a_check_error_when_it_is_0_or_above_the_most_play_allows() {
    // Arrange
    let (_dir, mut info) = bundle();
    let mut failures = Vec::new();
    // Act
    for code in [0, MAX_VERSION_CODE + 1] {
        info.manifest.version_code = Attr::Value(code);
        failures.push(version_code(&info).unwrap_err().exit_code());
    }
    info.manifest.version_code = Attr::Value(MAX_VERSION_CODE);
    let top = version_code(&info).unwrap();
    // Assert
    assert_eq!(failures, [13, 13]);
    assert_eq!(top, MAX_VERSION_CODE);
}

#[test]
fn check_bundle_is_a_usage_error_when_the_bundle_names_another_app() {
    // Arrange
    let (_dir, mut info) = bundle();
    info.manifest.package = String::from("com.other.app");
    // Act
    let error = check_bundle(&info, PACKAGE, "internal", now(), Expect::Signed, false).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 64);
    assert!(
        error
            .cause()
            .ends_with("is a bundle of com.other.app, not com.example.app")
    );
    assert_eq!(
        error.fix(),
        Some("pass --app com.other.app, or build the bundle of com.example.app")
    );
}

#[test]
fn check_bundle_is_a_check_error_when_the_bundle_is_debuggable() {
    // Arrange
    let (_dir, mut info) = bundle();
    info.manifest.debuggable = true;
    // Act
    let error = check_bundle(&info, PACKAGE, "internal", now(), Expect::Signed, false).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 13);
    assert!(error.cause().contains("debuggable"), "{}", error.cause());
}

#[test]
fn check_bundle_is_a_check_error_when_the_bundle_is_unsigned() {
    // Arrange
    let (_dir, mut info) = bundle();
    info.signer = None;
    // Act
    let error = check_bundle(&info, PACKAGE, "internal", now(), Expect::Signed, false).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 13);
    assert!(error.cause().contains("no signature"), "{}", error.cause());
}

#[test]
fn check_bundle_warns_when_the_target_api_is_below_the_floor() {
    // Arrange
    let (_dir, mut info) = bundle();
    info.manifest.target_sdk = Attr::Value(Sdk::Level(34));
    // Act
    let warnings = check_bundle(&info, PACKAGE, "internal", now(), Expect::Signed, false).unwrap();
    // Assert
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].starts_with("warning: the bundle targets API 34"));
}

#[test]
fn check_bundle_warns_when_a_library_is_not_aligned_for_16_kb_pages() {
    // Arrange
    let (_dir, mut info) = bundle();
    info.page_size.libraries[0].smallest_align = 4096;
    info.page_size.libraries[0].ok = false;
    // Act
    let warnings = check_bundle(&info, PACKAGE, "internal", now(), Expect::Signed, false).unwrap();
    // Assert
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].starts_with("warning: "));
    assert!(warnings[0].contains("libx.so"), "{}", warnings[0]);
}

#[test]
fn check_bundle_is_exit_13_when_strict_and_the_target_api_is_below_the_floor() {
    // Arrange
    let (_dir, mut info) = bundle();
    info.manifest.target_sdk = Attr::Value(Sdk::Level(34));
    // Act
    let error = check_bundle(&info, PACKAGE, "internal", now(), Expect::Signed, true).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 13);
    assert!(
        error.cause().starts_with("the bundle targets API 34"),
        "{}",
        error.cause()
    );
    assert!(
        error.cause().ends_with("(strict checks)"),
        "{}",
        error.cause()
    );
    assert!(error.fix().is_some());
}

#[test]
fn check_bundle_is_exit_13_when_strict_and_a_library_is_not_aligned_for_16_kb_pages() {
    // Arrange
    let (_dir, mut info) = bundle();
    info.page_size.libraries[0].smallest_align = 4096;
    info.page_size.libraries[0].ok = false;
    // Act
    let error = check_bundle(&info, PACKAGE, "internal", now(), Expect::Signed, true).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 13);
    assert!(error.cause().contains("libx.so"), "{}", error.cause());
    assert!(
        error.cause().ends_with("(strict checks)"),
        "{}",
        error.cause()
    );
}

#[test]
fn check_bundle_returns_no_warning_when_strict_and_every_check_passes() {
    // Arrange
    let (_dir, info) = bundle();
    // Act
    let warnings = check_bundle(&info, PACKAGE, "internal", now(), Expect::Signed, true).unwrap();
    // Assert
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn check_bundle_warns_when_the_native_code_has_no_arm64_v8a() {
    // Arrange
    let (_dir, mut info) = bundle();
    info.abis = vec![String::from("x86_64")];
    // Act
    let warnings = check_bundle(&info, PACKAGE, "internal", now(), Expect::Signed, false).unwrap();
    // Assert
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].starts_with("warning: "));
    assert!(warnings[0].contains("only for x86_64"), "{}", warnings[0]);
}

#[test]
fn check_bundle_is_exit_13_when_strict_and_the_native_code_has_no_arm64_v8a() {
    // Arrange
    let (_dir, mut info) = bundle();
    info.abis = vec![String::from("x86_64")];
    // Act
    let error = check_bundle(&info, PACKAGE, "internal", now(), Expect::Signed, true).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 13);
    assert!(
        error.cause().contains("only for x86_64"),
        "{}",
        error.cause()
    );
    assert!(
        error.cause().ends_with("(strict checks)"),
        "{}",
        error.cause()
    );
    assert!(error.fix().is_some());
}

#[test]
fn check_bundle_is_exit_13_when_unsigned_is_expected_and_the_bundle_is_signed() {
    // Arrange
    let (_dir, info) = bundle();
    // Act
    let error =
        check_bundle(&info, PACKAGE, "internal", now(), Expect::Unsigned, false).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 13);
    assert!(
        error.cause().ends_with("app.aab is signed already"),
        "{}",
        error.cause()
    );
    assert_eq!(
        error.fix(),
        Some("droidless signs it in the sign stage; build it with droidless build")
    );
}

#[test]
fn check_bundle_warns_of_nothing_when_unsigned_is_expected_and_the_bundle_is_unsigned() {
    // Arrange
    let (_dir, mut info) = bundle();
    info.signer = None;
    // Act
    let warnings =
        check_bundle(&info, PACKAGE, "internal", now(), Expect::Unsigned, false).unwrap();
    // Assert
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn check_bundle_warns_of_nothing_when_the_bundle_is_right() {
    // Arrange
    let (_dir, info) = bundle();
    // Act
    let warnings = check_bundle(&info, PACKAGE, "internal", now(), Expect::Signed, false).unwrap();
    // Assert
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn would_send_is_exit_13_when_a_release_holds_the_code_and_play_lacks_the_bundle() {
    // Arrange
    let (_dir, info) = bundle();
    let (transport, play) = world();
    transport.then_json(200, json!({"id": "e1", "expiryTimeSeconds": "1"}));
    transport.then_json(200, json!({}));
    transport.then_json(200, json!({}));
    transport.then_json(200, json!({}));
    transport.then_json(
        200,
        json!({"tracks": [{"track": "internal", "releases": [{"versionCodes": ["42"]}]}]}),
    );
    transport.then(empty());
    // Act
    let error = play
        .change(PACKAGE, droidless_play::CommitOptions::default(), |edit| {
            would_send(edit, &info).map(Change::Discard)
        })
        .unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 13);
    assert_eq!(
        error.cause(),
        "version code 42 is on Play in another build or release"
    );
}

#[test]
fn would_send_is_a_check_error_when_play_holds_the_code_with_other_contents() {
    // Arrange
    let (_dir, info) = bundle();
    let (transport, play) = world();
    script(
        &transport,
        json!({"bundles": [{"versionCode": 42, "sha256": sha256_hex(b"other")}]}),
        &[],
    );
    // Act
    let error = play
        .change(PACKAGE, droidless_play::CommitOptions::default(), |edit| {
            would_send(edit, &info).map(Change::Discard)
        })
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Check);
    assert_eq!(error.exit_code(), 13);
    assert_eq!(
        error.cause(),
        "version code 42 is on Play with other contents"
    );
    assert_eq!(
        error.fix(),
        Some("build it with droidless next-build's code")
    );
}

#[test]
fn bundle_on_play_is_taken_when_play_holds_the_code_with_other_contents() {
    // Arrange
    let (_dir, info) = bundle();
    let (transport, play) = world();
    script(
        &transport,
        json!({"bundles": [{"versionCode": 42, "sha256": sha256_hex(b"other")}]}),
        &[],
    );
    // Act
    let found = play
        .change(PACKAGE, droidless_play::CommitOptions::default(), |edit| {
            bundle_on_play(edit, &info).map(Change::Discard)
        })
        .unwrap()
        .value;
    // Assert
    assert_eq!(found, OnPlay::Taken);
}

fn send_file(play: &Play, kind: DebugFileKind, file: &std::path::Path) -> Result<()> {
    play.change(PACKAGE, droidless_play::CommitOptions::default(), |edit| {
        send_debug_file(edit, 42, kind, file).map(Change::Discard)
    })
    .map(|changed| changed.value)
}

#[test]
fn send_debug_file_uploads_the_mapping_as_proguard_when_the_kind_is_mapping() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("mapping.txt");
    std::fs::write(&file, b"a -> b:").unwrap();
    let (transport, play) = world();
    transport.then_json(200, json!({"id": "e1", "expiryTimeSeconds": "1"}));
    transport.then_json(200, json!({"symbolType": "proguard"}));
    transport.then(empty());
    // Act
    send_file(&play, DebugFileKind::Mapping, &file).unwrap();
    // Assert
    assert_eq!(
        calls(&transport)[1],
        "POST /upload/androidpublisher/v3/applications/com.example.app/edits/e1/apks/42/deobfuscationFiles/proguard?uploadType=media"
    );
}

#[test]
fn send_debug_file_uploads_the_symbols_as_native_code_when_the_kind_is_native_symbols() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("native-debug-symbols.zip");
    std::fs::write(&file, b"PK").unwrap();
    let (transport, play) = world();
    transport.then_json(200, json!({"id": "e1", "expiryTimeSeconds": "1"}));
    transport.then_json(200, json!({"symbolType": "nativeCode"}));
    transport.then(empty());
    // Act
    send_file(&play, DebugFileKind::NativeSymbols, &file).unwrap();
    // Assert
    assert!(calls(&transport)[1].contains("/deobfuscationFiles/nativeCode?"));
}
