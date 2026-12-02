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

fn version(text: &str) -> droidless_core::Output {
    droidless_core::Output {
        status: 0,
        stdout: text.as_bytes().to_vec().into(),
        stderr: Vec::new().into(),
    }
}

#[test]
fn tool_report_asks_node_alone_when_react_native_installs_with_npm() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("package.json"), "{}").unwrap();
    std::fs::write(project.path().join("package-lock.json"), "{}").unwrap();
    let runner = ScriptedProcessRunner::new().then(version("v24.11.1\n"));

    // Act
    let report = tool_report(ProjectType::ReactNative, project.path(), &runner);

    // Assert
    assert_eq!(
        report,
        [ToolStatus {
            name: "node".to_owned(),
            found: true,
            version: Some("v24.11.1".to_owned()),
            fix: None,
        }]
    );
    let ran = runner.ran();
    assert_eq!(ran.len(), 1);
    assert_eq!(
        std::path::Path::new(&ran[0].program).file_stem().unwrap(),
        "node"
    );
    assert_eq!(ran[0].args, ["--version"]);
}

#[test]
fn tool_report_asks_corepack_too_when_react_native_has_a_pnpm_lockfile() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("package.json"), "{}").unwrap();
    std::fs::write(project.path().join("pnpm-lock.yaml"), "").unwrap();
    let runner = ScriptedProcessRunner::new()
        .then(version("v25.2.0\n"))
        .then(droidless_core::Output {
            status: 127,
            stdout: Vec::new().into(),
            stderr: Vec::new().into(),
        });

    // Act
    let report = tool_report(ProjectType::ReactNative, project.path(), &runner);
    let error = require_tools(&report).unwrap_err();

    // Assert
    assert_eq!(report.len(), 2);
    assert!(report[0].found);
    assert_eq!(report[1].name, "corepack");
    assert!(!report[1].found);
    assert_eq!(
        error.to_string(),
        "[prepare] corepack is not on PATH — install it with npm install -g corepack, or use \
         Node.js 24"
    );
}

#[test]
fn tool_report_marks_node_missing_when_it_cannot_be_run() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    let runner = ScriptedProcessRunner::new();

    // Act
    let report = tool_report(ProjectType::ReactNative, project.path(), &runner);
    let error = require_tools(&report).unwrap_err();

    // Assert
    assert_eq!(report.len(), 1);
    assert!(!report[0].found);
    assert_eq!(report[0].version, None);
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        "[prepare] node is not on PATH — install Node.js 22 or later"
    );
}
