use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use droidless_testkit::FakeClock;
use serde_json::{Value, json};

use crate::home::{Home, PASS, Ran};

const APP: &str = "com.example.app";
const EDITS: &str = "/androidpublisher/v3/applications/com.example.app/edits";

/// A home whose edit `e1` holds bundle 42, APK 7 and a release of 41, then deletes the edit.
fn holding_42() -> Home {
    let home = Home::new(&[]).with_play();
    home.edit("e1");
    home.answer(200, json!({"bundles": [{"versionCode": 42}]}));
    home.answer(200, json!({"apks": [{"versionCode": 7}]}));
    home.answer(
        200,
        json!({"tracks": [{"track": "internal", "releases": [{"versionCodes": ["41"]}]}]}),
    );
    home.empty(204);
    home
}

fn run(home: &Home, project: &std::path::Path, extra: &[&str]) -> Ran {
    let path = project.display().to_string();
    let mut args = vec!["next-build", "--app", APP, "--project", &path];
    args.extend_from_slice(extra);
    home.run(&args, false)
}

#[test]
fn next_build_prints_the_highest_on_play_plus_one_when_build_is_next() {
    // Arrange
    let home = holding_42();
    let project = home.project(&[("droidless.yml", b"build: next\n")]);
    // Act
    let ran = run(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "43\n");
}

#[test]
fn next_build_gives_a_dated_code_from_the_clock_when_build_is_dated() {
    // Arrange
    let home = holding_42();
    let project = home.project(&[("droidless.yml", b"build: dated\n")]);
    let mut seams = home.seams();
    seams.clock = Arc::new(FakeClock::at(
        UNIX_EPOCH + Duration::from_secs(1_796_126_400),
    ));
    let path = project.display().to_string();
    // Act
    let ran = home.run_seams(
        &["next-build", "--app", APP, "--project", &path],
        false,
        "",
        seams,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "26120101\n");
}

#[test]
fn next_build_is_exit_13_when_the_fixed_build_is_not_above_play() {
    // Arrange
    let home = holding_42();
    let project = home.project(&[("droidless.yml", b"build: 42\n")]);
    // Act
    let ran = run(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 13, "{}", ran.messages);
    assert!(ran.messages.contains("[check]"), "{}", ran.messages);
    assert_eq!(ran.out, "");
}

#[test]
fn next_build_deletes_its_edit_when_done() {
    // Arrange
    let home = holding_42();
    let project = home.project(&[]);
    // Act
    let ran = run(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls().last().map(String::as_str),
        Some(format!("DELETE {EDITS}/e1").as_str())
    );
}

#[test]
fn next_build_names_the_package_the_code_and_the_scheme_when_in_json_mode() {
    // Arrange
    let home = holding_42();
    let project = home.project(&[("droidless.yml", b"build: next\n")]);
    // Act
    let ran = run(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let document: Value = serde_json::from_str(&ran.out).unwrap();
    assert_eq!(
        document,
        json!({
            "packageName": APP,
            "versionCode": 43,
            "highestOnPlay": 42,
            "scheme": "next",
        })
    );
}

#[test]
fn next_build_has_a_null_highest_when_play_holds_nothing() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.edit("e1");
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    home.empty(204);
    let project = home.project(&[]);
    // Act
    let ran = run(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let document: Value = serde_json::from_str(&ran.out).unwrap();
    assert_eq!(document["versionCode"], 1);
    assert_eq!(document["highestOnPlay"], Value::Null);
}

#[test]
fn next_build_reads_the_package_from_the_overlay_when_config_is_given() {
    // Arrange
    let home = holding_42();
    home.project(&[]);
    let overlay = home.overlay(
        "app",
        "type: gradle\npackage: com.example.app\nsource: ../project\n",
        &[],
    );
    let file = overlay.display().to_string();
    // Act
    let ran = home.run(&["--config", &file, "--json", "next-build"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["packageName"], APP);
    assert_eq!(ran.json()["versionCode"], 43);
    assert!(home.calls()[0].contains(EDITS), "{:?}", home.calls());
}

#[test]
fn next_build_is_exit_23_and_sends_nothing_when_the_vault_is_locked_under_no_input() {
    // Arrange
    let home = Home::new(&[PASS]).with_locked_play();
    let commands: [&[&str]; 1] = [&["next-build", "--app", APP]];
    // Act
    let wrong = home.not_refused_to_ask(&commands);
    // Assert
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(home.asker.asked().is_empty());
    assert!(home.transport.sent().is_empty());
}
