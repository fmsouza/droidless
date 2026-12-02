//! The native tools a project's type needs besides the SDK and the JDK (M8 D12): `prepare` checks
//! them, `setup` reports them.

use std::path::Path;
use std::time::Duration;

use droidless_core::{Command, EnvPolicy, Error, ProcessRunner, Result, Stage, Streams};
use droidless_manifest::ProjectType;
use serde::Serialize;

use crate::node::{JsManager, nearest_manager};

/// How long a tool may take to say its version.
const VERSION_TIMEOUT: Duration = Duration::from_secs(30);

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
/// `runner`. A `gradle` project needs none; a `react-native` one `node` (its install, prebuild and
/// Gradle's bundling all run it), and `corepack` when its lockfile is pnpm's or yarn's (D12); the
/// rows of tauri and cargo come with their tasks.
#[must_use]
pub fn tool_report(
    kind: ProjectType,
    project: &Path,
    runner: &dyn ProcessRunner,
) -> Vec<ToolStatus> {
    match kind {
        ProjectType::ReactNative => {
            let mut rows = vec![asked(runner, "node", "install Node.js 22 or later")];
            if nearest_manager(project).is_some_and(|manager| manager != JsManager::Npm) {
                rows.push(asked(
                    runner,
                    "corepack",
                    "install it with npm install -g corepack, or use Node.js 24",
                ));
            }
            rows
        }
        ProjectType::Gradle | ProjectType::Tauri | ProjectType::Cargo => Vec::new(),
    }
}

/// `name --version` through `runner`: found when it ran and exited 0, its first line the version;
/// else not found, with `fix`.
fn asked(runner: &dyn ProcessRunner, name: &str, fix: &str) -> ToolStatus {
    let command = Command::new(name)
        .arg("--version")
        .env_policy(EnvPolicy::Tool)
        .streams(Streams::Captured)
        .timeout(VERSION_TIMEOUT);
    match runner.run(&command) {
        Ok(output) if output.status == 0 => ToolStatus {
            name: name.to_owned(),
            found: true,
            version: String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map(str::to_owned),
            fix: None,
        },
        _ => ToolStatus {
            name: name.to_owned(),
            found: false,
            version: None,
            fix: Some(fix.to_owned()),
        },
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
