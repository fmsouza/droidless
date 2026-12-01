use std::time::Duration;

use droidless_http::{Body, Response};
use serde_json::json;

use crate::home::{Home, PASS, Ran};

const APP: &str = "com.example.app";
const EDITS: &str = "/androidpublisher/v3/applications/com.example.app/edits";
const GENERATED: &str = "/androidpublisher/v3/applications/com.example.app/generatedApks/7";
const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn run(home: &Home, args: &[&str]) -> Ran {
    home.run(args, false)
}

/// A home whose edit `e1` lists `bundles` and `apks`, by version code.
fn building(bundles: &[i32], apks: &[i32]) -> Home {
    let home = Home::new(&[]).with_play();
    home.edit("e1");
    home.answer(
        200,
        json!({"bundles": bundles.iter().map(|code| json!({"versionCode": code, "sha256": SHA})).collect::<Vec<_>>()}),
    );
    home.answer(
        200,
        json!({"apks": apks.iter().map(|code| json!({"versionCode": code, "binary": {"sha256": SHA}})).collect::<Vec<_>>()}),
    );
    home.empty(204);
    home
}

/// The calls of a read of the bundles and the APKs.
fn read_calls() -> Vec<String> {
    vec![
        format!("POST {EDITS}"),
        format!("GET {EDITS}/e1/bundles"),
        format!("GET {EDITS}/e1/apks"),
        format!("DELETE {EDITS}/e1"),
    ]
}

fn generated() -> serde_json::Value {
    json!({"generatedApks": [{"certificateSha256Hash": "ab"}]})
}

#[test]
fn builds_list_puts_the_highest_version_code_first_when_there_are_bundles_and_apks() {
    // Arrange
    let home = building(&[5, 9, 7], &[3, 4]);
    let json_home = building(&[5, 9, 7], &[3, 4]);
    // Act
    let human = run(&home, &["builds", "list", "--app", APP]);
    let json = run(&json_home, &["builds", "list", "--app", APP, "--json"]);
    // Assert
    assert_eq!(human.code, 0, "{}", human.messages);
    assert_eq!(
        human.out,
        "bundle 9  sha256 0123456789ab\nbundle 7  sha256 0123456789ab\n\
         bundle 5  sha256 0123456789ab\napk 4  sha256 0123456789ab\n\
         apk 3  sha256 0123456789ab\n"
    );
    assert_eq!(home.calls(), read_calls());
    let document = json.json();
    assert_eq!(document["packageName"], APP);
    let codes = |key: &str| -> Vec<i64> {
        document[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|build| build["versionCode"].as_i64().unwrap())
            .collect()
    };
    assert_eq!(codes("bundles"), [9, 7, 5]);
    assert_eq!(codes("apks"), [4, 3]);
}

#[test]
fn builds_show_includes_the_generated_apks_when_play_has_them() {
    // Arrange
    let home = building(&[7], &[]);
    home.answer(200, generated());
    // Act
    let ran = run(&home, &["builds", "show", "7", "--app", APP, "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let mut calls = read_calls();
    calls.push(format!("GET {GENERATED}"));
    assert_eq!(home.calls(), calls);
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP,
            "versionCode": 7,
            "bundle": {"versionCode": 7, "sha256": SHA},
            "apk": null,
            "generatedApks": [{"certificateSha256Hash": "ab"}],
        })
    );
}

#[test]
fn builds_show_has_no_generated_apks_when_play_answers_404_for_a_build_it_has() {
    // Arrange
    let home = building(&[], &[7]);
    home.answer(
        404,
        json!({"error": {"code": 404, "status": "NOT_FOUND", "message": "x"}}),
    );
    // Act
    let ran = run(&home, &["builds", "show", "7", "--app", APP, "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["generatedApks"], json!([]));
    assert_eq!(ran.json()["bundle"], json!(null));
}

#[test]
fn builds_show_is_exit_20_when_the_version_code_is_not_on_play() {
    // Arrange
    let home = building(&[5], &[6]);
    // Act
    let ran = run(&home, &["builds", "show", "7", "--app", APP]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[account] version code 7 is not on Play for com.example.app \u{2014} list them with \
             droidless builds list"
        ),
        "{}",
        ran.messages
    );
    assert_eq!(home.calls(), read_calls());
}

#[test]
fn builds_wait_polls_until_the_apks_exist_when_play_is_still_processing() {
    // Arrange
    let home = building(&[7], &[]);
    home.answer(200, json!({}));
    home.answer(
        404,
        json!({"error": {"code": 404, "status": "NOT_FOUND", "message": "x"}}),
    );
    home.answer(200, generated());
    home.edit("e1");
    home.answer(200, json!({"bundles": [{"versionCode": 7, "sha256": SHA}]}));
    home.answer(200, json!({}));
    home.empty(204);
    // Act
    let ran = run(&home, &["builds", "wait", "7", "--app", APP, "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.sleeper.slept(),
        [Duration::from_secs(30), Duration::from_secs(30)]
    );
    let mut calls = read_calls();
    calls.extend(vec![format!("GET {GENERATED}"); 3]);
    calls.extend(read_calls());
    assert_eq!(home.calls(), calls);
    assert!(
        ran.messages
            .contains("Waiting for Play to process version code 7\u{2026}"),
        "{}",
        ran.messages
    );
    assert_eq!(ran.json()["generatedApks"], generated()["generatedApks"]);
    assert_eq!(ran.json()["bundle"]["versionCode"], 7);
}

#[test]
fn builds_wait_gives_up_when_the_timeout_passes() {
    // Arrange
    let home = building(&[7], &[]);
    for _ in 0..3 {
        home.answer(200, json!({}));
    }
    // Act
    let ran = run(
        &home,
        &[
            "builds",
            "wait",
            "7",
            "--timeout",
            "1m",
            "--every",
            "30s",
            "--app",
            APP,
        ],
    );
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[account] Play has not finished processing version code 7 after 1m \u{2014} run \
             droidless builds wait again later"
        ),
        "{}",
        ran.messages
    );
    let mut calls = read_calls();
    calls.extend(vec![format!("GET {GENERATED}"); 3]);
    assert_eq!(home.calls(), calls);
    assert_eq!(
        home.sleeper.slept(),
        [Duration::from_secs(30), Duration::from_secs(30)]
    );
}

#[test]
fn builds_wait_fails_at_once_when_play_refuses_other_than_with_404() {
    // Arrange
    let home = building(&[7], &[]);
    home.answer(
        403,
        json!({"error": {"code": 403, "status": "PERMISSION_DENIED", "message": "x"}}),
    );
    // Act
    let ran = run(&home, &["builds", "wait", "7", "--app", APP]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    let mut calls = read_calls();
    calls.push(format!("GET {GENERATED}"));
    assert_eq!(home.calls(), calls);
    assert!(home.sleeper.slept().is_empty());
}

#[test]
fn builds_wait_is_exit_20_at_once_when_the_version_code_is_not_on_play() {
    // Arrange
    let home = building(&[5], &[6]);
    // Act
    let ran = run(&home, &["builds", "wait", "7", "--app", APP]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[account] version code 7 is not on Play for com.example.app \u{2014} list them with \
             droidless builds list"
        ),
        "{}",
        ran.messages
    );
    assert!(home.sleeper.slept().is_empty());
    assert_eq!(home.calls(), read_calls());
}

#[test]
fn builds_wait_is_a_usage_error_when_every_is_longer_than_the_timeout() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let longer = run(
        &home,
        &[
            "builds",
            "wait",
            "7",
            "--timeout",
            "10s",
            "--every",
            "30s",
            "--app",
            APP,
        ],
    );
    let unreadable = run(
        &home,
        &["builds", "wait", "7", "--every", "soon", "--app", APP],
    );
    // Assert
    assert_eq!(longer.code, 64, "{}", longer.messages);
    assert_eq!(unreadable.code, 64, "{}", unreadable.messages);
    assert!(home.calls().is_empty());
}

const DOWNLOAD: &str =
    "/download/androidpublisher/v3/applications/com.example.app/generatedApks/12/downloads";
const APKS: &str = "/androidpublisher/v3/applications/com.example.app/edits/e1/apks/12";
const COMMIT: &str = "e1:commit?changesInReviewBehavior=ERROR_IF_IN_REVIEW";

/// A listing of the APKs generated for version code 12, one signing key per download id.
fn keys(ids: &[&str]) -> serde_json::Value {
    json!({"generatedApks": ids.iter().map(|id| json!({"generatedUniversalApk": {"downloadId": id}})).collect::<Vec<_>>()})
}

/// Scripts the bytes of a download.
fn bytes(home: &Home, status: u16, body: &[u8]) {
    home.transport.then(Response {
        status,
        headers: Vec::new(),
        body: body.to_vec(),
    });
}

fn out_of(home: &Home) -> std::path::PathBuf {
    home.dir.path().join("app.apk")
}

#[test]
fn builds_download_streams_the_universal_apk_to_the_file_when_asked() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, keys(&["u1"]));
    bytes(&home, 200, b"APK BYTES");
    let out = out_of(&home);
    let shown = out.to_str().unwrap();
    // Act
    let ran = run(
        &home,
        &[
            "builds", "download", "12", "--out", shown, "--app", APP, "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            "GET /androidpublisher/v3/applications/com.example.app/generatedApks/12".to_owned(),
            format!("GET {DOWNLOAD}/u1:download?alt=media"),
        ]
    );
    assert_eq!(std::fs::read(&out).unwrap(), b"APK BYTES");
    assert_eq!(
        ran.json(),
        json!({"packageName": APP, "versionCode": 12, "downloadId": "u1", "out": shown, "bytes": 9})
    );
}

#[test]
fn builds_download_uses_the_given_download_id_when_one_is_passed() {
    // Arrange
    let home = Home::new(&[]).with_play();
    bytes(&home, 200, b"APK");
    let out = out_of(&home);
    // Act
    let ran = run(
        &home,
        &[
            "builds",
            "download",
            "12",
            "--out",
            out.to_str().unwrap(),
            "--download-id",
            "u2",
            "--app",
            APP,
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!("GET {DOWNLOAD}/u2:download?alt=media")]
    );
}

#[test]
fn builds_download_leaves_no_file_when_the_download_is_refused() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, keys(&["u1"]));
    home.answer(403, json!({"error": {"status": "PERMISSION_DENIED"}}));
    let out = out_of(&home);
    // Act
    let ran = run(
        &home,
        &[
            "builds",
            "download",
            "12",
            "--out",
            out.to_str().unwrap(),
            "--app",
            APP,
        ],
    );
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(!out.exists());
    let leftovers: Vec<_> = std::fs::read_dir(home.dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .filter(|name| name.to_string_lossy().contains("apk"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn builds_download_sends_nothing_when_the_out_file_exists() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let out = home.file("app.apk", "mine");
    let shown = out.to_str().unwrap();
    // Act
    let ran = run(
        &home,
        &["builds", "download", "12", "--out", shown, "--app", APP],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[usage] {shown} exists \u{2014} choose another path"
        )),
        "{}",
        ran.messages
    );
    assert!(home.calls().is_empty());
    assert_eq!(std::fs::read(&out).unwrap(), b"mine");
}

#[test]
fn builds_download_asks_for_a_download_id_when_two_signing_keys_have_apks() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, keys(&["u1", "u2"]));
    let out = out_of(&home);
    // Act
    let ran = run(
        &home,
        &[
            "builds",
            "download",
            "12",
            "--out",
            out.to_str().unwrap(),
            "--app",
            APP,
        ],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[usage] version code 12 has APKs for 2 signing keys \u{2014} pass --download-id \
             (see droidless builds show 12)"
        ),
        "{}",
        ran.messages
    );
    assert_eq!(home.calls().len(), 1);
    assert!(!out.exists());
}

#[test]
fn builds_download_is_exit_20_when_no_signing_key_has_a_universal_apk_yet() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({"generatedApks": [{"certificateSha256Hash": "ab"}]}),
    );
    let out = out_of(&home);
    // Act
    let ran = run(
        &home,
        &[
            "builds",
            "download",
            "12",
            "--out",
            out.to_str().unwrap(),
            "--app",
            APP,
        ],
    );
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[account] version code 12 has no universal APK yet \u{2014} run droidless builds wait 12"
        ),
        "{}",
        ran.messages
    );
}

/// A home that uploads `content` as `mapping.txt` into the edit `e1`.
fn uploading(content: &str) -> (Home, String) {
    let home = Home::new(&[]).with_play();
    let file = home.file("mapping.txt", content);
    home.edit("e1");
    home.answer(
        200,
        json!({"deobfuscationFile": {"symbolType": "proguard"}}),
    );
    home.answer(200, json!({"id": "e1"}));
    (home, file.to_str().unwrap().to_owned())
}

#[test]
fn builds_symbols_upload_sends_the_mapping_file_and_commits_when_given_one() {
    // Arrange
    let (home, file) = uploading("a -> b");
    // Act
    let ran = run(
        &home,
        &[
            "builds", "symbols", "upload", "12", "--file", &file, "--app", APP, "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("POST /upload{APKS}/deobfuscationFiles/proguard?uploadType=media"),
            format!("POST {EDITS}/{COMMIT}"),
        ]
    );
    let sent = home.transport.sent();
    let upload = sent
        .iter()
        .find(|request| request.url.path().starts_with("/upload"))
        .unwrap();
    match &upload.body {
        Body::Bytes {
            content_type,
            bytes,
        } => {
            assert_eq!(content_type, "application/octet-stream");
            assert_eq!(bytes, b"a -> b");
        }
        other => panic!("not the file: {other:?}"),
    }
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP, "versionCode": 12, "type": "proguard", "file": file,
            "bytes": 6, "dryRun": false, "committed": true,
        })
    );
}

#[test]
fn builds_symbols_upload_names_native_code_on_the_wire_when_the_type_is_native_code() {
    // Arrange
    let (home, file) = uploading("symbols");
    // Act
    let ran = run(
        &home,
        &[
            "builds",
            "symbols",
            "upload",
            "12",
            "--file",
            &file,
            "--type",
            "native-code",
            "--app",
            APP,
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls()[1],
        format!("POST /upload{APKS}/deobfuscationFiles/nativeCode?uploadType=media")
    );
    assert_eq!(ran.json()["type"], "native-code");
}

#[test]
fn builds_symbols_upload_opens_no_edit_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let file = home.file("mapping.txt", "a -> b");
    let shown = file.to_str().unwrap();
    // Act
    let ran = run(
        &home,
        &[
            "builds",
            "symbols",
            "upload",
            "12",
            "--file",
            shown,
            "--app",
            APP,
            "--dry-run",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.calls().is_empty());
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP, "versionCode": 12, "type": "proguard", "file": shown,
            "bytes": 6, "dryRun": true, "committed": false,
        })
    );
}

#[test]
fn builds_symbols_upload_is_exit_10_when_the_file_is_missing() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let file = home.dir.path().join("missing.txt");
    // Act
    let ran = run(
        &home,
        &[
            "builds",
            "symbols",
            "upload",
            "12",
            "--file",
            file.to_str().unwrap(),
            "--app",
            APP,
        ],
    );
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(home.calls().is_empty());
}

#[test]
fn builds_commands_are_exit_23_and_send_nothing_when_the_vault_is_locked_under_no_input() {
    // Arrange
    let home = Home::new(&[PASS]).with_locked_play();
    let mapping = home.file("mapping.txt", "a -> b\n").display().to_string();
    let out = home.dir.path().join("app.apk").display().to_string();
    let commands: [&[&str]; 5] = [
        &["builds", "list", "--app", APP],
        &["builds", "show", "7", "--app", APP],
        &["builds", "wait", "7", "--app", APP],
        &["builds", "download", "7", "--out", &out, "--app", APP],
        &[
            "builds", "symbols", "upload", "7", "--file", &mapping, "--app", APP,
        ],
    ];
    // Act
    let wrong = home.not_refused_to_ask(&commands);
    // Assert
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(home.asker.asked().is_empty());
    assert!(home.transport.sent().is_empty());
}
