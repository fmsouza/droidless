//! One description for every tool a prepare or a build runs (D5): a [`Tool`] says what runs and
//! where, relative to the prepare's root (the work copy, or the topmost of the project and the JS
//! root); a [`Step`] names it for messages; [`host_command`] runs it on this system.

use std::path::{Component, Path, PathBuf};

use droidless_core::{Command, EnvPolicy, Error, Output, Result, Streams, quoted};
use droidless_sdk::{Jdk, Sdk};

use crate::StageName;

/// The most of a step's `what` an error shows: `prepare.run` text is the user's own.
const MAX_SHOWN: usize = 200;

/// A tool droidless runs: its program and arguments, its directory relative to the prepare's root
/// (never `..`), the variables it needs and whether its output is captured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tool {
    pub program: String,
    pub args: Vec<String>,
    pub dir: PathBuf,
    pub env: Vec<(String, String)>,
    pub capture: bool,
}

/// A tool with what it is for, as messages and errors name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub what: String,
    pub tool: Tool,
}

/// What a tool run on this system gets besides its own: the SDK, the JDK and the NDK it needs,
/// `env:` of `droidless.yml`, and the upload key's names, kept from it.
#[derive(Debug)]
pub struct HostTools<'a> {
    pub sdk: Option<&'a Sdk>,
    pub jdk: Option<&'a Jdk>,
    pub ndk: Option<PathBuf>,
    pub env: &'a [(String, String)],
    pub scrub: Vec<String>,
}

/// The command that runs `tool` on this system in `root`'s `tool.dir`: a tool's environment
/// without secrets or the upload key's names, then `env:`, the SDK, JDK and NDK variables and the
/// tool's own; its output on droidless's stderr unless it is captured.
#[must_use]
pub fn host_command(root: &Path, tool: &Tool, host: &HostTools<'_>) -> Command {
    let mut command = Command::new(tool.program.clone())
        .env_policy(EnvPolicy::Tool)
        .streams(if tool.capture {
            Streams::Captured
        } else {
            Streams::Stderr
        })
        .scrub(host.scrub.iter().cloned());
    command.args.clone_from(&tool.args);
    for (name, value) in host.env {
        command = command.env(name.clone(), value.clone());
    }
    if let Some(sdk) = host.sdk {
        let path = sdk.path.to_string_lossy().into_owned();
        command = command
            .env("ANDROID_HOME", path.clone())
            .env("ANDROID_SDK_ROOT", path);
    }
    if let Some(jdk) = host.jdk {
        command = command.env("JAVA_HOME", jdk.home.to_string_lossy().into_owned());
    }
    if let Some(ndk) = &host.ndk {
        let path = ndk.to_string_lossy().into_owned();
        command = command
            .env("ANDROID_NDK_HOME", path.clone())
            .env("NDK_HOME", path);
    }
    for (name, value) in &tool.env {
        command = command.env(name.clone(), value.clone());
    }
    command.cwd = Some(within(root, &tool.dir));
    command
}

/// `root` with each plain part of `dir`, joined one at a time; a `..`, a root or a prefix is
/// never joined, so a tool's directory stays under the root.
fn within(root: &Path, dir: &Path) -> PathBuf {
    dir.components()
        .filter_map(|part| match part {
            Component::Normal(name) => Some(name),
            _ => None,
        })
        .fold(root.to_path_buf(), |path, name| path.join(name))
}

/// The error for a step of `stage` that exited with `status`.
#[must_use]
pub fn step_failed(stage: StageName, what: &str, status: i32) -> Error {
    Error::new(
        stage.error_stage(),
        format!("{} failed with exit {status}", quoted(what, MAX_SHOWN)),
    )
    .with_fix(format!(
        "read its output above, fix it, then run droidless run --from {}",
        stage.as_str()
    ))
}

/// The tool's program and arguments, space-joined, as a dry run and a message show it.
#[must_use]
pub fn shown(tool: &Tool) -> String {
    std::iter::once(&tool.program)
        .chain(&tool.args)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Runs each step through `run` in order, and stops at the first that fails.
///
/// # Errors
///
/// Fails as `run` does, and with [`step_failed`] for a step that exits with a status other than 0.
pub fn run_steps(
    steps: &[Step],
    stage: StageName,
    run: &mut dyn FnMut(&Step) -> Result<Output>,
) -> Result<()> {
    for step in steps {
        let output = run(step)?;
        if output.status != 0 {
            return Err(step_failed(stage, &step.what, output.status));
        }
    }
    Ok(())
}

/// The steps of `prepare.run`: each command run with `sh -c`, in the root (D2); the caller sets
/// `dir` to the project's when the project is not the root.
#[must_use]
pub fn prepare_run_steps(commands: &[String]) -> Vec<Step> {
    commands
        .iter()
        .map(|command| Step {
            what: format!("prepare.run: {command}"),
            tool: Tool {
                program: "sh".to_owned(),
                args: vec!["-c".to_owned(), command.clone()],
                dir: PathBuf::from("."),
                env: Vec::new(),
                capture: false,
            },
        })
        .collect()
}

#[cfg(test)]
#[path = "steps_test.rs"]
mod tests;
