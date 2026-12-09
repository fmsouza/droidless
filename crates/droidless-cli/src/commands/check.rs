//! `droidless check`: M5's bundle checks at their own stage, on the unsigned bundle the build
//! stage kept or on one given with `--bundle`, which is then kept in `.droidless/build/check/`
//! (D24).

use droidless_artifact::read_bundle;
use droidless_build::{BuildDir, FileRecord, StageName};
use droidless_core::{Result, Stage, fs, rfc3339};
use droidless_store::{Expect, check_bundle, version_code};
use serde_json::json;

use super::build::{described, keep_bundle, version_name};
use super::upload::{release_track, strict};
use super::{StageOutcome, in_stage, stage_record};
use crate::cli::CheckArgs;
use crate::context::Context;

const RECORD: &str = "check.json";
/// The kept bundle, as the result names it.
const KEPT: &str = ".droidless/build/check/app.aab";

/// The check stage.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid app, or for a bundle of another
/// app; in the `check` stage when the build stage did not finish or its bundle changed since, for
/// a bundle that cannot be read, is debuggable, has a version code Play does not take, or is
/// signed already.
pub(crate) fn check_stage(context: &mut Context<'_>, args: &CheckArgs) -> Result<StageOutcome> {
    let dir = BuildDir::new(&context.project_dir()?);
    let input = match &args.bundle {
        Some(file) => file.clone(),
        None => dir.input(StageName::Check)?,
    };
    let app = context.require_app()?.to_owned();
    let track = release_track(context.project_file()?, None)?;
    let info = read_bundle(&input)?;
    let warnings = check_bundle(
        &info,
        &app,
        &track,
        context.seams.clock.now(),
        Expect::Unsigned,
        strict(context.project_file()?, &args.strict),
    )?;
    for warning in &warnings {
        context.ui.message(warning);
    }
    let code = version_code(&info)?;
    let received = FileRecord {
        file: input.display().to_string(),
        sha256: info.sha256.clone(),
    };

    let started = rfc3339(context.seams.clock.now());
    let partial = dir.begin(StageName::Check)?;
    let output = in_stage(&partial, || {
        let output = keep_bundle(&input, &partial, &info, Stage::Check)?;
        let record = json!({"bundle": info, "warnings": warnings});
        fs::create_file(
            &partial.path().join(RECORD),
            format!("{record:#}\n").as_bytes(),
        )?;
        Ok(output)
    })?;
    let stage = stage_record(
        context,
        StageName::Check,
        &started,
        Some(received),
        Some(output),
    );
    partial.finish(&stage)?;
    Ok(StageOutcome {
        stage: StageName::Check,
        human: format!("Checked {}: ready to sign.", described(&info, code)),
        json: json!({
            "packageName": info.manifest.package,
            "versionCode": code,
            "versionName": version_name(&info),
            "warnings": warnings,
            "bundle": KEPT,
        }),
    })
}

/// `droidless check`.
///
/// # Errors
///
/// Fails as [`check_stage`] does.
pub(crate) fn check(context: &mut Context<'_>, args: &CheckArgs) -> Result<()> {
    check_stage(context, args)?.show(context)
}

#[cfg(test)]
#[path = "check_test.rs"]
mod tests;
