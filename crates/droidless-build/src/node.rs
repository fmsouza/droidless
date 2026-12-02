//! The JavaScript side of a `react-native` project (M8 D8, D9): where its JS root and lockfile
//! are, the install that lockfile calls for, whether it is Expo and needs `expo prebuild`, and the
//! steps a prepare runs for it.

use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use droidless_core::{
    Command, EnvPolicy, Error, ProcessRunner, Result, Stage, Streams, fs, quoted,
};
use serde_json::Value;

use crate::steps::{Step, Tool, prepare_run_steps};

const PACKAGE_JSON: &str = "package.json";
const NODE_MODULES: &str = "node_modules";
const ANDROID: &str = "android";
/// The variable that keeps corepack from asking before it downloads a package manager.
const NO_PROMPT: &str = "COREPACK_ENABLE_DOWNLOAD_PROMPT";
/// How long each `git` read may take.
const GIT_TIMEOUT: Duration = Duration::from_secs(60);
/// The most of a parser's message an error shows.
const MAX_SHOWN: usize = 200;

/// The package manager a JS root's lockfile names (D8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsManager {
    Npm,
    Pnpm,
    /// `berry` when `packageManager` names yarn 2 or later.
    Yarn {
        berry: bool,
    },
}

/// A project's JavaScript side: the JS root (canonical) that holds its lockfile, that lockfile's
/// manager, and whether the app's `package.json` names `expo` or `@tauri-apps/cli`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsProject {
    pub root: PathBuf,
    pub manager: JsManager,
    pub expo: bool,
    pub tauri_cli: bool,
}

/// The JavaScript side of the project at `project`: none when it has no `package.json`; else the
/// nearest directory at or above it, never above `stop` (the work copy, or the git checkout's
/// root), holding `package.json` and a lockfile (D8).
///
/// # Errors
///
/// Fails in the `config` stage when a `package.json` read is not JSON; in the `prepare` stage when
/// the nearest lockfile is bun's, and when there is no lockfile up to `stop`; and when a path
/// cannot be resolved or read.
pub fn js_project(project: &Path, stop: &Path) -> Result<Option<JsProject>> {
    let app = fs::canonicalize(project)?;
    let file = app.join(PACKAGE_JSON);
    if !fs::exists(&file) {
        return Ok(None);
    }
    let manifest = read_package(&file)?;
    let stop = fs::canonicalize(stop)?;
    let dirs: Vec<&Path> = if app.starts_with(&stop) {
        app.ancestors()
            .take_while(|dir| dir.starts_with(&stop))
            .collect()
    } else {
        vec![app.as_path()]
    };
    for dir in dirs {
        let file = dir.join(PACKAGE_JSON);
        if !fs::exists(&file) {
            continue;
        }
        let manager = if fs::exists(&dir.join("package-lock.json")) {
            JsManager::Npm
        } else if fs::exists(&dir.join("pnpm-lock.yaml")) {
            JsManager::Pnpm
        } else if fs::exists(&dir.join("yarn.lock")) {
            let own = if dir == app {
                manifest.clone()
            } else {
                read_package(&file)?
            };
            JsManager::Yarn {
                berry: names_yarn_berry(&own),
            }
        } else if fs::exists(&dir.join("bun.lock")) || fs::exists(&dir.join("bun.lockb")) {
            return Err(Error::new(
                Stage::Prepare,
                "droidless installs with npm, pnpm or yarn, not bun",
            )
            .with_fix("commit one of their lockfiles"));
        } else {
            continue;
        };
        return Ok(Some(JsProject {
            root: dir.to_path_buf(),
            manager,
            expo: depends_on(&manifest, "expo"),
            tauri_cli: depends_on(&manifest, "@tauri-apps/cli"),
        }));
    }
    Err(Error::new(
        Stage::Prepare,
        format!("{} has package.json but no lockfile", project.display()),
    )
    .with_fix("commit package-lock.json, pnpm-lock.yaml or yarn.lock"))
}

/// The manager of the lockfile nearest the project at `project`, looking up to the system's root:
/// what `setup` and the tool check need to know, whatever the checkout. None when there is no
/// JavaScript side, or it cannot be read (the prepare says why).
pub(crate) fn nearest_manager(project: &Path) -> Option<JsManager> {
    let app = fs::canonicalize(project).ok()?;
    let top = app.ancestors().last()?;
    js_project(&app, top).ok().flatten().map(|js| js.manager)
}

/// Whether the app at `project` names `@tauri-apps/cli` in its `package.json`'s `dependencies`
/// or `devDependencies`; false without a `package.json`, or with one that cannot be read (the
/// prepare says why).
pub(crate) fn names_tauri_cli(project: &Path) -> bool {
    read_package(&project.join(PACKAGE_JSON))
        .is_ok_and(|manifest| depends_on(&manifest, "@tauri-apps/cli"))
}

/// `package.json` at `file`, parsed.
fn read_package(file: &Path) -> Result<Value> {
    serde_json::from_slice(&fs::read(file)?).map_err(|e| {
        Error::new(
            Stage::Config,
            format!(
                "{} is not JSON: {}",
                file.display(),
                quoted(&e.to_string(), MAX_SHOWN)
            ),
        )
        .with_fix("fix it")
    })
}

/// Whether `dependencies` or `devDependencies` of `manifest` names `package`.
fn depends_on(manifest: &Value, package: &str) -> bool {
    ["dependencies", "devDependencies"].iter().any(|key| {
        manifest
            .get(key)
            .and_then(Value::as_object)
            .is_some_and(|names| names.contains_key(package))
    })
}

/// Whether `packageManager` names yarn 2 or later, as `yarn@4.5.3` or `yarn@4.5.3+sha224.…`.
fn names_yarn_berry(manifest: &Value) -> bool {
    manifest
        .get("packageManager")
        .and_then(Value::as_str)
        .and_then(|named| named.split_once('@'))
        .filter(|(name, _)| *name == "yarn")
        .and_then(|(_, version)| version.split(['.', '+']).next()?.parse::<u32>().ok())
        .is_some_and(|major| major >= 2)
}

/// `path` relative to `root`, as a tool's `dir`: `.` when they are the same, or when `path` is
/// not under `root`.
pub(crate) fn relative(root: &Path, path: &Path) -> PathBuf {
    match path.strip_prefix(root) {
        Ok(inside) if !inside.as_os_str().is_empty() => inside.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

/// The install `js`'s lockfile calls for, in its JS root, `dir` relative to `root` (D8): the
/// pnpm and yarn installs never wait on corepack's download prompt.
#[must_use]
pub fn install_step(js: &JsProject, root: &Path) -> Step {
    let (what, program, args): (&str, &str, &[&str]) = match js.manager {
        JsManager::Npm => ("npm ci", "npm", &["ci", "--no-audit", "--no-fund"]),
        JsManager::Pnpm => (
            "pnpm install",
            "corepack",
            &["pnpm", "install", "--frozen-lockfile"],
        ),
        JsManager::Yarn { berry: true } => (
            "yarn install",
            "corepack",
            &["yarn", "install", "--immutable"],
        ),
        JsManager::Yarn { berry: false } => (
            "yarn install",
            "corepack",
            &["yarn", "install", "--frozen-lockfile"],
        ),
    };
    let env = if js.manager == JsManager::Npm {
        Vec::new()
    } else {
        vec![(NO_PROMPT.to_owned(), "0".to_owned())]
    };
    Step {
        what: what.to_owned(),
        tool: Tool {
            program: program.to_owned(),
            args: args.iter().map(|&arg| arg.to_owned()).collect(),
            dir: relative(root, &js.root),
            env,
            capture: false,
        },
    }
}

/// Whether the prepare installs `js`'s packages (D8): always in a work copy and in Docker; in
/// place on this system only when `node_modules` is absent or empty, so a developer's own is never
/// wiped.
///
/// # Errors
///
/// Fails in the `prepare` stage, in place on this system, when `node_modules` is there but cannot
/// be listed: an install would remove it.
pub fn should_install(js: &JsProject, in_work_copy: bool, docker: bool) -> Result<bool> {
    if in_work_copy || docker {
        return Ok(true);
    }
    let entries = fs::list(&js.root.join(NODE_MODULES)).map_err(|error| {
        Error::new(Stage::Prepare, error.cause()).with_fix(
            "check that it is a directory you can read; droidless never installs over a \
             node_modules it cannot read",
        )
    })?;
    Ok(entries.is_empty())
}

/// Whether the project at `project` needs `expo prebuild` (D9): an Expo project whose `android/`
/// is not tracked. `tracked` lists the tracked paths under the project, relative to it (the sync's
/// list in a work copy; git's `ls-files -- android` in place); with none (no checkout), an absent
/// `android/` means prebuild. Bare React Native never needs it.
///
/// # Errors
///
/// Fails in the `prepare` stage for bare React Native without `android/`, and when prebuild would
/// run over an `android` that is a symlink or a checkout of its own.
pub fn needs_prebuild(tracked: Option<&[PathBuf]>, project: &Path, js: &JsProject) -> Result<bool> {
    let android = project.join(ANDROID);
    if !js.expo {
        if fs::is_dir(&android) {
            return Ok(false);
        }
        return Err(Error::new(
            Stage::Prepare,
            format!(
                "{} is a React Native project without android/",
                project.display()
            ),
        )
        .with_fix("add the android project, or add expo and let droidless run expo prebuild"));
    }
    let prebuild = match tracked {
        // A submodule or a symlink is listed as `android` itself.
        Some(paths) => !paths.iter().any(|path| path.starts_with(ANDROID)),
        None => !fs::exists(&android),
    };
    if prebuild {
        refuse_foreign_android(&android)?;
    }
    Ok(prebuild)
}

/// Refuses an `android` that `expo prebuild --clean` would remove with what it points to or holds:
/// a symlink, or a checkout of its own (a submodule's `.git` file, or a repository).
fn refuse_foreign_android(android: &Path) -> Result<()> {
    let what = if fs::is_symlink(android) {
        "a symlink, which expo prebuild --clean would replace"
    } else if fs::exists(&android.join(".git")) {
        "a git submodule or a checkout of its own, which expo prebuild --clean would delete"
    } else {
        return Ok(());
    };
    Err(
        Error::new(Stage::Prepare, format!("{} is {what}", android.display()))
            .with_fix("remove it, or commit a real android/ project"),
    )
}

/// `expo prebuild` from `js`'s `node_modules`, in the project, `dir` relative to `root` (D9):
/// Android only, without an install, regenerating `android/`, and failing on a prompt instead of
/// waiting on it.
#[must_use]
pub fn prebuild_step(js: &JsProject, root: &Path, project: &Path) -> Step {
    let expo = js.root.join(NODE_MODULES).join(".bin").join("expo");
    Step {
        what: "expo prebuild".to_owned(),
        tool: Tool {
            program: expo.to_string_lossy().into_owned(),
            args: [
                "prebuild",
                "--platform",
                "android",
                "--no-install",
                "--clean",
            ]
            .map(str::to_owned)
            .to_vec(),
            dir: relative(root, project),
            env: [
                ("CI", "1"),
                ("EXPO_NO_TELEMETRY", "1"),
                ("EXPO_NO_GIT_STATUS", "1"),
            ]
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .to_vec(),
            capture: false,
        },
    }
}

/// The prepare steps of the `react-native` project at `project`, in `root` (D2, D8, D9): the JS
/// install when [`should_install`], `prepare_run` in the project, then `expo prebuild` when
/// [`needs_prebuild`]. `synced` is the work copy's synced list (relative to `root`); in place it
/// is none, and git is asked through `runner` which of `android/` it tracks, for Expo only.
///
/// # Errors
///
/// Fails in the `prepare` stage when the project has no `package.json`; as [`js_project`] and
/// [`needs_prebuild`] do; and when git cannot be run.
pub fn react_native_steps(
    runner: &dyn ProcessRunner,
    root: &Path,
    project: &Path,
    stop: &Path,
    synced: Option<&[PathBuf]>,
    prepare_run: &[String],
    docker: bool,
) -> Result<Vec<Step>> {
    let Some(js) = js_project(project, stop)? else {
        return Err(Error::new(
            Stage::Prepare,
            format!("{} has no package.json", project.display()),
        )
        .with_fix("set type: react-native only for a React Native project"));
    };
    let root = fs::canonicalize(root)?;
    let app = fs::canonicalize(project)?;
    let in_root = relative(&root, &app);
    let mut steps = Vec::new();
    if should_install(&js, synced.is_some(), docker)? {
        steps.push(install_step(&js, &root));
    }
    steps.extend(prepare_run_steps(prepare_run).into_iter().map(|mut step| {
        step.tool.dir.clone_from(&in_root);
        step
    }));
    let tracked = match synced {
        Some(paths) => Some(
            paths
                .iter()
                .filter_map(|path| under(path, &in_root))
                .collect(),
        ),
        None if js.expo => tracked_android(runner, &app)?,
        None => None,
    };
    if needs_prebuild(tracked.as_deref(), &app, &js)? {
        steps.push(prebuild_step(&js, &root, &app));
    }
    Ok(steps)
}

/// `path` relative to `dir` when it is under it; `dir` `.` holds every path.
fn under(path: &Path, dir: &Path) -> Option<PathBuf> {
    if !dir
        .components()
        .any(|part| matches!(part, Component::Normal(_)))
    {
        return Some(path.to_path_buf());
    }
    path.strip_prefix(dir).ok().map(Path::to_path_buf)
}

/// The root of the git checkout holding `dir` (canonical), asked of git; none when `dir` is not
/// in one.
///
/// # Errors
///
/// Fails when git cannot be run, and when the root it names cannot be resolved.
pub fn checkout_root(runner: &dyn ProcessRunner, dir: &Path) -> Result<Option<PathBuf>> {
    let output = runner.run(&git(dir, &["rev-parse", "--show-toplevel"]))?;
    if output.status != 0 {
        return Ok(None);
    }
    let top = String::from_utf8_lossy(&output.stdout);
    fs::canonicalize(Path::new(top.trim_end_matches(['\n', '\r']))).map(Some)
}

/// What git tracks under `<project>/android`, relative to the project; none when the project is
/// not in a checkout.
fn tracked_android(runner: &dyn ProcessRunner, project: &Path) -> Result<Option<Vec<PathBuf>>> {
    let output = runner.run(&git(project, &["ls-files", "-z", "--", ANDROID]))?;
    if output.status != 0 {
        return Ok(None);
    }
    Ok(Some(
        output
            .stdout
            .split(|byte| *byte == 0)
            .filter(|entry| !entry.is_empty())
            .map(|entry| {
                String::from_utf8_lossy(entry)
                    .split('/')
                    .filter(|part| !part.is_empty())
                    .collect()
            })
            .collect(),
    ))
}

/// `git -C <dir> <args>`, captured, as a tool.
fn git(dir: &Path, args: &[&str]) -> Command {
    args.iter()
        .fold(
            Command::new("git")
                .arg("-C")
                .arg(dir.to_string_lossy().into_owned()),
            |command, arg| command.arg(*arg),
        )
        .env_policy(EnvPolicy::Tool)
        .streams(Streams::Captured)
        .timeout(GIT_TIMEOUT)
}

#[cfg(test)]
#[path = "node_test.rs"]
mod tests;
