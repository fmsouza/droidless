use std::path::PathBuf;

use droidless_http::Body;
use droidless_testkit::{BundleFixture, ManifestFixture, fake_certificate, sha256_hex};
use serde_json::{Value, json};

use crate::home::{Home, PASS, Ran};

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
            "committed": true, "dryRun": false, "debugFiles": [],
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
fn upload_asks_for_the_vault_passphrase_when_the_vault_is_locked() {
    // Arrange
    let home = Home::new(&[PASS]).with_locked_play();
    let (file, sha) = aab(&home, &right(), true);
    script_upload(&home, &sha);
    // Act
    let ran = home.run(&["upload", &path(&file), "--app", APP], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.asker.asked().len(), 1);
    assert_eq!(
        home.calls().last().unwrap(),
        &format!("POST {EDITS}/{COMMIT}")
    );
}

#[test]
fn upload_is_exit_23_and_sends_nothing_when_the_vault_is_locked_under_no_input() {
    // Arrange
    let home = Home::new(&[PASS]).with_locked_play();
    let (file, _) = aab(&home, &right(), true);
    // Act
    let ran = home.run(&["--no-input", "upload", &path(&file), "--app", APP], true);
    // Assert
    assert!(ran.refused_to_ask(), "{}: {}", ran.code, ran.messages);
    assert!(home.asker.asked().is_empty());
    assert!(home.transport.sent().is_empty());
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
fn upload_is_exit_13_before_any_token_when_strict_and_the_target_api_is_below_the_floor() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let manifest = ManifestFixture {
        target_sdk: 34,
        ..right()
    };
    let (file, _) = aab(&home, &manifest, true);
    // Act
    let ran = run(&home, &["upload", &path(&file), "--app", APP, "--strict"]);
    // Assert
    assert_eq!(ran.code, 13, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[check] the bundle targets API 34; Play requires 36 for this track"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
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

/// The sign stage of `project`, finished with `bytes` as its bundle.
fn signed_stage(project: &std::path::Path, bytes: &[u8]) {
    use droidless_build::{BuildDir, FileRecord, StageName, StageRecord};
    let partial = BuildDir::new(project).begin(StageName::Sign).unwrap();
    let path = partial.path().join("app.aab");
    std::fs::write(&path, bytes).unwrap();
    let output = FileRecord::of("app.aab", &path).unwrap();
    partial
        .finish(&StageRecord {
            stage: StageName::Sign,
            droidless: "0.0.0".to_owned(),
            started_at: "2026-12-01T10:00:00Z".to_owned(),
            finished_at: "2026-12-01T10:00:01Z".to_owned(),
            input: None,
            output: Some(output),
        })
        .unwrap();
}

fn signed_bytes() -> Vec<u8> {
    BundleFixture::new()
        .manifest("base", &right())
        .signed(&fake_certificate(b"upload key"))
        .bytes()
}

fn upload_json(project: &std::path::Path) -> std::path::PathBuf {
    project.join(".droidless/build/upload/upload.json")
}

#[test]
fn upload_sends_the_signed_bundle_and_writes_upload_json_when_no_file_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[]);
    let bytes = signed_bytes();
    signed_stage(&project, &bytes);
    let sha = sha256_hex(&bytes);
    script_upload(&home, &sha);
    // Act
    let ran = run(
        &home,
        &[
            "upload",
            "--app",
            APP,
            "--project",
            &path(&project),
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let written: Value =
        serde_json::from_slice(&std::fs::read(upload_json(&project)).unwrap()).unwrap();
    assert_eq!(written["packageName"], APP);
    assert_eq!(written["versionCode"], 42);
    assert_eq!(written["sha256"], sha.as_str());
    assert_eq!(written["track"], "internal");
    assert_eq!(written["status"], "completed");
    assert_eq!(written["userFraction"], Value::Null);
    assert_eq!(written["reused"], false);
    assert_eq!(written["committed"], true);
    let kept = std::path::Path::new(".droidless")
        .join("build")
        .join("sign")
        .join("app.aab");
    assert!(
        std::path::Path::new(written["file"].as_str().unwrap()).ends_with(&kept),
        "{}",
        written["file"]
    );
    assert!(written["uploadedAt"].as_str().unwrap().ends_with('Z'));
    assert!(project.join(".droidless/build/upload/stage.json").exists());
}

/// The build stage of `project`, finished with the debug `files` beside its bundle.
fn built_stage(project: &std::path::Path, files: &[(&str, &[u8])]) {
    use droidless_build::{BuildDir, FileRecord, StageName, StageRecord};
    let partial = BuildDir::new(project).begin(StageName::Build).unwrap();
    let bundle = partial.path().join("app.aab");
    std::fs::write(&bundle, b"built").unwrap();
    let mut kept = Vec::new();
    for (name, bytes) in files {
        let path = partial.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        kept.push(serde_json::to_value(FileRecord::of(name, &path).unwrap()).unwrap());
    }
    std::fs::write(
        partial.path().join("build.json"),
        json!({"debugFiles": kept}).to_string(),
    )
    .unwrap();
    let output = FileRecord::of("app.aab", &bundle).unwrap();
    partial
        .finish(&StageRecord {
            stage: StageName::Build,
            droidless: "0.0.0".to_owned(),
            started_at: "2026-12-01T10:00:00Z".to_owned(),
            finished_at: "2026-12-01T10:00:01Z".to_owned(),
            input: None,
            output: Some(output),
        })
        .unwrap();
}

const DEOBFUSCATION: &str =
    "/upload/androidpublisher/v3/applications/com.example.app/edits/e1/apks/42/deobfuscationFiles";

/// A built and signed project: the build stage holds `files`, the sign stage the signed bundle.
fn built_and_signed(home: &Home, files: &[(&str, &[u8])]) -> (std::path::PathBuf, String) {
    let project = home.project(&[]);
    built_stage(&project, files);
    let bytes = signed_bytes();
    signed_stage(&project, &bytes);
    (project, sha256_hex(&bytes))
}

#[test]
fn upload_sends_the_mapping_and_the_native_symbols_in_the_edit_when_the_build_kept_them() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (project, sha) = built_and_signed(
        &home,
        &[
            ("mapping.txt", b"a -> b:"),
            ("native-debug-symbols.zip", b"PK symbols"),
        ],
    );
    home.edit("e1");
    home.answer(200, json!({}));
    home.answer(200, json!({"versionCode": 42, "sha256": sha}));
    home.answer(200, json!({"symbolType": "proguard"}));
    home.answer(200, json!({"symbolType": "nativeCode"}));
    home.answer(200, json!({"track": "internal"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(
        &home,
        &[
            "upload",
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
            format!("POST {DEOBFUSCATION}/proguard?uploadType=media"),
            format!("POST {DEOBFUSCATION}/nativeCode?uploadType=media"),
            format!("PUT {EDITS}/e1/tracks/internal"),
            format!("POST {EDITS}/{COMMIT}"),
        ]
    );
    assert_eq!(
        ran.json()["debugFiles"],
        json!([
            {"type": "mapping", "file": "mapping.txt", "bytes": 7},
            {"type": "native-code", "file": "native-debug-symbols.zip", "bytes": 10},
        ])
    );
    let written: Value =
        serde_json::from_slice(&std::fs::read(upload_json(&project)).unwrap()).unwrap();
    assert_eq!(written["debugFiles"], ran.json()["debugFiles"]);
}

#[test]
fn upload_says_it_sent_the_mapping_when_the_build_kept_one() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (project, sha) = built_and_signed(&home, &[("mapping.txt", b"a -> b:")]);
    home.edit("e1");
    home.answer(200, json!({}));
    home.answer(200, json!({"versionCode": 42, "sha256": sha}));
    home.answer(200, json!({"symbolType": "proguard"}));
    home.answer(200, json!({"track": "internal"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(
        &home,
        &["upload", "--app", APP, "--project", &path(&project)],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        "Uploaded version 42 to com.example.app and released it on internal (completed), with the R8 mapping.\n"
    );
}

#[test]
fn upload_sends_no_debug_file_when_the_build_kept_none() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (project, sha) = built_and_signed(&home, &[]);
    script_upload(&home, &sha);
    // Act
    let ran = run(
        &home,
        &[
            "upload",
            "--app",
            APP,
            "--project",
            &path(&project),
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["debugFiles"], json!([]));
    assert!(
        home.calls()
            .iter()
            .all(|call| !call.contains("deobfuscationFiles"))
    );
}

#[test]
fn upload_sends_no_debug_file_when_a_file_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, sha) = aab(&home, &right(), true);
    let project = home.project(&[]);
    built_stage(&project, &[("mapping.txt", b"a -> b:")]);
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
    assert_eq!(ran.json()["debugFiles"], json!([]));
}

#[test]
fn upload_names_the_debug_files_and_sends_nothing_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (project, _) = built_and_signed(&home, &[("mapping.txt", b"a -> b:")]);
    home.edit("e1");
    for _ in 0..4 {
        home.answer(200, json!({}));
    }
    home.empty(200);
    // Act
    let ran = run(
        &home,
        &[
            "upload",
            "--app",
            APP,
            "--project",
            &path(&project),
            "--dry-run",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json()["debugFiles"],
        json!([{"type": "mapping", "file": "mapping.txt", "bytes": 7}])
    );
    assert!(
        home.calls()
            .iter()
            .all(|call| !call.contains("deobfuscationFiles"))
    );
}

#[test]
fn upload_is_exit_15_before_any_token_when_a_kept_debug_file_changed() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (project, _) = built_and_signed(&home, &[("mapping.txt", b"a -> b:")]);
    std::fs::write(project.join(".droidless/build/build/mapping.txt"), b"other").unwrap();
    // Act
    let ran = run(
        &home,
        &["upload", "--app", APP, "--project", &path(&project)],
    );
    // Assert
    assert_eq!(ran.code, 15, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("mapping.txt changed after droidless build wrote it"),
        "{}",
        ran.messages
    );
    assert!(home.calls().is_empty());
}

#[test]
fn upload_writes_no_upload_json_when_a_file_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, sha) = aab(&home, &right(), true);
    let project = home.project(&[]);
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
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!project.join(".droidless/build/upload").exists());
}

#[test]
fn upload_is_exit_15_naming_droidless_sign_when_there_is_no_signed_bundle() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[]);
    // Act
    let ran = run(
        &home,
        &["upload", "--app", APP, "--project", &path(&project)],
    );
    // Assert
    assert_eq!(ran.code, 15, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[upload] no signed bundle in .droidless/build/sign — run droidless sign, or pass the .aab file"
        ),
        "{}",
        ran.messages
    );
    assert!(home.calls().is_empty());
}

#[test]
fn upload_writes_nothing_when_dry_run_and_no_file_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[]);
    let bytes = signed_bytes();
    signed_stage(&project, &bytes);
    home.edit("e1");
    for _ in 0..4 {
        home.answer(200, json!({}));
    }
    home.empty(200);
    // Act
    let ran = run(
        &home,
        &[
            "upload",
            "--app",
            APP,
            "--project",
            &path(&project),
            "--dry-run",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!project.join(".droidless/build/upload").exists());
}
