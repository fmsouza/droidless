//! `droidless run`: the stages from `--from` to `--to` in order, each through the function its own
//! command runs (D26). A failing stage stops the run with its own error, which names where to
//! resume.

use droidless_build::StageName;
use droidless_core::{Error, Os, Result, Stage, fs};
use droidless_sdk::require_native_build_host;
use droidless_store::refuse_production;
use serde_json::{Map, Value, json};

use super::StageOutcome;
use super::build::{build_stage, build_tools};
use super::check::check_stage;
use super::prepare::{prepare_stage, require_gradle};
use super::setup::{jdk_json, sdk_json};
use super::sign::{located_key, origin, sign_stage};
use super::signing::{jdk, key_variables, names};
use super::upload::{release_track, upload_stage};
use crate::cli::{BuildStageArgs, CheckArgs, DryRun, PrepareArgs, RunArgs, SignArgs, UploadArgs};
use crate::context::Context;

/// Every stage, in the order a run goes through them.
const STAGES: [StageName; 5] = [
    StageName::Prepare,
    StageName::Build,
    StageName::Check,
    StageName::Sign,
    StageName::Upload,
];
/// The bundle the check stage reads when `--bundle` names none.
const BUILT: &str = ".droidless/build/build/app.aab";

/// `droidless run`: each stage's line is a message; the result lists what every stage did.
///
/// # Errors
///
/// Fails in the `sdk` stage, before reading anything, on Windows, and on Linux arm64 when the
/// range holds `prepare` or `build` (D11); in the `usage` stage with `--config`; in the `run`
/// stage when `--from` comes after `--to`, or `--bundle` is given without `--from check`; and as
/// the first stage that fails, with its own exit code and a fix that names
/// `droidless run --from <stage>`.
pub(crate) fn pipeline(context: &mut Context<'_>, args: &RunArgs) -> Result<()> {
    // D11: on Windows `run` is refused whatever the range; on Linux arm64 only a range that
    // builds, so CI's `run --from sign` works there. Both before anything is read.
    if context.seams.platform.os == Os::Windows {
        require_native_build_host(context.seams.platform)?;
    }
    context.require_no_overlay()?;
    let stages = chosen(args)?;
    if stages
        .iter()
        .any(|stage| matches!(stage, StageName::Prepare | StageName::Build))
    {
        require_native_build_host(context.seams.platform)?;
    }
    let dry_run = args.dry.dry_run;
    let mut done = Vec::new();
    let mut upload = Value::Null;
    for stage in stages.iter().copied() {
        let outcome = if dry_run {
            planned(context, args, stage)?
        } else {
            ran(context, args, stage).map_err(|error| resumable(error, stage))?
        };
        context.ui.message(&outcome.human);
        if outcome.stage == StageName::Upload && !dry_run {
            upload = outcome.json.clone();
        }
        done.push(entry(outcome.stage, outcome.json));
    }
    let human = if dry_run {
        format!("Would run {}.", listed(&stages))
    } else {
        format!("Ran {}.", listed(&stages))
    };
    context.ui.result(
        &human,
        &json!({"stages": done, "upload": upload, "dryRun": dry_run}),
    )
}

/// The stages from `--from` (by default `prepare`) to `--to` (by default `upload`).
fn chosen(args: &RunArgs) -> Result<Vec<StageName>> {
    let from = args.from.unwrap_or(StageName::Prepare);
    let to = args.to.unwrap_or(StageName::Upload);
    if from > to {
        return Err(Error::new(
            Stage::Run,
            format!("--from {} comes after --to {}", from.as_str(), to.as_str()),
        )
        .with_fix("pass a --from at or before --to"));
    }
    if args.bundle.is_some() && from != StageName::Check {
        return Err(Error::new(Stage::Run, "--bundle is only for --from check")
            .with_fix("pass --from check with it"));
    }
    Ok(STAGES
        .into_iter()
        .filter(|stage| (from..=to).contains(stage))
        .collect())
}

/// Runs `stage` as its own command would, with the arguments of the run that are its own.
fn ran(context: &mut Context<'_>, args: &RunArgs, stage: StageName) -> Result<StageOutcome> {
    let dry = DryRun { dry_run: false };
    match stage {
        StageName::Prepare => prepare_stage(context, &PrepareArgs { dry }),
        StageName::Build => build_stage(
            context,
            &BuildStageArgs {
                tools: args.tools.clone(),
                version_code: args.version_code,
                // Task 4 takes it from `run --docker`.
                docker: false,
                dry,
            },
        ),
        StageName::Check => check_stage(
            context,
            &CheckArgs {
                bundle: args.bundle.clone(),
            },
        ),
        StageName::Sign => sign_stage(
            context,
            &SignArgs {
                tools: args.tools.clone(),
                dry,
            },
        ),
        StageName::Upload => upload_stage(
            context,
            &UploadArgs {
                file: None,
                track: args.track.clone(),
                release: args.release.clone(),
                commit: args.commit.clone(),
                dry,
            },
        ),
    }
}

/// What `stage` would do, under `--dry-run`: the SDK, the JDK and the upload key are found (the
/// key and its password located, never read), and nothing runs, is written or is sent.
fn planned(context: &mut Context<'_>, args: &RunArgs, stage: StageName) -> Result<StageOutcome> {
    let (human, json) = match stage {
        StageName::Prepare => {
            return prepare_stage(
                context,
                &PrepareArgs {
                    dry: DryRun { dry_run: true },
                },
            );
        }
        StageName::Build => {
            require_native_build_host(context.seams.platform)?;
            require_gradle(context)?;
            let project = fs::canonicalize(&context.project_dir())?;
            let (sdk, jdk) = build_tools(context, &project, &args.tools)?;
            let human = format!(
                "Would build with the SDK {} and the JDK {}.",
                sdk.path.display(),
                jdk.home.display()
            );
            (human, json!({"sdk": sdk_json(&sdk), "jdk": jdk_json(&jdk)}))
        }
        StageName::Check => {
            let bundle = args
                .bundle
                .as_ref()
                .map_or_else(|| BUILT.to_owned(), |file| file.display().to_string());
            (format!("Would check {bundle}."), json!({"bundle": bundle}))
        }
        StageName::Sign => {
            let (base, developer, _) = names(context, None)?;
            let (key, password) = located_key(context, &base, developer.as_deref())?;
            let jdk = jdk(context, &args.tools, &key_variables(context, None))?;
            let human = format!(
                "Would sign with the upload key from {}, with the JDK {}.",
                key.entry,
                jdk.home.display()
            );
            let json = json!({
                "keyOrigin": origin(&key),
                "passwordHeld": password.is_some(),
                "jdk": jdk_json(&jdk),
            });
            (human, json)
        }
        StageName::Upload => {
            let project = context.project_file()?;
            let track = release_track(project, args.track.as_deref())?;
            refuse_production(&track, "upload")?;
            args.release.wanted(project)?;
            (
                format!("Would upload the signed bundle and release it on {track}."),
                json!({"track": track}),
            )
        }
    };
    Ok(StageOutcome { stage, human, json })
}

/// `error` with a fix that says to resume from `stage`, unless its fix names `droidless run`
/// already; its stage, and so its exit code, is kept.
fn resumable(error: Error, stage: StageName) -> Error {
    let hint = format!("run droidless run --from {}", stage.as_str());
    let fix = match error.fix() {
        Some(fix) if names_run(fix) => return error,
        Some(fix) => format!("{fix}; then {hint}"),
        None => hint,
    };
    let resumed = Error::new(error.stage(), error.cause()).with_fix(fix);
    match error.status() {
        Some(status) => resumed.with_status(status),
        None => resumed,
    }
}

/// Whether `fix` tells the user to run `droidless run`.
fn names_run(fix: &str) -> bool {
    let words: Vec<&str> = fix.split_whitespace().collect();
    words.windows(2).any(|pair| pair == ["droidless", "run"])
}

/// A stage's JSON, with the stage's name first.
fn entry(stage: StageName, json: Value) -> Value {
    let mut fields = Map::new();
    fields.insert("stage".to_owned(), json!(stage.as_str()));
    if let Value::Object(more) = json {
        fields.extend(more);
    }
    Value::Object(fields)
}

/// `a`, `a and b`, `a, b and c`.
fn listed(stages: &[StageName]) -> String {
    let names: Vec<&str> = stages.iter().map(|stage| stage.as_str()).collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

#[cfg(test)]
#[path = "run_test.rs"]
mod tests;
