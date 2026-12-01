use droidless_core::{OsRandom, Stage, fs};

use super::*;

#[test]
fn canonical_sorts_keys_and_ends_with_a_newline_when_written() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("live.json");
    let output = dir.path().join("pinned.json");
    let unsorted = br#"{"rootUrl":"https://androidpublisher.googleapis.com/","schemas":{"Track":{"type":"object","id":"Track"},"AppEdit":{"id":"AppEdit","type":"object"}},"kind":"discovery#restDescription"}"#;
    fs::write_atomic(&input, unsorted, &OsRandom).unwrap();
    // Act
    canonical(&input, &output, &OsRandom).unwrap();
    // Assert
    let text = String::from_utf8(fs::read(&output).unwrap()).unwrap();
    let expected = r#"{
  "kind": "discovery#restDescription",
  "rootUrl": "https://androidpublisher.googleapis.com/",
  "schemas": {
    "AppEdit": {
      "id": "AppEdit",
      "type": "object"
    },
    "Track": {
      "id": "Track",
      "type": "object"
    }
  }
}
"#;
    assert_eq!(text, expected);
}

#[test]
fn canonical_is_an_error_when_the_document_is_not_json() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("live.json");
    let output = dir.path().join("pinned.json");
    fs::write_atomic(&input, b"<html>", &OsRandom).unwrap();
    // Act
    let error = canonical(&input, &output, &OsRandom).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    assert!(error.to_string().contains("not JSON"), "{error}");
    assert!(!fs::exists(&output));
}
