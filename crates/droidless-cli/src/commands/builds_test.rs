use std::time::Duration;

use serde_json::json;

use crate::home::{Home, Ran};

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
    let home = Home::new(&[]).with_play();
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
    let mut calls = vec![format!("GET {GENERATED}"); 3];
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
    let home = Home::new(&[]).with_play();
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
    assert_eq!(home.calls(), vec![format!("GET {GENERATED}"); 3]);
    assert_eq!(
        home.sleeper.slept(),
        [Duration::from_secs(30), Duration::from_secs(30)]
    );
}

#[test]
fn builds_wait_fails_at_once_when_play_refuses_other_than_with_404() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        403,
        json!({"error": {"code": 403, "status": "PERMISSION_DENIED", "message": "x"}}),
    );
    // Act
    let ran = run(&home, &["builds", "wait", "7", "--app", APP]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("GET {GENERATED}")]);
    assert!(home.sleeper.slept().is_empty());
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
