//! `droidless prepare`: the first stage of a build. In M7 it knows only Gradle projects, which
//! need nothing (D27).

use droidless_build::{BuildDir, StageName};
use droidless_core::{Error, Result, Stage, rfc3339};
use droidless_manifest::ProjectType;
use droidless_sdk::require_native_build_host;
use serde_json::json;

use super::{StageOutcome, stage_record};
use crate::cli::PrepareArgs;
use crate::context::Context;

/// `droidless.yml`'s `type` as it is written there.
pub(super) fn type_name(kind: ProjectType) -> &'static str {
    match kind {
        ProjectType::Gradle => "gradle",
        ProjectType::ReactNative => "react-native",
        ProjectType::Tauri => "tauri",
        ProjectType::Cargo => "cargo",
    }
}

/// Refuses a project whose `type` M7 cannot build: only `gradle`, the default, is built (D27).
///
/// # Errors
///
/// Fails in the `config` stage when `droidless.yml` cannot be read or names another type.
pub(super) fn require_gradle(context: &Context<'_>) -> Result<()> {
    let kind = context
        .project_file()?
        .and_then(|file| file.kind)
        .unwrap_or(ProjectType::Gradle);
    if kind == ProjectType::Gradle {
        return Ok(());
    }
    Err(Error::new(
        Stage::Config,
        format!(
            "droidless.yml's type {} is not supported yet",
            type_name(kind)
        ),
    )
    .with_fix("use type: gradle and point gradle.module at the Android project"))
}

/// The prepare stage: for a Gradle project, nothing but marking the stage done.
///
/// # Errors
///
/// Fails in the `sdk` stage on a system droidless does not build on (D11), in the `usage` stage
/// with `--config`, and in the `config` stage for a type other than `gradle`.
pub(crate) fn prepare_stage(context: &mut Context<'_>, args: &PrepareArgs) -> Result<StageOutcome> {
    require_native_build_host(context.seams.platform)?;
    prepare_for_docker(context, args)
}

/// The prepare stage of `run --docker`, which reads files only: no check of this system, whose
/// build runs in an amd64 container on any Linux or macOS host (M7b D12); `run` refuses Windows
/// before it.
///
/// # Errors
///
/// Fails as [`prepare_stage`] does, but never for the system.
pub(crate) fn prepare_for_docker(
    context: &mut Context<'_>,
    args: &PrepareArgs,
) -> Result<StageOutcome> {
    context.require_no_overlay()?;
    require_gradle(context)?;
    let dry_run = args.dry.dry_run;
    if !dry_run {
        let started = rfc3339(context.seams.clock.now());
        let partial = BuildDir::new(&context.project_dir()).begin(StageName::Prepare)?;
        partial.finish(&stage_record(
            context,
            StageName::Prepare,
            &started,
            None,
            None,
        ))?;
    }
    Ok(StageOutcome {
        stage: StageName::Prepare,
        human: "Nothing to prepare for a gradle project.".to_owned(),
        json: json!({"type": "gradle", "dryRun": dry_run}),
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
