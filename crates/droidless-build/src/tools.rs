//! The native tools a project's type needs besides the SDK and the JDK (M8 D12): `prepare` checks
//! them, `setup` reports them.

use std::path::{Path, PathBuf};
use std::time::Duration;

use droidless_core::{Command, EnvPolicy, Error, ProcessRunner, Result, Stage, Streams, fs};
use droidless_manifest::ProjectType;
use serde::Serialize;

use crate::cargo::{Abi, DEFAULT_ABIS};
use crate::node::{JsManager, names_tauri_cli, nearest_manager};
use crate::tauri::{NO_CLI, NO_CLI_FIX, SRC_TAURI, TAURI_TARGETS};

/// How long a tool may take to say its version.
const VERSION_TIMEOUT: Duration = Duration::from_secs(30);
/// What is wrong, and its fix, when cargo-ndk does not answer (D12).
const NO_CARGO_NDK: &str = "cargo-ndk is not installed";
const NO_CARGO_NDK_FIX: &str = "run cargo install cargo-ndk --locked";

/// One tool of the report: whether it answered, the version it gave, and what to do when it did
/// not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ToolStatus {
    pub name: String,
    pub found: bool,
    pub version: Option<String>,
    pub fix: Option<String>,
    /// What [`require_tools`] says is wrong when it is not `<name> is not on PATH`; the report's
    /// JSON leaves it out.
    #[serde(skip)]
    pub cause: Option<String>,
}

/// Where the tool questions of a project are asked (D12).
#[derive(Debug, Clone, Copy)]
pub struct Probe<'a> {
    /// The project whose files say which tools it needs: its `package.json`, its lockfile and its
    /// `src-tauri/`.
    pub files: &'a Path,
    /// The directory the version questions run in, whose Rust toolchain file chooses the
    /// toolchain cargo and rustup answer for.
    pub cwd: &'a Path,
}

impl<'a> Probe<'a> {
    /// The project at `project`, asked where it is.
    #[must_use]
    pub fn at(project: &'a Path) -> Self {
        Self {
            files: project,
            cwd: project,
        }
    }
}

/// The files that pin a Rust toolchain, as rustup looks for them in a directory.
const TOOLCHAIN_FILES: [&str; 2] = ["rust-toolchain.toml", "rust-toolchain"];

/// Where the version questions of an overlay's project run before a prepare has made it in the
/// work copy, at `work` (D3, D12): in the source's copy of it, `files`, when a Rust toolchain file
/// in it, in its `src-tauri/` or in a directory above it up to `source` pins the toolchain, since
/// the sync copies that file; else in the nearest directory above `work` that exists, whose
/// ancestors are the work copy's, and so choose the toolchain the work copy will get. Never in
/// `work` itself, where no command can start.
#[must_use]
pub fn unprepared_cwd(files: &Path, source: &Path, work: &Path) -> PathBuf {
    let pinned = std::iter::once(files.join(SRC_TAURI))
        .chain(
            files
                .ancestors()
                .take_while(|dir| dir.starts_with(source))
                .map(Path::to_path_buf),
        )
        .any(|dir| {
            TOOLCHAIN_FILES
                .iter()
                .any(|name| fs::exists(&dir.join(name)))
        });
    if pinned {
        return files.to_path_buf();
    }
    work.ancestors()
        .find(|dir| fs::is_dir(dir))
        .map_or_else(|| files.to_path_buf(), Path::to_path_buf)
}

/// The tools `kind` needs in the project `probe` asks about, each asked for its version through
/// `runner` (D12). A `gradle` project needs none; a `react-native` one `node` (its install,
/// prebuild and Gradle's bundling all run it), and `corepack` when its lockfile is pnpm's or
/// yarn's; a `tauri` one the same when it has a JavaScript side, its CLI as the prepare chooses
/// it, and, when `rustup` answers, the four Rust targets Tauri builds; a `cargo` one the rows of
/// [`cargo_tool_report`] for [`DEFAULT_ABIS`], which a project's `cargo.abis` replaces there.
#[must_use]
pub fn tool_report(
    kind: ProjectType,
    probe: Probe<'_>,
    runner: &dyn ProcessRunner,
) -> Vec<ToolStatus> {
    match kind {
        ProjectType::ReactNative => js_rows(runner, probe.files),
        ProjectType::Tauri => {
            let mut rows = if nearest_manager(probe.files).is_some() {
                js_rows(runner, probe.files)
            } else {
                Vec::new()
            };
            rows.push(tauri_cli_row(runner, probe));
            let crate_dir = probe.cwd.join(SRC_TAURI);
            let dir = if fs::is_dir(&crate_dir) {
                crate_dir.as_path()
            } else {
                probe.cwd
            };
            rows.extend(targets_row(runner, dir, &TAURI_TARGETS));
            rows
        }
        ProjectType::Cargo => cargo_tool_report(&DEFAULT_ABIS, probe, runner),
        ProjectType::Gradle => Vec::new(),
    }
}

/// The tools a `cargo` project building `abis` needs (D11, D12): cargo-ndk, asked for its
/// version in `probe.cwd`, and, when `rustup` answers there, the Rust target of each ABI.
#[must_use]
pub fn cargo_tool_report(
    abis: &[Abi],
    probe: Probe<'_>,
    runner: &dyn ProcessRunner,
) -> Vec<ToolStatus> {
    let mut command = Command::new("cargo")
        .arg("ndk")
        .arg("--version")
        .env_policy(EnvPolicy::Tool)
        .streams(Streams::Captured)
        .timeout(VERSION_TIMEOUT);
    command.cwd = Some(probe.cwd.to_path_buf());
    let mut row = answered(runner, "cargo-ndk", &command, NO_CARGO_NDK_FIX);
    if !row.found {
        row.cause = Some(NO_CARGO_NDK.to_owned());
    }
    let targets: Vec<&str> = abis.iter().map(|abi| abi.triple()).collect();
    std::iter::once(row)
        .chain(targets_row(runner, probe.cwd, &targets))
        .collect()
}

/// `node`, and `corepack` when the nearest lockfile is pnpm's or yarn's.
fn js_rows(runner: &dyn ProcessRunner, project: &Path) -> Vec<ToolStatus> {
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

/// Tauri's CLI, as the prepare chooses it (D10): `@tauri-apps/cli`, found without running
/// anything, when the app's `package.json` names it (its install brings it); else `cargo tauri`,
/// asked for its version in `probe.cwd`.
fn tauri_cli_row(runner: &dyn ProcessRunner, probe: Probe<'_>) -> ToolStatus {
    if names_tauri_cli(probe.files) {
        return ToolStatus {
            name: "@tauri-apps/cli".to_owned(),
            found: true,
            version: None,
            fix: None,
            cause: None,
        };
    }
    let mut command = Command::new("cargo")
        .arg("tauri")
        .arg("--version")
        .env_policy(EnvPolicy::Tool)
        .streams(Streams::Captured)
        .timeout(VERSION_TIMEOUT);
    command.cwd = Some(probe.cwd.to_path_buf());
    let mut row = answered(runner, "cargo tauri", &command, NO_CLI_FIX);
    if !row.found {
        row.cause = Some(NO_CLI.to_owned());
    }
    row
}

/// Whether `rustup target list --installed`, run in `dir` (whose `rust-toolchain.toml` chooses
/// the toolchain), holds `targets`; none when rustup does not answer, as with a Rust that rustup
/// did not install.
fn targets_row(runner: &dyn ProcessRunner, dir: &Path, targets: &[&str]) -> Option<ToolStatus> {
    let mut command = Command::new("rustup")
        .arg("target")
        .arg("list")
        .arg("--installed")
        .env_policy(EnvPolicy::Tool)
        .streams(Streams::Captured)
        .timeout(VERSION_TIMEOUT);
    command.cwd = Some(dir.to_path_buf());
    let output = runner
        .run(&command)
        .ok()
        .filter(|output| output.status == 0)?;
    let listed = String::from_utf8_lossy(&output.stdout);
    let have: Vec<&str> = listed.lines().map(str::trim).collect();
    let absent: Vec<&str> = targets
        .iter()
        .copied()
        .filter(|target| !have.contains(target))
        .collect();
    let found = absent.is_empty();
    let named = absent.join(" ");
    Some(ToolStatus {
        name: "rust targets".to_owned(),
        found,
        version: None,
        fix: (!found).then(|| format!("run rustup target add {named}")),
        cause: (!found).then(|| format!("the Rust targets {named} are not installed")),
    })
}

/// `name --version` through `runner`: found when it ran and exited 0, its first line the version;
/// else not found, with `fix`.
fn asked(runner: &dyn ProcessRunner, name: &str, fix: &str) -> ToolStatus {
    let command = Command::new(name)
        .arg("--version")
        .env_policy(EnvPolicy::Tool)
        .streams(Streams::Captured)
        .timeout(VERSION_TIMEOUT);
    answered(runner, name, &command, fix)
}

/// The row `name` of `command`, a version question, run through `runner`: found when it ran and
/// exited 0, its first line the version; else not found, with `fix`.
fn answered(runner: &dyn ProcessRunner, name: &str, command: &Command, fix: &str) -> ToolStatus {
    match runner.run(command) {
        Ok(output) if output.status == 0 => ToolStatus {
            name: name.to_owned(),
            found: true,
            version: String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map(str::to_owned),
            fix: None,
            cause: None,
        },
        _ => ToolStatus {
            name: name.to_owned(),
            found: false,
            version: None,
            fix: Some(fix.to_owned()),
            cause: None,
        },
    }
}

/// Checks that every tool of `report` was found.
///
/// # Errors
///
/// Fails in the `prepare` stage, naming the first tool that was not found, or what its row says
/// is wrong, and its fix.
pub fn require_tools(report: &[ToolStatus]) -> Result<()> {
    let Some(missing) = report.iter().find(|status| !status.found) else {
        return Ok(());
    };
    let cause = missing
        .cause
        .clone()
        .unwrap_or_else(|| format!("{} is not on PATH", missing.name));
    Err(Error::new(Stage::Prepare, cause).with_fix(
        missing
            .fix
            .clone()
            .unwrap_or_else(|| format!("install {}", missing.name)),
    ))
}

#[cfg(test)]
#[path = "tools_test.rs"]
mod tests;
