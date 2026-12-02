use droidless_core::{OsRandom, fs};
use serde_json::json;

use super::*;
use crate::model::parse;
use crate::profile::PUBLISHER;

fn fixture() -> Document {
    let document = json!({
        "name": "androidpublisher",
        "rootUrl": "https://androidpublisher.googleapis.com/",
        "schemas": {
            "AppEdit": {
                "id": "AppEdit",
                "type": "object",
                "properties": { "id": { "type": "string" } }
            }
        },
        "resources": {
            "edits": {
                "methods": {
                    "get": {
                        "id": "androidpublisher.edits.get",
                        "httpMethod": "GET",
                        "path": "androidpublisher/v3/applications/{packageName}/edits/{editId}",
                        "parameterOrder": ["packageName", "editId"],
                        "parameters": {
                            "packageName": { "type": "string", "location": "path", "required": true },
                            "editId": { "type": "string", "location": "path", "required": true }
                        },
                        "response": { "$ref": "AppEdit" }
                    }
                }
            },
            "reviews": { "methods": {} }
        }
    });
    parse(document.to_string().as_bytes()).unwrap()
}

const GENERATED: [&str; 5] = ["edits.rs", "mod.rs", "reviews.rs", "shapes.rs", "types.rs"];

#[test]
fn mod_rs_declares_types_shapes_and_each_resource_when_generated() {
    // Arrange
    let document = fixture();
    // Act
    let text = mod_rs(&document, &PUBLISHER);
    // Assert
    assert!(
        text.starts_with(&format!("{}\n", PUBLISHER.header())),
        "{text}"
    );
    for line in [
        "pub mod edits;",
        "pub mod reviews;",
        "pub mod shapes;",
        "pub mod types;",
    ] {
        assert!(text.contains(line), "no `{line}` in:\n{text}");
    }
}

#[test]
fn write_starts_every_file_with_the_generated_header_when_generated() {
    // Arrange
    let document = fixture();
    let dir = tempfile::tempdir().unwrap();
    // Act
    write(&document, dir.path(), &OsRandom).unwrap();
    // Assert
    let header = PUBLISHER.header();
    for name in GENERATED {
        let text = String::from_utf8(fs::read(&dir.path().join(name)).unwrap()).unwrap();
        assert_eq!(
            text.lines().next(),
            Some(header.as_str()),
            "{name}:\n{text}"
        );
    }
}

#[test]
fn write_removes_a_file_it_did_not_generate_when_one_is_left_in_the_directory() {
    // Arrange
    let document = fixture();
    let dir = tempfile::tempdir().unwrap();
    let stray = dir.path().join("old.rs");
    let kept = dir.path().join("notes.txt");
    fs::write_atomic(
        &stray,
        format!("{}\n\n// gone", PUBLISHER.header()).as_bytes(),
        &OsRandom,
    )
    .unwrap();
    fs::write_atomic(&kept, b"kept", &OsRandom).unwrap();
    // Act
    write(&document, dir.path(), &OsRandom).unwrap();
    // Assert
    assert!(!fs::exists(&stray));
    assert!(fs::exists(&kept));
    let names: Vec<String> = fs::list(dir.path())
        .unwrap()
        .iter()
        .filter_map(|path| path.file_name()?.to_str().map(str::to_string))
        .filter(|name| name.ends_with(".rs"))
        .collect();
    assert_eq!(names, GENERATED);
}

#[test]
fn write_keeps_a_rust_file_without_the_header_when_one_is_in_the_directory() {
    // Arrange
    let document = fixture();
    let dir = tempfile::tempdir().unwrap();
    let written_by_hand = dir.path().join("lib.rs");
    fs::write_atomic(&written_by_hand, b"//! Written by hand.\n", &OsRandom).unwrap();
    // Act
    write(&document, dir.path(), &OsRandom).unwrap();
    // Assert
    let text = fs::read(&written_by_hand).unwrap();
    assert_eq!(text, b"//! Written by hand.\n");
}

#[test]
fn write_is_an_error_when_the_document_has_another_root_url() {
    // Arrange
    let document = parse(
        json!({
            "name": "androidpublisher",
            "rootUrl": "https://elsewhere.googleapis.com/",
            "schemas": {},
            "resources": {}
        })
        .to_string()
        .as_bytes(),
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    // Act
    let error = write(&document, dir.path(), &OsRandom).unwrap_err();
    // Assert
    assert_eq!(error.stage(), droidless_core::Stage::Run);
    assert!(
        error
            .to_string()
            .contains("https://elsewhere.googleapis.com/"),
        "{error}"
    );
    assert!(fs::list(dir.path()).unwrap().is_empty());
}

#[test]
fn write_is_an_error_when_a_resource_would_be_named_like_a_generated_module() {
    // Arrange
    let document = parse(
        json!({
            "name": "androidpublisher",
            "rootUrl": "https://androidpublisher.googleapis.com/",
            "schemas": {},
            "resources": { "types": { "methods": {} } }
        })
        .to_string()
        .as_bytes(),
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    // Act
    let error = write(&document, dir.path(), &OsRandom).unwrap_err();
    // Assert
    assert_eq!(error.stage(), droidless_core::Stage::Run);
    assert!(error.to_string().contains("types"), "{error}");
}

fn reporting() -> Document {
    let document = json!({
        "name": "playdeveloperreporting",
        "rootUrl": "https://playdeveloperreporting.googleapis.com/",
        "schemas": {
            "GooglePlayDeveloperReportingV1beta1App": {
                "id": "GooglePlayDeveloperReportingV1beta1App",
                "type": "object",
                "properties": { "packageName": { "type": "string" } }
            }
        },
        "resources": {
            "apps": {
                "methods": {
                    "search": {
                        "id": "playdeveloperreporting.apps.search",
                        "httpMethod": "GET",
                        "path": "v1beta1/apps:search",
                        "response": { "$ref": "GooglePlayDeveloperReportingV1beta1App" }
                    }
                }
            }
        }
    });
    parse(document.to_string().as_bytes()).unwrap()
}

#[test]
fn emit_writes_the_reporting_header_when_the_profile_is_reporting() {
    // Arrange
    let document = reporting();
    let dir = tempfile::tempdir().unwrap();
    // Act
    write(&document, dir.path(), &OsRandom).unwrap();
    // Assert
    for name in ["apps.rs", "mod.rs", "shapes.rs", "types.rs"] {
        let text = String::from_utf8(fs::read(&dir.path().join(name)).unwrap()).unwrap();
        assert_eq!(
            text.lines().next(),
            Some(
                "// @generated by droidless-play-gen from api/playdeveloperreporting-v1beta1.json; do not edit, run just gen-api"
            ),
            "{name}:\n{text}"
        );
    }
    let module = String::from_utf8(fs::read(&dir.path().join("mod.rs")).unwrap()).unwrap();
    assert!(!module.contains("pub mod reporting;"), "{module}");
}

#[test]
fn mod_rs_declares_reporting_when_the_profile_is_publisher() {
    // Arrange
    let document = fixture();
    // Act
    let text = mod_rs(&document, &PUBLISHER);
    // Assert
    let declared: Vec<&str> = text
        .lines()
        .filter(|line| line.starts_with("pub mod "))
        .collect();
    assert_eq!(
        declared,
        [
            "pub mod edits;",
            "pub mod reporting;",
            "pub mod reviews;",
            "pub mod shapes;",
            "pub mod types;",
        ]
    );
}

#[test]
fn write_keeps_a_subdirectory_when_publisher_files_are_written() {
    // Arrange
    let document = fixture();
    let dir = tempfile::tempdir().unwrap();
    let inner = dir.path().join("reporting");
    fs::create_private_dir(&inner).unwrap();
    let nested = inner.join("x.rs");
    let text = format!("{}\n\n// kept", PUBLISHER.header());
    fs::write_atomic(&nested, text.as_bytes(), &OsRandom).unwrap();
    // Act
    write(&document, dir.path(), &OsRandom).unwrap();
    // Assert
    assert!(fs::is_dir(&inner));
    assert_eq!(fs::read(&nested).unwrap(), text.as_bytes());
}

#[test]
fn write_is_an_error_when_a_resource_would_be_named_like_an_own_directory() {
    // Arrange
    let document = parse(
        json!({
            "name": "androidpublisher",
            "rootUrl": "https://androidpublisher.googleapis.com/",
            "schemas": {},
            "resources": { "reporting": { "methods": {} } }
        })
        .to_string()
        .as_bytes(),
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    // Act
    let error = write(&document, dir.path(), &OsRandom).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 2);
    assert!(error.to_string().contains("reporting"), "{error}");
    assert!(fs::list(dir.path()).unwrap().is_empty());
}
