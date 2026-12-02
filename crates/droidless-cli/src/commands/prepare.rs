//! `droidless prepare`: the first stage of a build. With `--config` it syncs the overlay's work
//! copy from its source (D3); then it checks the type's native tools (D12) and runs the type's
//! steps, which hold `prepare.run` (D2, D5): a `gradle` project has `prepare.run` alone, a
//! `react-native` one the JS install, `prepare.run` and `expo prebuild` (D8, D9), a `tauri` one
//! the JS install, `prepare.run` and `tauri android init` with the SDK and its NDK (D10), and the
//! `cargo` steps come with their task.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use droidless_build::{
    BuildDir, HostTools, StageName, StageRecord, Step, checkout_root, host_command, install_step,
    js_project, layout, prepare_run_steps, react_native_steps, require_src_tauri, require_tools,
    run_steps, should_install, shown, skipped_line, sync, tauri_cli, tauri_steps, tool_report,
};
use droidless_core::{Error, Result, Stage, fs, rfc3339};
use droidless_manifest::{PROJECT_FILE, ProjectType};
use droidless_sdk::require_native_build_host;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::build::{host_ndk, host_sdk};
use super::signing::key_variables;
use super::{HeldLock, StageOutcome, in_stage, stage_record};
use crate::cli::PrepareArgs;
use crate::context::Context;

/// Prepare's own `stage.json`: the stage record and the project's type, which `build` reads with
/// `BuildDir::record` (D13).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PrepareRecord {
    #[serde(flatten)]
    pub(crate) stage: StageRecord,
    /// `ProjectType::name`.
    #[serde(rename = "type")]
    pub(crate) kind: String,
}

/// The project's `type`: `gradle` when `droidless.yml` names none.
fn project_type(context: &Context<'_>) -> Result<ProjectType> {
    Ok(context
        .project_file()?
        .and_then(|file| file.kind)
        .unwrap_or(ProjectType::Gradle))
}

/// The prepare stage on this system.
///
/// # Errors
///
/// Fails in the `sdk` stage on a system droidless does not build on (D11); otherwise as
/// [`prepare_for_docker`] does, but for any type.
pub(crate) fn prepare_stage(context: &mut Context<'_>, args: &PrepareArgs) -> Result<StageOutcome> {
    require_native_build_host(context.seams.platform)?;
    prepared(context, args)
}

/// The prepare stage of `run --docker`: no check of this system, whose build runs in an amd64
/// container on any Linux or macOS host (M7b D12); `run` refuses Windows before it. Until the
/// types' tools run in containers, only a `gradle` project is prepared, its `prepare.run` on this
/// system.
///
/// # Errors
///
/// Fails in the `prepare` stage for a type other than `gradle`, while another droidless holds the
/// work copy, when the sync is refused (D3) and when a step fails (D5); in the `config` stage when
/// `droidless.yml` or the overlay cannot be read.
pub(crate) fn prepare_for_docker(
    context: &mut Context<'_>,
    args: &PrepareArgs,
) -> Result<StageOutcome> {
    let kind = project_type(context)?;
    if kind != ProjectType::Gradle {
        return Err(Error::new(
            Stage::Prepare,
            format!(
                "droidless prepares a {} project in Docker from milestone 8's last step",
                kind.name()
            ),
        )
        .with_fix("leave out --docker"));
    }
    prepared(context, args)
}

/// What the overlay's work copy is synced from and into.
struct WorkCopy {
    /// The overlay file, as given.
    file: PathBuf,
    source: PathBuf,
    /// The project inside the source, relative to it.
    dir: PathBuf,
    path: PathBuf,
}

/// The overlay's work copy, when `--config` names one.
fn work_copy(context: &Context<'_>) -> Result<Option<WorkCopy>> {
    let (Some(overlay), Some(path)) = (context.overlay()?, context.work_copy()?) else {
        return Ok(None);
    };
    Ok(Some(WorkCopy {
        file: overlay.file.clone(),
        source: overlay.source.clone(),
        dir: overlay.dir.clone(),
        path,
    }))
}

/// `base` with each plain part of `dir`, joined one at a time.
fn joined(base: &Path, dir: &Path) -> PathBuf {
    dir.components()
        .filter(|part| matches!(part, Component::Normal(_)))
        .fold(base.to_path_buf(), |path, part| path.join(part))
}

/// Syncs the work copy, or says what the sync would do under `--dry-run`; its JSON and the files
/// it holds, relative to the work copy.
fn synced(
    context: &mut Context<'_>,
    work: &WorkCopy,
    dry_run: bool,
) -> Result<(Value, Vec<PathBuf>)> {
    let in_source = joined(&work.source, &work.dir).join(PROJECT_FILE);
    if fs::exists(&in_source) {
        context.ui.message(&format!(
            "{} is not read: {} describes the app.",
            in_source.display(),
            work.file.display()
        ));
    }
    let runner = Arc::clone(&context.seams.runner);
    if dry_run {
        context.ui.message(&format!(
            "Would sync from {} into {}.",
            work.source.display(),
            work.path.display()
        ));
    }
    let done = sync(&*runner, &work.source, &work.path, dry_run)?;
    for skipped in &done.skipped {
        context.ui.message(&skipped_line(skipped, &work.source));
    }
    if !dry_run {
        context.ui.message(&format!(
            "Synced {} files from {} into {} ({} removed).",
            done.copied,
            work.source.display(),
            work.path.display(),
            done.removed
        ));
    }
    let json = json!({
        "path": work.path.display().to_string(),
        "source": work.source.display().to_string(),
        "copied": done.copied,
        "removed": done.removed,
        "unchanged": done.unchanged,
    });
    Ok((json, done.tracked))
}

/// The prepare's root and steps of a `react-native` project (D5, D8, D9). In a work copy the root
/// is the work copy and the steps decide from the sync's list; a dry run reads the source, which
/// holds what the sync copies, since the work copy may not exist yet, and shows the work copy's
/// paths. In place, the root is the JS root, never above the git checkout's root.
fn react_native(
    context: &mut Context<'_>,
    project: &Path,
    work: Option<(&WorkCopy, &[PathBuf])>,
    commands: &[String],
    dry_run: bool,
) -> Result<(PathBuf, Vec<Step>)> {
    let runner = Arc::clone(&context.seams.runner);
    // A prepare in Docker refuses every type but gradle before this, until Task 9.
    let docker = false;
    match work {
        Some((work, tracked)) if dry_run => {
            let source = fs::canonicalize(&work.source)?;
            let in_source = joined(&source, &work.dir);
            let mut steps = react_native_steps(
                &*runner,
                &source,
                &in_source,
                &source,
                Some(tracked),
                commands,
                docker,
            )?;
            for step in &mut steps {
                if let Ok(inside) = Path::new(&step.tool.program).strip_prefix(&source) {
                    step.tool.program = work.path.join(inside).to_string_lossy().into_owned();
                }
            }
            Ok((work.path.clone(), steps))
        }
        Some((work, tracked)) => {
            let steps = react_native_steps(
                &*runner,
                &work.path,
                project,
                &work.path,
                Some(tracked),
                commands,
                docker,
            )?;
            Ok((work.path.clone(), steps))
        }
        None => {
            let app = fs::canonicalize(project)?;
            let stop = checkout_root(&*runner, &app)?.unwrap_or_else(|| app.clone());
            let js = js_project(&app, &stop)?;
            let install = js
                .as_ref()
                .map(|js| should_install(js, false, docker))
                .transpose()?;
            if install == Some(false) {
                context.ui.message("Using the project's node_modules.");
            }
            let root = js.map_or_else(|| app.clone(), |js| js.root);
            let steps = react_native_steps(&*runner, &root, &app, &stop, None, commands, docker)?;
            Ok((root, steps))
        }
    }
}

/// The prepare's root and steps of a `tauri` project (D5, D8, D10), as [`react_native`] finds
/// them: the JS install when it runs, `prepare.run`, then `tauri android init` when
/// `src-tauri/gen/android` is absent, with the CLI the project names.
fn tauri(
    context: &mut Context<'_>,
    project: &Path,
    work: Option<&WorkCopy>,
    commands: &[String],
    dry_run: bool,
) -> Result<(PathBuf, Vec<Step>)> {
    let runner = Arc::clone(&context.seams.runner);
    // A prepare in Docker refuses every type but gradle before this, until Task 9.
    let docker = false;
    match work {
        Some(work) if dry_run => {
            let source = fs::canonicalize(&work.source)?;
            let in_source = joined(&source, &work.dir);
            require_src_tauri(&in_source)?;
            let js = js_project(&in_source, &source)?;
            let cli = tauri_cli(&*runner, js.as_ref(), docker, &in_source)?;
            let install = js.as_ref().map(|js| install_step(js, &source));
            let mut steps = tauri_steps(&cli, &source, &in_source, commands, install)?;
            for step in &mut steps {
                if let Ok(inside) = Path::new(&step.tool.program).strip_prefix(&source) {
                    step.tool.program = work.path.join(inside).to_string_lossy().into_owned();
                }
            }
            Ok((work.path.clone(), steps))
        }
        Some(work) => {
            require_src_tauri(project)?;
            let js = js_project(project, &work.path)?;
            let cli = tauri_cli(&*runner, js.as_ref(), docker, project)?;
            let root = fs::canonicalize(&work.path)?;
            let install = js.as_ref().map(|js| install_step(js, &root));
            let steps = tauri_steps(&cli, &work.path, project, commands, install)?;
            Ok((work.path.clone(), steps))
        }
        None => {
            let app = fs::canonicalize(project)?;
            require_src_tauri(&app)?;
            let stop = checkout_root(&*runner, &app)?.unwrap_or_else(|| app.clone());
            let js = js_project(&app, &stop)?;
            let cli = tauri_cli(&*runner, js.as_ref(), docker, &app)?;
            let install = match &js {
                Some(js) if should_install(js, false, docker)? => Some(install_step(js, &js.root)),
                Some(_) => {
                    context.ui.message("Using the project's node_modules.");
                    None
                }
                None => None,
            };
            let root = js.map_or_else(|| app.clone(), |js| js.root);
            let steps = tauri_steps(&cli, &root, &app, commands, install)?;
            Ok((root, steps))
        }
    }
}

/// The prepare stage: the overlay's work copy synced under its lock, the type's native tools
/// checked, then the type's steps run in the prepare's root, then prepare's record.
fn prepared(context: &mut Context<'_>, args: &PrepareArgs) -> Result<StageOutcome> {
    let dry_run = args.dry.dry_run;
    let project = context.project_dir()?;
    let file = context.project_file()?;
    let layout = layout(file, &project)?;
    let kind = layout.kind;
    let commands = file
        .and_then(|file| file.prepare.as_ref())
        .map(|prepare| prepare.run.clone())
        .unwrap_or_default();
    let env: Vec<(String, String)> = file
        .and_then(|file| file.env.clone())
        .map(|env| env.into_iter().collect())
        .unwrap_or_default();
    let work = work_copy(context)?;
    // Held until the stage ends, on every way out (D3).
    let _lock = match &work {
        Some(work) if !dry_run => Some(HeldLock::take(&work.path)?),
        _ => None,
    };
    let (work_json, tracked) = match &work {
        Some(work) => synced(context, work, dry_run)?,
        None => (Value::Null, Vec::new()),
    };
    // The prepare's root (D5) and the type's steps in it.
    let (root, steps): (PathBuf, Vec<Step>) = match kind {
        ProjectType::Gradle => {
            let (root, in_root) = match &work {
                Some(work) => (work.path.clone(), work.dir.clone()),
                None => (project.clone(), PathBuf::from(".")),
            };
            let steps = prepare_run_steps(&commands)
                .into_iter()
                .map(|mut step| {
                    step.tool.dir.clone_from(&in_root);
                    step
                })
                .collect();
            (root, steps)
        }
        ProjectType::ReactNative => react_native(
            context,
            &project,
            work.as_ref().map(|work| (work, tracked.as_slice())),
            &commands,
            dry_run,
        )?,
        ProjectType::Tauri => tauri(context, &project, work.as_ref(), &commands, dry_run)?,
        // Its steps come with its own task; until then it prepares nothing.
        ProjectType::Cargo => (project.clone(), Vec::new()),
    };
    let json = json!({
        "type": kind.name(),
        "dryRun": dry_run,
        "workCopy": work_json,
        "steps": steps
            .iter()
            .map(|step| json!({"what": step.what, "command": shown(&step.tool)}))
            .collect::<Vec<_>>(),
        "gradleDir": layout.gradle_dir.display().to_string(),
    });
    let nothing = work.is_none() && steps.is_empty();
    if dry_run {
        for step in &steps {
            context
                .ui
                .message(&format!("Would run {}: {}.", step.what, shown(&step.tool)));
        }
        let human = if nothing {
            format!("Nothing to prepare for a {} project.", kind.name())
        } else {
            format!("Would prepare the {} project.", kind.name())
        };
        return Ok(StageOutcome {
            stage: StageName::Prepare,
            human,
            json,
        });
    }
    let runner = Arc::clone(&context.seams.runner);
    require_tools(&tool_report(kind, &project, &*runner))?;
    // `tauri android init` needs the SDK and its NDK (D10), found on this system.
    let sdk = if kind == ProjectType::Tauri {
        let sdk = host_sdk(context, &layout.gradle_dir, &args.tools)?;
        let ndk = host_ndk(context, &sdk, &layout)?;
        Some((sdk, ndk))
    } else {
        None
    };
    let started = rfc3339(context.seams.clock.now());
    let partial = BuildDir::new(&project).begin(StageName::Prepare)?;
    let host = HostTools {
        sdk: sdk.as_ref().map(|(sdk, _)| sdk),
        jdk: None,
        ndk: sdk.as_ref().map(|(_, ndk)| ndk.clone()),
        env: &env,
        scrub: key_variables(context, None),
    };
    in_stage(&partial, || {
        run_steps(&steps, StageName::Prepare, &mut |step| {
            context.ui.message(&format!("Running {} …", step.what));
            runner.run(&host_command(&root, &step.tool, &host))
        })
    })?;
    let record = PrepareRecord {
        stage: stage_record(context, StageName::Prepare, &started, None, None),
        kind: kind.name().to_owned(),
    };
    partial.finish(&record)?;
    let human = if nothing {
        format!("Nothing to prepare for a {} project.", kind.name())
    } else {
        format!(
            "Prepared the {} project in {}.",
            kind.name(),
            project.display()
        )
    };
    Ok(StageOutcome {
        stage: StageName::Prepare,
        human,
        json,
    })
}

/// `droidless prepare`.
///
/// # Errors
///
/// Fails as [`prepare_stage`] does.
pub(crate) fn prepare(context: &mut Context<'_>, args: &PrepareArgs) -> Result<()> {
    prepare_stage(context, args)?.show(context)
}

#[cfg(test)]
#[path = "prepare_test.rs"]
mod tests;
