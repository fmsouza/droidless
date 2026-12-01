use std::path::PathBuf;

use droidless_http::Body;
use droidless_testkit::{BundleFixture, ManifestFixture, fake_certificate, sha256_hex};
use serde_json::{Value, json};

use crate::home::{Home, Ran};

const APP: &str = "com.example.app";
const EDITS: &str = "/androidpublisher/v3/applications/com.example.app/edits";
const UPLOAD: &str = "/upload/androidpublisher/v3/applications/com.example.app/edits/e1/bundles";
const COMMIT: &str = "e1:commit?changesInReviewBehavior=ERROR_IF_IN_REVIEW";

/// A signed bundle of `manifest` in the home, and its SHA-256.
fn aab(home: &Home, manifest: &ManifestFixture, signed: bool) -> (PathBuf, String) {
    let mut fixture = BundleFixture::new().manifest("base", manifest);
    if signed {
        fixture = fixture.signed(&fake_certificate(b"upload key"));
    }
    let path = home.dir.path().join("app.aab");
    std::fs::write(&path, fixture.bytes()).unwrap();
    let sha = sha256_hex(&std::fs::read(&path).unwrap());
    (path, sha)
}

fn right() -> ManifestFixture {
    ManifestFixture::default()
}

fn run(home: &Home, args: &[&str]) -> Ran {
    home.run(args, false)
}

fn path(file: &std::path::Path) -> String {
    file.display().to_string()
}

/// Scripts an upload of a bundle Play lacks: the edit, an empty list, the answer to the upload
/// (`sha`), the track's update and the commit.
fn script_upload(home: &Home, sha: &str) {
    home.edit("e1");
    home.answer(200, json!({}));
    home.answer(200, json!({"versionCode": 42, "sha256": sha}));
    home.answer(200, json!({"track": "internal"}));
    home.answer(200, json!({"id": "e1"}));
}

/// The body of the one `PUT` the run sent.
fn put(home: &Home) -> Value {
    let sent = home.transport.sent();
    let request = sent
        .iter()
        .find(|request| request.method.as_str() == "PUT")
        .unwrap();
    match &request.body {
        Body::Json(value) => value.clone(),
        other => panic!("not a JSON body: {other:?}"),
    }
}

#[test]
fn upload_sends_the_bundle_the_release_and_the_commit_when_play_lacks_the_bundle() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, sha) = aab(&home, &right(), true);
    let project = home.project(&[("play/release-notes/en-US.txt", b"Fixes\n")]);
    script_upload(&home, &sha);
    // Act
    let ran = run(
        &home,
        &[
            "upload",
            &path(&file),
            "--app",
            APP,
            "--project",
            &path(&project),
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/bundles"),
            format!("POST {UPLOAD}?uploadType=media"),
            format!("PUT {EDITS}/e1/tracks/internal"),
            format!("POST {EDITS}/{COMMIT}"),
        ]
    );
    let body = put(&home);
    let releases = body["releases"].as_array().unwrap();
    assert_eq!(releases.len(), 1);
    assert_eq!(releases[0]["versionCodes"], json!(["42"]));
    assert_eq!(releases[0]["status"], "completed");
    assert_eq!(
        releases[0]["releaseNotes"],
        json!([{"language": "en-US", "text": "Fixes"}])
    );
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP, "versionCode": 42, "sha256": sha, "track": "internal",
            "status": "completed", "userFraction": null, "reused": false,
            "committed": true, "dryRun": false,
        })
    );
}

#[test]
fn upload_says_it_uploaded_the_version_when_play_lacked_it() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, sha) = aab(&home, &right(), true);
    script_upload(&home, &sha);
    // Act
    let ran = run(&home, &["upload", &path(&file), "--app", APP]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        "Uploaded version 42 to com.example.app and released it on internal (completed).\n"
    );
}

#[test]
fn upload_reuses_the_bundle_when_play_has_its_sha256() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, sha) = aab(&home, &right(), true);
    home.edit("e1");
    home.answer(
        200,
        json!({"bundles": [{"versionCode": 42, "sha256": sha.to_uppercase()}]}),
    );
    home.answer(200, json!({"track": "internal"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(&home, &["upload", &path(&file), "--app", APP, "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/bundles"),
            format!("PUT {EDITS}/e1/tracks/internal"),
            format!("POST {EDITS}/{COMMIT}"),
        ]
    );
    let document = ran.json();
    assert_eq!(document["reused"], true);
    assert_eq!(document["committed"], true);
}

#[test]
fn upload_says_it_found_the_version_when_play_held_it() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, sha) = aab(&home, &right(), true);
    home.edit("e1");
    home.answer(
        200,
        json!({"bundles": [{"versionCode": 42, "sha256": sha}]}),
    );
    home.answer(200, json!({"track": "internal"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(&home, &["upload", &path(&file), "--app", APP]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        "Found version 42 on Play already; released it on internal (completed).\n"
    );
}

#[test]
fn upload_is_exit_13_when_the_version_code_is_on_play_with_other_contents() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home, &right(), true);
    home.edit("e1");
    home.answer(
        200,
        json!({"bundles": [{"versionCode": 42, "sha256": sha256_hex(b"other")}]}),
    );
    // A failed change reads its edit back before it deletes it.
    home.answer(200, json!({"id": "e1"}));
    home.empty(200);
    // Act
    let ran = run(&home, &["upload", &path(&file), "--app", APP]);
    // Assert
    assert_eq!(ran.code, 13, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[check] version code 42 is on Play with other contents"),
        "{}",
        ran.messages
    );
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/bundles"),
            format!("GET {EDITS}/e1"),
            format!("DELETE {EDITS}/e1"),
        ]
    );
}

#[test]
fn upload_is_exit_64_before_any_token_when_the_bundle_names_another_app() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let manifest = ManifestFixture {
        package: "com.other.app".to_owned(),
        ..right()
    };
    let (file, _) = aab(&home, &manifest, true);
    // Act
    let ran = run(&home, &["upload", &path(&file), "--app", APP]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("is a bundle of com.other.app, not com.example.app"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn upload_is_exit_64_when_the_track_is_production() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home, &right(), true);
    // Act
    let ran = run(
        &home,
        &[
            "upload",
            &path(&file),
            "--app",
            APP,
            "--track",
            "wear:production",
        ],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("a production release goes through the pre-flight"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn upload_is_exit_13_when_the_bundle_is_debuggable() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let manifest = ManifestFixture {
        debuggable: true,
        ..right()
    };
    let (file, _) = aab(&home, &manifest, true);
    // Act
    let ran = run(&home, &["upload", &path(&file), "--app", APP]);
    // Assert
    assert_eq!(ran.code, 13, "{}", ran.messages);
    assert!(ran.messages.contains("debuggable"), "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn upload_is_exit_13_when_the_bundle_is_unsigned() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home, &right(), false);
    // Act
    let ran = run(&home, &["upload", &path(&file), "--app", APP]);
    // Assert
    assert_eq!(ran.code, 13, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn upload_is_exit_13_when_the_manifest_has_a_version_code_that_is_a_reference() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let manifest = ManifestFixture {
        version_code_reference: Some("version".to_owned()),
        ..right()
    };
    let (file, _) = aab(&home, &manifest, true);
    // Act
    let ran = run(&home, &["upload", &path(&file), "--app", APP]);
    // Assert
    assert_eq!(ran.code, 13, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[check] versionCode is a resource reference droidless does not resolve"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn upload_warns_and_goes_on_when_the_target_api_is_below_the_floor() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let manifest = ManifestFixture {
        target_sdk: 34,
        ..right()
    };
    let (file, sha) = aab(&home, &manifest, true);
    script_upload(&home, &sha);
    // Act
    let ran = run(&home, &["upload", &path(&file), "--app", APP]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("warning: the bundle targets API 34; Play requires 36 for this track"),
        "{}",
        ran.messages
    );
    assert!(home.calls().last().unwrap().contains(":commit"));
}

#[test]
fn upload_is_exit_15_when_google_refuses_the_bundle() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home, &right(), true);
    home.edit("e1");
    home.answer(200, json!({}));
    home.answer(
        400,
        json!({"error": {"code": 400, "status": "INVALID_ARGUMENT",
            "message": "The version code was already used."}}),
    );
    home.empty(200);
    // Act
    let ran = run(&home, &["upload", &path(&file), "--app", APP]);
    // Assert
    assert_eq!(ran.code, 15, "{}", ran.messages);
    assert!(ran.messages.contains("[upload] "), "{}", ran.messages);
    assert!(
        ran.messages.contains("The version code was already used."),
        "{}",
        ran.messages
    );
    assert_eq!(home.calls().last().unwrap(), &format!("DELETE {EDITS}/e1"));
}

#[test]
fn upload_is_exit_15_when_plays_sha256_differs_from_the_file() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home, &right(), true);
    home.edit("e1");
    home.answer(200, json!({}));
    home.answer(200, json!({"versionCode": 42, "sha256": "00ff"}));
    home.empty(200);
    // Act
    let ran = run(&home, &["upload", &path(&file), "--app", APP]);
    // Assert
    assert_eq!(ran.code, 15, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("Google stored a file whose SHA-256 differs from"),
        "{}",
        ran.messages
    );
    assert!(home.calls().iter().all(|call| !call.contains("PUT")));
}

#[test]
fn upload_sends_nothing_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, sha) = aab(&home, &right(), true);
    home.edit("e1");
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    home.empty(200);
    // Act
    let ran = run(
        &home,
        &["upload", &path(&file), "--app", APP, "--dry-run", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/bundles"),
            format!("GET {EDITS}/e1/bundles"),
            format!("GET {EDITS}/e1/apks"),
            format!("GET {EDITS}/e1/tracks"),
            format!("DELETE {EDITS}/e1"),
        ]
    );
    let document = ran.json();
    assert_eq!(document["dryRun"], true);
    assert_eq!(document["committed"], false);
    assert_eq!(document["reused"], false);
    assert_eq!(document["sha256"], sha);
}

#[test]
fn upload_takes_track_status_and_fraction_from_droidless_yml_when_no_flag_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, sha) = aab(&home, &right(), true);
    let project = home.project(&[(
        "droidless.yml",
        b"package: com.example.app\nrelease:\n  track: alpha\n  status: inProgress\n  userFraction: 0.1\n",
    )]);
    script_upload(&home, &sha);
    // Act
    let ran = run(
        &home,
        &["upload", &path(&file), "--project", &path(&project)],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        home.calls()
            .contains(&format!("PUT {EDITS}/e1/tracks/alpha"))
    );
    let release = &put(&home)["releases"][0];
    assert_eq!(release["status"], "inProgress");
    assert_eq!(release["userFraction"], 0.1);
    assert_eq!(
        ran.out,
        "Uploaded version 42 to com.example.app and released it on alpha (inProgress, 0.1).\n"
    );
}

#[test]
fn upload_ignores_the_fraction_of_droidless_yml_when_status_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, sha) = aab(&home, &right(), true);
    let project = home.project(&[(
        "droidless.yml",
        b"package: com.example.app\nrelease:\n  status: inProgress\n  userFraction: 0.1\n",
    )]);
    script_upload(&home, &sha);
    // Act
    let ran = run(
        &home,
        &[
            "upload",
            &path(&file),
            "--project",
            &path(&project),
            "--status",
            "draft",
            "--name",
            "Spring",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let release = &put(&home)["releases"][0];
    assert_eq!(release["status"], "draft");
    assert_eq!(release["name"], "Spring");
    assert!(release.get("userFraction").is_none());
}

#[test]
fn upload_is_exit_64_before_any_token_when_the_fraction_does_not_fit_the_status() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home, &right(), true);
    // Act
    let ran = run(
        &home,
        &["upload", &path(&file), "--app", APP, "--fraction", "0.5"],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("a fraction of 0.5 comes with the status completed"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}
