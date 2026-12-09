//! `droidless upload`: a signed bundle, sent and released on a testing track.

use std::path::PathBuf;

use droidless_artifact::read_bundle;
use droidless_build::{BuildDir, FileRecord, MAPPING_FILE, NATIVE_SYMBOLS_FILE, StageName};
use droidless_core::{Error, Result, Stage, fs, rfc3339};
use droidless_manifest::{ProjectFile, load};
use droidless_play::Change;
use droidless_play::call::segment;
use droidless_play::types::LocalizedText;
use droidless_store::{
    DebugFileKind, Expect, OnPlay, check_bundle, form_factor, new_release, refuse_other_app,
    refuse_production, release_notes, send_bundle, send_debug_file, version_code, would_send,
    write_release,
};
use serde_json::{Value, json};

use super::{StageOutcome, in_stage, stage_record};
use crate::cli::{StrictFlag, UploadArgs};
use crate::context::Context;

/// The record of what the upload stage sent, in `.droidless/build/upload/`.
const RECORD: &str = "upload.json";

/// The track a release goes to when neither the flag nor `droidless.yml` names one (D30).
const DEFAULT_TRACK: &str = "internal";

/// Whether a bundle check that would only warn fails: `--strict`, else `checks.strict` of
/// `droidless.yml`, else not.
pub(super) fn strict(project: Option<&ProjectFile>, flag: &StrictFlag) -> bool {
    flag.strict
        || project
            .and_then(|file| file.checks.as_ref())
            .and_then(|checks| checks.strict)
            .unwrap_or(false)
}

/// The track a release goes to: the flag, else `release.track` of `droidless.yml`, else
/// `internal`; a name Play can take, with a form factor it knows.
///
/// # Errors
///
/// Fails in the `usage` stage for a name that is not a path segment or has an unknown prefix.
pub(super) fn release_track(project: Option<&ProjectFile>, flag: Option<&str>) -> Result<String> {
    let track = flag
        .map(str::to_owned)
        .or_else(|| {
            project
                .and_then(|file| file.release.as_ref())
                .and_then(|release| release.track.clone())
        })
        .unwrap_or_else(|| DEFAULT_TRACK.to_owned());
    segment("track", &track)?;
    form_factor(&track)?;
    Ok(track)
}

/// The release notes of `play/release-notes/`, none when the project has no `play/` directory
/// (D15).
///
/// # Errors
///
/// Fails in the `listing` stage when the directory cannot be read or `store validate` refuses
/// a notes file.
pub(super) fn local_notes(context: &Context<'_>) -> Result<Vec<LocalizedText>> {
    match load(&context.play_dir()?)? {
        Some(local) => release_notes(&local),
        None => Ok(Vec::new()),
    }
}

/// `droidless upload`: reads the bundle and refuses what Play would, before any token; then, in
/// one edit, sends the bundle (or finds it on Play), writes the release and commits. Under
/// `--dry-run` it reads what Play holds and sends nothing. Without a file it takes the bundle the
/// sign stage kept, and records what it did in `.droidless/build/upload/upload.json` (D25).
///
/// # Errors
///
/// Fails in the `upload` stage when there is no file and the sign stage has not finished or its
/// bundle changed since; in the `usage` stage without a valid `--app`, for a bundle of another app, for a
/// production track, and for a status or fraction that do not fit; in the `check` stage for a
/// bundle it cannot read, a debuggable or unsigned one, and a version code Play holds with other
/// contents; in the `listing` stage for release notes `store validate` refuses; and in the
/// `upload` stage when Google refuses a request.
pub(crate) fn upload_stage(context: &mut Context<'_>, args: &UploadArgs) -> Result<StageOutcome> {
    let dir = BuildDir::new(&context.project_dir()?);
    let (file, piped) = match &args.file {
        Some(file) => (file.clone(), false),
        None => (signed_bundle(&dir)?, true),
    };
    // What the build stage kept beside the bundle goes with it (a file given by hand has none).
    let debug = if piped {
        debug_files(&dir)?
    } else {
        Vec::new()
    };
    let bundle = read_bundle(&file)?;
    let app = context.require_app()?.to_owned();
    refuse_other_app(&bundle, &app)?;
    let project = context.project_file()?;
    let track = release_track(project, args.track.as_deref())?;
    refuse_production(&track, "upload")?;
    let wanted = args.release.wanted(project)?;
    let notes = local_notes(context)?;
    for warning in check_bundle(
        &bundle,
        &app,
        &track,
        context.seams.clock.now(),
        Expect::Signed,
        strict(project, &args.strict),
    )? {
        context.ui.message(&warning);
    }
    let code = version_code(&bundle)?;
    let release = new_release(&[code], &wanted, args.release.name.as_deref(), notes);
    let status = release
        .status
        .as_ref()
        .map_or("", |status| status.as_str())
        .to_owned();
    let dry_run = args.dry.dry_run;
    let started = rfc3339(context.seams.clock.now());
    let play = context.play()?;
    let changed = play
        .change(&app, args.commit.options(), |edit| {
            if dry_run {
                let found = would_send(edit, &bundle)?;
                return Ok(Change::Discard(found == OnPlay::Held));
            }
            let sent = send_bundle(edit, &bundle)?;
            for kept in &debug {
                send_debug_file(edit, code, kept.kind, &kept.path)?;
            }
            write_release(edit, &track, release)?;
            Ok(Change::Commit(sent.reused))
        })
        .map_err(|error| error.restaged(Stage::Account, Stage::Upload))?;
    let reused = changed.value;
    let committed = changed.committed.is_some();
    let rollout = match wanted.user_fraction {
        Some(fraction) => format!("{status}, {fraction}"),
        None => status.clone(),
    };
    let human = match (committed, reused) {
        (true, false) => {
            format!("Uploaded version {code} to {app} and released it on {track} ({rollout}).")
        }
        (true, true) => {
            format!("Found version {code} on Play already; released it on {track} ({rollout}).")
        }
        (false, false) => {
            format!("Would upload version {code} to {app} and release it on {track} ({rollout}).")
        }
        (false, true) => format!(
            "Would find version {code} on Play already, and release it on {track} ({rollout})."
        ),
    };
    let human = with_debug_files(human, &debug);
    let mut json = json!({
        "debugFiles": debug.iter().map(Kept::json).collect::<Vec<_>>(),
        "packageName": app,
        "versionCode": code,
        "sha256": bundle.sha256,
        "track": track,
        "status": status,
        "userFraction": wanted.user_fraction,
        "reused": reused,
        "committed": committed,
    });
    if piped && committed {
        let received = FileRecord {
            file: file.display().to_string(),
            sha256: bundle.sha256.clone(),
        };
        let uploaded = rfc3339(context.seams.clock.now());
        let mut record = json.clone();
        if let Some(fields) = record.as_object_mut() {
            fields.insert("file".to_owned(), json!(file.display().to_string()));
            fields.insert("uploadedAt".to_owned(), json!(uploaded));
        }
        let partial = dir.begin(StageName::Upload)?;
        in_stage(&partial, || {
            fs::create_file(
                &partial.path().join(RECORD),
                format!("{record:#}\n").as_bytes(),
            )
        })?;
        let stage = stage_record(context, StageName::Upload, &started, Some(received), None);
        partial.finish(&stage)?;
    }
    if let Some(fields) = json.as_object_mut() {
        fields.insert("dryRun".to_owned(), json!(dry_run));
    }
    Ok(StageOutcome {
        stage: StageName::Upload,
        human,
        json,
    })
}

/// `droidless upload`.
///
/// # Errors
///
/// Fails as [`upload_stage`] does.
pub(crate) fn upload(context: &mut Context<'_>, args: &UploadArgs) -> Result<()> {
    upload_stage(context, args)?.show(context)
}

/// A file the build stage kept beside the bundle, to go with it to Play.
struct Kept {
    kind: DebugFileKind,
    path: PathBuf,
    bytes: u64,
}

impl Kept {
    fn name(&self) -> String {
        self.path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    fn json(&self) -> Value {
        json!({"type": self.kind.as_str(), "file": self.name(), "bytes": self.bytes})
    }
}

/// The mapping and the native debug symbols the build stage kept, checked against its record.
///
/// # Errors
///
/// Fails in the `upload` stage when a file changed since the build stage wrote it, or the record
/// names one droidless does not send.
fn debug_files(dir: &BuildDir) -> Result<Vec<Kept>> {
    let mut kept = Vec::new();
    for path in dir.debug_files(StageName::Upload)? {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let kind = match name.as_str() {
            MAPPING_FILE => DebugFileKind::Mapping,
            NATIVE_SYMBOLS_FILE => DebugFileKind::NativeSymbols,
            _ => {
                return Err(Error::new(
                    Stage::Upload,
                    format!("droidless does not send {name}, which the build stage's record lists"),
                )
                .with_fix("run droidless run --from build"));
            }
        };
        let bytes = fs::open(&path)?.len();
        kept.push(Kept { kind, path, bytes });
    }
    Ok(kept)
}

/// `human`, ending with what went with the bundle: `, with the R8 mapping and the native debug
/// symbols.`
fn with_debug_files(human: String, debug: &[Kept]) -> String {
    let names: Vec<&str> = debug
        .iter()
        .map(|kept| match kept.kind {
            DebugFileKind::Mapping => "the R8 mapping",
            DebugFileKind::NativeSymbols => "the native debug symbols",
        })
        .collect();
    if names.is_empty() {
        return human;
    }
    let sentence = human.strip_suffix('.').unwrap_or(&human);
    format!("{sentence}, with {}.", names.join(" and "))
}

/// The bundle the sign stage kept.
fn signed_bundle(dir: &BuildDir) -> Result<PathBuf> {
    if !dir.complete()?.contains(&StageName::Sign) {
        return Err(
            Error::new(Stage::Upload, "no signed bundle in .droidless/build/sign")
                .with_fix("run droidless sign, or pass the .aab file"),
        );
    }
    dir.input(StageName::Upload)
}

#[cfg(test)]
#[path = "upload_test.rs"]
mod tests;
