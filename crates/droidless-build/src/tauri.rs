//! A Tauri v2 project (M8 D10): the CLI it runs, `tauri android init` when its Gradle project is
//! not there yet, and `tauri android build`, whose Gradle droidless reaches through the files of
//! the Gradle home's `init.d`, since Tauri runs Gradle itself and passes it no init script.

use std::path::{Path, PathBuf};
use std::time::Duration;

use droidless_core::{Command, EnvPolicy, Error, ProcessRunner, Result, Stage, Streams, fs};

use crate::node::{JsProject, relative};
use crate::steps::{Step, Tool, prepare_run_steps};

/// The Rust targets Tauri builds (all four, its default) and `prepare` checks (D12).
pub const TAURI_TARGETS: [&str; 4] = droidless_sdk::RUST_ANDROID_TARGETS;
/// The variable naming the run's own init script (M7a D12), which [`GRADLE_INIT_APPLIER`]
/// applies: each build names its own, so two builds at once never share values.
pub const GRADLE_INIT_VARIABLE: &str = "DROIDLESS_GRADLE_INIT";
/// The init script in the Gradle home's `init.d`, which Gradle runs on every build there: it
/// applies the script [`GRADLE_INIT_VARIABLE`] names, when one is named.
pub const GRADLE_INIT_APPLIER: &str = "// Written by droidless: applies the init script of the \
build that runs, which DROIDLESS_GRADLE_INIT names.
def s = System.getenv('DROIDLESS_GRADLE_INIT')
if (s) { apply from: s }
";

/// The applier's name: Gradle runs the `*.init.gradle(.kts)` files of `init.d`.
const APPLIER: &str = "droidless.init.gradle";
/// The Gradle home's `gradle.properties`, which wins over the project's: Gradle never installs
/// an SDK package, as M7a's `-Pandroid.builder.sdkDownload=false` keeps the builds droidless runs.
const PROPERTIES: &str = "android.builder.sdkDownload=false\n";
/// What is wrong, and its fix, when there is no Tauri CLI: `prepare` and `setup` say the same.
pub(crate) const NO_CLI: &str =
    "cargo tauri does not answer, and package.json names no @tauri-apps/cli";
pub(crate) const NO_CLI_FIX: &str =
    "add @tauri-apps/cli to devDependencies, or run cargo install tauri-cli --locked";
/// How long `cargo tauri --version` may take.
const VERSION_TIMEOUT: Duration = Duration::from_secs(30);
/// A Tauri project's Rust side, where Tauri's CLI runs cargo.
pub const SRC_TAURI: &str = "src-tauri";

/// The program and leading arguments of Tauri's CLI for the project at `project` (D10):
/// `<js root>/node_modules/.bin/tauri` when the app's `package.json` names `@tauri-apps/cli`;
/// else, on this system, `cargo tauri`, which must answer `--version` through `runner`.
///
/// # Errors
///
/// Fails in the `prepare` stage in Docker without the npm CLI, whose image holds no `cargo tauri`,
/// and on this system when `cargo tauri --version` does not answer.
pub fn tauri_cli(
    runner: &dyn ProcessRunner,
    js: Option<&JsProject>,
    docker: bool,
    project: &Path,
) -> Result<Vec<String>> {
    if let Some(js) = js.filter(|js| js.tauri_cli) {
        let cli = js.root.join("node_modules").join(".bin").join("tauri");
        return Ok(vec![cli.to_string_lossy().into_owned()]);
    }
    if docker {
        return Err(Error::new(
            Stage::Prepare,
            "droidless runs Tauri's CLI from node_modules in Docker",
        )
        .with_fix("add @tauri-apps/cli to devDependencies"));
    }
    let mut command = Command::new("cargo")
        .arg("tauri")
        .arg("--version")
        .env_policy(EnvPolicy::Tool)
        .streams(Streams::Captured)
        .timeout(VERSION_TIMEOUT);
    command.cwd = Some(project.to_path_buf());
    match runner.run(&command) {
        Ok(output) if output.status == 0 => Ok(vec!["cargo".to_owned(), "tauri".to_owned()]),
        _ => Err(Error::new(Stage::Prepare, NO_CLI).with_fix(NO_CLI_FIX)),
    }
}

/// Checks that the project at `project` is a Tauri project: it has `src-tauri/`.
///
/// # Errors
///
/// Fails in the `prepare` stage when it has none.
pub fn require_src_tauri(project: &Path) -> Result<()> {
    if fs::is_dir(&project.join(SRC_TAURI)) {
        return Ok(());
    }
    Err(Error::new(
        Stage::Prepare,
        format!("{} has no src-tauri", project.display()),
    )
    .with_fix("set type: tauri only for a Tauri project"))
}

/// A step that runs Tauri's CLI `cli` with `args`, in `dir`.
fn cli_step(
    what: &str,
    cli: &[String],
    args: &[&str],
    dir: PathBuf,
    env: Vec<(String, String)>,
) -> Step {
    let (program, leading) = cli
        .split_first()
        .map_or(("tauri", &[][..]), |(program, rest)| {
            (program.as_str(), rest)
        });
    Step {
        what: what.to_owned(),
        tool: Tool {
            program: program.to_owned(),
            args: leading
                .iter()
                .cloned()
                .chain(args.iter().map(|&arg| arg.to_owned()))
                .collect(),
            dir,
            env,
            capture: false,
        },
    }
}

/// The prepare steps of the Tauri project at `project`, in `root` (D2, D5, D10): `js_install`
/// when the caller has one, `prepare_run` in the project, then `tauri android init` with the CLI
/// `cli`, without prompts or installing targets, when `src-tauri/gen/android` is absent.
///
/// # Errors
///
/// Fails in the `prepare` stage when the project has no `src-tauri`, and when `root` or `project`
/// cannot be resolved.
pub fn tauri_steps(
    cli: &[String],
    root: &Path,
    project: &Path,
    prepare_run: &[String],
    js_install: Option<Step>,
) -> Result<Vec<Step>> {
    require_src_tauri(project)?;
    let root = fs::canonicalize(root)?;
    let app = fs::canonicalize(project)?;
    let in_root = relative(&root, &app);
    let mut steps: Vec<Step> = js_install.into_iter().collect();
    steps.extend(prepare_run_steps(prepare_run).into_iter().map(|mut step| {
        step.tool.dir.clone_from(&in_root);
        step
    }));
    let generated = app.join(SRC_TAURI).join("gen").join("android");
    if !fs::exists(&generated) {
        steps.push(cli_step(
            "tauri android init",
            cli,
            &["android", "init", "--ci", "--skip-targets-install"],
            in_root,
            Vec::new(),
        ));
    }
    Ok(steps)
}

/// `tauri android build` with the CLI `cli`, in the project (D10): the AAB of all four targets,
/// without prompts, its Gradle given droidless's Gradle home `gradle_home` and, in
/// [`GRADLE_INIT_VARIABLE`], the run's init script `init_script`.
#[must_use]
pub fn tauri_build_step(cli: &[String], init_script: &str, gradle_home: &str) -> Step {
    cli_step(
        "tauri android build",
        cli,
        &["android", "build", "--aab", "--ci"],
        PathBuf::from("."),
        vec![
            ("GRADLE_USER_HOME".to_owned(), gradle_home.to_owned()),
            (GRADLE_INIT_VARIABLE.to_owned(), init_script.to_owned()),
        ],
    )
}

/// droidless's Gradle home for Tauri's builds, `<cache>/gradle` (D10): `init.d/` holds
/// [`GRADLE_INIT_APPLIER`] and `gradle.properties` turns Gradle's SDK downloads off; each file is
/// written again when it differs, and everything else there (Gradle's caches) is kept.
///
/// # Errors
///
/// Fails when a directory or a file cannot be made or read.
pub fn write_gradle_home(cache: &Path) -> Result<PathBuf> {
    let home = cache.join("gradle");
    let init = home.join("init.d");
    fs::create_dirs(&init)?;
    write_if_differs(&init.join(APPLIER), GRADLE_INIT_APPLIER)?;
    write_if_differs(&home.join("gradle.properties"), PROPERTIES)?;
    Ok(home)
}

/// Writes `text` to `path` unless it holds it already. Another build writing the same text at
/// the same time is no failure.
fn write_if_differs(path: &Path, text: &str) -> Result<()> {
    if fs::read_optional(path)?.as_deref() == Some(text.as_bytes()) {
        return Ok(());
    }
    fs::remove(path)?;
    fs::create_file(path, text.as_bytes()).or_else(|error| {
        if fs::read_optional(path)?.as_deref() == Some(text.as_bytes()) {
            Ok(())
        } else {
            Err(error)
        }
    })
}

#[cfg(test)]
#[path = "tauri_test.rs"]
mod tests;
