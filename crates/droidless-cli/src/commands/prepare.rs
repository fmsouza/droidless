//! `droidless prepare`: the first stage of a build. With `--config` it syncs the overlay's work
//! copy from its source (D3); then it runs the type's steps, which hold `prepare.run` (D2, D5): a
//! `gradle` project has `prepare.run` alone, and the other types' steps come with their tasks.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use droidless_build::{
    BuildDir, HostTools, StageName, StageRecord, Step, WorkCopyLock, host_command, lock_work_copy,
    prepare_run_steps, run_steps, shown, skipped_line, sync,
};
use droidless_core::{Error, Result, Stage, fs, rfc3339};
use droidless_manifest::{PROJECT_FILE, ProjectType};
use droidless_sdk::require_native_build_host;
use droidless_sys::cleanup::{FileGuard, remove_on_signal};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::signing::key_variables;
use super::{StageOutcome, in_stage, stage_record};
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

/// Refuses a project whose `type` M7 cannot build: only `gradle`, the default, is built (D27).
///
/// # Errors
///
/// Fails in the `config` stage when `droidless.yml` cannot be read or names another type.
pub(super) fn require_gradle(context: &Context<'_>) -> Result<()> {
    let kind = project_type(context)?;
    if kind == ProjectType::Gradle {
        return Ok(());
    }
    Err(Error::new(
        Stage::Config,
        format!("droidless.yml's type {} is not supported yet", kind.name()),
    )
    .with_fix("use type: gradle and point gradle.module at the Android project"))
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

/// The work copy's lock, also removed if droidless is killed by a signal it can handle, so an
/// interrupted prepare does not refuse the next one; only a kill that cannot be handled leaves it
/// (D3's fix says to remove it).
#[derive(Debug)]
struct HeldLock {
    /// Dropped first: it removes the file.
    _lock: WorkCopyLock,
    /// Dropped after the file is gone, so a signal between the two finds it gone.
    _guard: FileGuard,
}

impl HeldLock {
    /// Takes the lock of the work copy at `work`, then registers it. Registered only once taken,
    /// so a signal never removes the lock of another droidless.
    ///
    /// # Errors
    ///
    /// Fails as [`lock_work_copy`] does, and in the `prepare` stage when the signal cleanup holds
    /// too many files.
    fn take(work: &Path) -> Result<Self> {
        let lock = lock_work_copy(work)?;
        let guard = remove_on_signal(lock.path()).map_err(|e| {
            Error::new(
                Stage::Prepare,
                format!(
                    "cannot have {} removed if droidless is killed: {e}",
                    lock.path().display()
                ),
            )
            .with_fix("report this")
        })?;
        Ok(Self {
            _lock: lock,
            _guard: guard,
        })
    }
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

/// Syncs the work copy, or says what the sync would do under `--dry-run`; its JSON.
fn synced(context: &mut Context<'_>, work: &WorkCopy, dry_run: bool) -> Result<Value> {
    let in_source = work
        .dir
        .components()
        .filter(|part| matches!(part, Component::Normal(_)))
        .fold(work.source.clone(), |path, part| path.join(part))
        .join(PROJECT_FILE);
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
    Ok(json!({
        "path": work.path.display().to_string(),
        "source": work.source.display().to_string(),
        "copied": done.copied,
        "removed": done.removed,
        "unchanged": done.unchanged,
    }))
}

/// The prepare stage: the overlay's work copy synced under its lock, then the type's steps run
/// in the prepare's root, then prepare's record.
fn prepared(context: &mut Context<'_>, args: &PrepareArgs) -> Result<StageOutcome> {
    let kind = project_type(context)?;
    let dry_run = args.dry.dry_run;
    let file = context.project_file()?;
    let commands = file
        .and_then(|file| file.prepare.as_ref())
        .map(|prepare| prepare.run.clone())
        .unwrap_or_default();
    let env: Vec<(String, String)> = file
        .and_then(|file| file.env.clone())
        .map(|env| env.into_iter().collect())
        .unwrap_or_default();
    let project = context.project_dir()?;
    let work = work_copy(context)?;
    // Held until the stage ends, on every way out (D3).
    let _lock = match &work {
        Some(work) if !dry_run => Some(HeldLock::take(&work.path)?),
        _ => None,
    };
    let work_json = match &work {
        Some(work) => synced(context, work, dry_run)?,
        None => Value::Null,
    };
    // The prepare's root (D5) and the project inside it.
    let (root, in_root) = match &work {
        Some(work) => (work.path.clone(), work.dir.clone()),
        None => (project.clone(), PathBuf::from(".")),
    };
    let steps: Vec<Step> = match kind {
        ProjectType::Gradle => prepare_run_steps(&commands)
            .into_iter()
            .map(|mut step| {
                step.tool.dir.clone_from(&in_root);
                step
            })
            .collect(),
        // Their steps come with their own tasks; until then they prepare nothing.
        ProjectType::ReactNative | ProjectType::Tauri | ProjectType::Cargo => Vec::new(),
    };
    let json = json!({
        "type": kind.name(),
        "dryRun": dry_run,
        "workCopy": work_json,
        "steps": steps
            .iter()
            .map(|step| json!({"what": step.what, "command": shown(&step.tool)}))
            .collect::<Vec<_>>(),
        "gradleDir": null,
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
    let started = rfc3339(context.seams.clock.now());
    let partial = BuildDir::new(&project).begin(StageName::Prepare)?;
    let host = HostTools {
        sdk: None,
        jdk: None,
        ndk: None,
        env: &env,
        scrub: key_variables(context, None),
    };
    let runner = Arc::clone(&context.seams.runner);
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
