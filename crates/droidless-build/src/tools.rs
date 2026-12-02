//! The native tools a project's type needs besides the SDK and the JDK (M8 D12): `prepare` checks
//! them, `setup` reports them.

use std::path::Path;

use droidless_core::{Error, ProcessRunner, Result, Stage};
use droidless_manifest::ProjectType;
use serde::Serialize;

/// One tool of the report: whether it answered, the version it gave, and what to do when it did
/// not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ToolStatus {
    pub name: String,
    pub found: bool,
    pub version: Option<String>,
    pub fix: Option<String>,
}

/// The tools `kind` needs in the project at `project`, each asked for its version through
/// `runner`. A `gradle` project needs none; the other types' rows come with their tasks.
#[must_use]
pub fn tool_report(
    kind: ProjectType,
    project: &Path,
    runner: &dyn ProcessRunner,
) -> Vec<ToolStatus> {
    // The rows of react-native, tauri and cargo read the project and run their tools.
    let _ = (project, runner);
    match kind {
        ProjectType::Gradle
        | ProjectType::ReactNative
        | ProjectType::Tauri
        | ProjectType::Cargo => Vec::new(),
    }
}

/// Checks that every tool of `report` was found.
///
/// # Errors
///
/// Fails in the `prepare` stage, naming the first tool that was not found and its fix.
pub fn require_tools(report: &[ToolStatus]) -> Result<()> {
    let Some(missing) = report.iter().find(|status| !status.found) else {
        return Ok(());
    };
    Err(
        Error::new(Stage::Prepare, format!("{} is not on PATH", missing.name)).with_fix(
            missing
                .fix
                .clone()
                .unwrap_or_else(|| format!("install {}", missing.name)),
        ),
    )
}

#[cfg(test)]
#[path = "tools_test.rs"]
mod tests;
