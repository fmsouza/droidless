use droidless_core::{OsRandom, Stage, fs};
use serde_json::{Value, json};

use super::*;

fn document(revision: &str, methods: &[&str], schemas: Value) -> Value {
    let methods: serde_json::Map<String, Value> = methods
        .iter()
        .map(|id| {
            let name = id.rsplit('.').next().unwrap_or(id).to_owned();
            (name, json!({ "id": id }))
        })
        .collect();
    json!({
        "revision": revision,
        "etag": revision,
        "resources": { "edits": { "methods": methods } },
        "schemas": schemas,
    })
}

#[test]
fn drift_is_none_when_only_the_revision_differs() {
    // Arrange
    let schemas = json!({ "Track": { "properties": { "track": { "type": "string" } } } });
    let pinned = document("20261130", &["androidpublisher.edits.get"], schemas.clone());
    let live = document("20261201", &["androidpublisher.edits.get"], schemas);
    // Act
    let summary = drift(&pinned, &live);
    // Assert
    assert_eq!(summary, None);
}

#[test]
fn drift_names_added_and_removed_methods_when_the_live_document_changed() {
    // Arrange
    let pinned = document(
        "20261130",
        &[
            "androidpublisher.edits.get",
            "androidpublisher.edits.delete",
        ],
        json!({}),
    );
    let live = document(
        "20261201",
        &[
            "androidpublisher.edits.get",
            "androidpublisher.edits.commit",
        ],
        json!({}),
    );
    // Act
    let summary = drift(&pinned, &live).unwrap();
    // Assert
    assert!(summary.contains("20261130"), "{summary}");
    assert!(summary.contains("20261201"), "{summary}");
    assert!(
        summary.contains("- `androidpublisher.edits.commit`"),
        "{summary}"
    );
    assert!(
        summary.contains("- `androidpublisher.edits.delete`"),
        "{summary}"
    );
    assert!(
        summary.contains(
            "Run just pin-api, review the diff of api/ and the generated code, and open a pull request."
        ),
        "{summary}"
    );
}

#[test]
fn drift_names_a_changed_schema_when_a_property_was_added() {
    // Arrange
    let pinned = document(
        "20261130",
        &[],
        json!({ "Track": { "properties": { "track": { "type": "string" } } } }),
    );
    let live = document(
        "20261201",
        &[],
        json!({ "Track": { "properties": {
            "track": { "type": "string" },
            "releases": { "type": "array" },
        } } }),
    );
    // Act
    let summary = drift(&pinned, &live).unwrap();
    // Assert
    assert!(summary.contains("- `Track`: +releases"), "{summary}");
}

#[test]
fn drift_lists_schema_changes_when_schemas_were_added_removed_and_edited() {
    // Arrange
    let pinned = document(
        "20261130",
        &[],
        json!({
            "Old": { "properties": {} },
            "Track": { "properties": { "a": { "type": "string" }, "b": { "type": "string" } } },
        }),
    );
    let live = document(
        "20261201",
        &[],
        json!({
            "New": { "properties": {} },
            "Track": { "properties": { "a": { "type": "integer" }, "c": { "type": "string" } } },
        }),
    );
    // Act
    let summary = drift(&pinned, &live).unwrap();
    // Assert
    assert!(summary.contains("- `New`"), "{summary}");
    assert!(summary.contains("- `Old`"), "{summary}");
    assert!(summary.contains("- `Track`: +c, -b, ~a"), "{summary}");
}

#[test]
fn compare_files_writes_the_summary_when_the_documents_differ() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let pinned = dir.path().join("pinned.json");
    let live = dir.path().join("live.json");
    let summary = dir.path().join("summary.md");
    let first = document("20261130", &[], json!({}));
    let second = document("20261201", &["androidpublisher.edits.get"], json!({}));
    fs::write_atomic(&pinned, first.to_string().as_bytes(), &OsRandom).unwrap();
    fs::write_atomic(&live, second.to_string().as_bytes(), &OsRandom).unwrap();
    // Act
    let differs = compare_files(&pinned, &live, &summary, &OsRandom).unwrap();
    // Assert
    assert!(differs);
    let text = String::from_utf8(fs::read(&summary).unwrap()).unwrap();
    assert!(text.contains("androidpublisher.edits.get"), "{text}");
}

#[test]
fn compare_files_leaves_no_summary_when_the_documents_match_but_for_the_revision() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let pinned = dir.path().join("pinned.json");
    let live = dir.path().join("live.json");
    let summary = dir.path().join("summary.md");
    fs::write_atomic(
        &pinned,
        document("20261130", &[], json!({})).to_string().as_bytes(),
        &OsRandom,
    )
    .unwrap();
    fs::write_atomic(
        &live,
        document("20261201", &[], json!({})).to_string().as_bytes(),
        &OsRandom,
    )
    .unwrap();
    // Act
    let differs = compare_files(&pinned, &live, &summary, &OsRandom).unwrap();
    // Assert
    assert!(!differs);
    assert!(fs::read(&summary).is_err());
}

#[test]
fn compare_files_is_a_run_error_naming_the_file_when_a_document_is_not_json() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let pinned = dir.path().join("pinned.json");
    let live = dir.path().join("live.json");
    let summary = dir.path().join("summary.md");
    fs::write_atomic(&pinned, b"{}", &OsRandom).unwrap();
    fs::write_atomic(&live, b"<html>not json", &OsRandom).unwrap();
    // Act
    let error = compare_files(&pinned, &live, &summary, &OsRandom).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    assert!(
        error.to_string().contains("live.json is not JSON"),
        "{error}"
    );
}

#[test]
fn drift_puts_the_revisions_in_backticks_when_the_documents_differ() {
    // Arrange
    let pinned = document("20261130", &[], json!({}));
    let live = document("@everyone", &["androidpublisher.edits.get"], json!({}));
    // Act
    let summary = drift(&pinned, &live).unwrap();
    // Assert
    assert!(
        summary.contains("- Live revision: `@everyone`"),
        "{summary}"
    );
    assert!(
        summary.contains("- Pinned revision: `20261130`"),
        "{summary}"
    );
}

#[test]
fn drift_names_the_document_when_the_live_document_changed() {
    // Arrange
    let mut pinned = document(
        "20261130",
        &["playdeveloperreporting.apps.search"],
        json!({}),
    );
    pinned["name"] = json!("playdeveloperreporting");
    pinned["version"] = json!("v1beta1");
    let mut live = document("20261201", &[], json!({}));
    live["name"] = json!("playdeveloperreporting");
    live["version"] = json!("v1beta1");
    // Act
    let summary = drift(&pinned, &live).unwrap();
    // Assert
    assert!(
        summary.contains("\n- Document: `playdeveloperreporting` `v1beta1`\n"),
        "{summary}"
    );
}
