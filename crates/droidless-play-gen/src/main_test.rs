use std::ffi::OsString;

use droidless_core::{OsRandom, Stage, fs};

use super::*;

fn args(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

#[test]
fn run_is_a_usage_error_when_given_an_unknown_command() {
    // Arrange
    let words = args(&["build", "a", "b"]);
    // Act
    let error = run(&words, &OsRandom).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Usage);
    assert!(
        error.to_string().contains("generate <document> <out-dir>"),
        "{error}"
    );
}

#[test]
fn run_writes_the_generated_files_when_given_generate() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let document = dir.path().join("api.json");
    let out = dir.path().join("generated");
    let text = r#"{"name":"androidpublisher","rootUrl":"https://androidpublisher.googleapis.com/","schemas":{},"resources":{}}"#;
    fs::write_atomic(&document, text.as_bytes(), &OsRandom).unwrap();
    let words = vec![
        OsString::from("generate"),
        document.into_os_string(),
        out.clone().into_os_string(),
    ];
    // Act
    run(&words, &OsRandom).unwrap();
    // Assert
    let module = String::from_utf8(fs::read(&out.join("mod.rs")).unwrap()).unwrap();
    assert!(module.starts_with(&profile::PUBLISHER.header()), "{module}");
}

#[test]
fn run_reports_a_difference_when_drift_finds_one() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let pinned = dir.path().join("pinned.json");
    let live = dir.path().join("live.json");
    let summary = dir.path().join("summary.md");
    fs::write_atomic(&pinned, br#"{"revision":"1","schemas":{}}"#, &OsRandom).unwrap();
    fs::write_atomic(
        &live,
        br#"{"revision":"2","schemas":{"Track":{}}}"#,
        &OsRandom,
    )
    .unwrap();
    let words = vec![
        OsString::from("drift"),
        pinned.into_os_string(),
        live.into_os_string(),
        OsString::from("--summary"),
        summary.clone().into_os_string(),
    ];
    // Act
    let outcome = run(&words, &OsRandom).unwrap();
    // Assert
    assert_eq!(outcome, Outcome::Differs);
    assert!(fs::read(&summary).is_ok());
}

#[test]
fn run_reports_done_when_drift_finds_the_documents_equal() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let pinned = dir.path().join("pinned.json");
    let live = dir.path().join("live.json");
    let summary = dir.path().join("summary.md");
    fs::write_atomic(&pinned, br#"{"revision":"1","schemas":{}}"#, &OsRandom).unwrap();
    fs::write_atomic(&live, br#"{"revision":"2","schemas":{}}"#, &OsRandom).unwrap();
    let words = vec![
        OsString::from("drift"),
        pinned.into_os_string(),
        live.into_os_string(),
        OsString::from("--summary"),
        summary.into_os_string(),
    ];
    // Act
    let outcome = run(&words, &OsRandom).unwrap();
    // Assert
    assert_eq!(outcome, Outcome::Done);
}
