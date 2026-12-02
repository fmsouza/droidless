use droidless_manifest::ProjectType;
use droidless_testkit::ScriptedProcessRunner;

use super::*;

fn row(name: &str, found: bool, fix: Option<&str>) -> ToolStatus {
    ToolStatus {
        name: name.to_owned(),
        found,
        version: found.then(|| "1.0.0".to_owned()),
        fix: fix.map(str::to_owned),
    }
}

#[test]
fn tool_report_is_empty_and_runs_nothing_when_the_type_is_gradle() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    let runner = ScriptedProcessRunner::new();

    // Act
    let report = tool_report(ProjectType::Gradle, project.path(), &runner);

    // Assert
    assert!(report.is_empty());
    assert!(runner.ran().is_empty());
}

#[test]
fn require_tools_passes_when_every_tool_is_found() {
    // Arrange
    let report = [row("node", true, None)];

    // Act
    let checked = require_tools(&report);

    // Assert
    assert!(checked.is_ok());
}

#[test]
fn require_tools_is_exit_19_naming_the_first_missing_tool_when_two_are_missing() {
    // Arrange
    let report = [
        row("node", true, None),
        row(
            "corepack",
            false,
            Some("install it with npm install -g corepack, or use Node.js 24"),
        ),
        row("other", false, Some("install it")),
    ];

    // Act
    let error = require_tools(&report).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        "[prepare] corepack is not on PATH — install it with npm install -g corepack, or use \
         Node.js 24"
    );
}

#[test]
fn tool_status_serializes_its_four_fields_when_shown_as_json() {
    // Arrange
    let status = row("node", true, None);

    // Act
    let json = serde_json::to_value(&status).unwrap();

    // Assert
    assert_eq!(
        json,
        serde_json::json!({"name": "node", "found": true, "version": "1.0.0", "fix": null})
    );
}
