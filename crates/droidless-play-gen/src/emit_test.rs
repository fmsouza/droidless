use droidless_core::{OsRandom, fs};
use serde_json::json;

use super::*;
use crate::model::parse;

fn fixture() -> Document {
    let document = json!({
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
    let text = mod_rs(&document);
    // Assert
    assert!(text.starts_with(&format!("{HEADER}\n")), "{text}");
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
    for name in GENERATED {
        let text = String::from_utf8(fs::read(&dir.path().join(name)).unwrap()).unwrap();
        assert_eq!(text.lines().next(), Some(HEADER), "{name}:\n{text}");
    }
}

#[test]
fn write_removes_a_file_it_did_not_generate_when_one_is_left_in_the_directory() {
    // Arrange
    let document = fixture();
    let dir = tempfile::tempdir().unwrap();
    let stray = dir.path().join("old.rs");
    let kept = dir.path().join("notes.txt");
    fs::write_atomic(&stray, format!("{HEADER}\n\n// gone").as_bytes(), &OsRandom).unwrap();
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
