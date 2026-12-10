//! `droidless release …`: releases of builds that are on Play.

use droidless_artifact::read_bundle;
use droidless_core::{Error, Result, Stage, quoted};
use droidless_manifest::{ProjectFile, ReleaseStatus, load};
use droidless_play::call::segment;
use droidless_play::generated::applications::tracks::releases;
use droidless_play::generated::edits::tracks;
use droidless_play::types::{
    LocalizedText, ReleaseSummary, Track, TrackRelease, TrackReleaseStatus,
};
use droidless_play::{Change, Edit};
use droidless_store::{
    Check, Outcome as Submit, Rollout, Severity, SubmitOptions, Wanted, choose_release,
    codes_on_play, form_factor, is_production, new_release, refuse_other_app, refuse_production,
    refuse_unreviewed_release, rolled_out, version_code, write_release,
};
use serde_json::{Value, json};

use super::release_review::send_for_submit;
use super::upload::{local_notes, release_track, strict};
use crate::cli::{
    ReleaseCreateArgs, ReleaseNotesArgs, ReleasePromoteArgs, ReleaseStatusArgs, ReleaseSubmitArgs,
    RolloutSetArgs, RolloutTarget,
};
use crate::context::Context;

/// How much of a name or a list of codes a message shows.
const MAX_SHOWN: usize = 40;

/// `droidless release create`: releases bundles Play already holds on a testing track, with the
/// notes of `play/release-notes/` when the project has any (D15). Under `--dry-run` it checks
/// the codes and sends nothing.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, for a production track, and for a status
/// or fraction that do not fit; in the `listing` stage for release notes `store validate`
/// refuses; and in the `account` stage for a version code Play does not hold or when Google
/// refuses a request.
pub(crate) fn create(context: &mut Context<'_>, args: &ReleaseCreateArgs) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let project = context.project_file()?;
    let track = release_track(project, args.track.as_deref())?;
    refuse_production(&track, "release create")?;
    let wanted = args.release.wanted(project)?;
    let notes = local_notes(context)?;
    let release = new_release(
        &args.version_codes,
        &wanted,
        args.release.name.as_deref(),
        notes,
    );
    let dry_run = args.dry.dry_run;
    let changed = context
        .play()?
        .change(&app, args.commit.options(), |edit| {
            let held = codes_on_play(edit)?;
            if let Some(missing) = args.version_codes.iter().find(|code| !held.contains(code)) {
                return Err(Error::new(
                    Stage::Account,
                    format!("version code {missing} is not on Play for {app}"),
                )
                .with_fix("upload it first with droidless upload <file>"));
            }
            if dry_run {
                return Ok(Change::Discard(release));
            }
            write_release(edit, &track, release.clone())?;
            Ok(Change::Commit(release))
        })?;
    let sent = changed.value;
    let human = format!(
        "{} {} on {track} ({}).",
        if dry_run { "Would release" } else { "Released" },
        codes_of(&sent),
        status_of(&sent),
    );
    context.ui.result(
        &human,
        &json!({
            "packageName": app,
            "track": track,
            "release": sent,
            "changed": true,
            "committed": changed.committed.is_some(),
            "dryRun": dry_run,
        }),
    )
}

/// `droidless release promote`: copies the release of `--from` (its version codes, name and
/// notes) to the testing track `--to`, with the status and fraction of D14. The source is not
/// changed.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, for a production target, for a status or
/// fraction that do not fit, and when `--from` holds no release or several that can be
/// promoted; and in the `account` stage when Google refuses a request.
pub(crate) fn promote(context: &mut Context<'_>, args: &ReleasePromoteArgs) -> Result<()> {
    let app = context.require_app()?.to_owned();
    segment("track", &args.from)?;
    form_factor(&args.from)?;
    segment("track", &args.to)?;
    form_factor(&args.to)?;
    refuse_production(&args.to, "release promote")?;
    if args.from == args.to {
        let track = quoted(&args.to, MAX_SHOWN);
        return Err(
            Error::new(Stage::Usage, format!("--from and --to are both {track}")).with_fix(
                "promote to another track, or run droidless release rollout to change this one",
            ),
        );
    }
    let wanted = args.release.wanted(context.project_file()?)?;
    let dry_run = args.dry.dry_run;
    let changed = context
        .play()?
        .change(&app, args.commit.options(), |edit| {
            let from = edit.call(tracks::get(edit.package(), edit.id(), &args.from)?)?;
            let source = choose_release(
                &from,
                args.version_code,
                &|release| {
                    matches!(
                        release.status,
                        Some(TrackReleaseStatus::Completed | TrackReleaseStatus::InProgress)
                    )
                },
                "is completed or in progress",
            )?;
            let name = args.release.name.as_deref().or(source.name.as_deref());
            let mut release = new_release(
                &[],
                &wanted,
                name,
                source.release_notes.clone().unwrap_or_default(),
            );
            release.version_codes = source.version_codes.clone();
            if dry_run {
                return Ok(Change::Discard(release));
            }
            write_release(edit, &args.to, release.clone())?;
            Ok(Change::Commit(release))
        })?;
    let sent = changed.value;
    let human = format!(
        "{} {} from {} to {} ({}).",
        if dry_run { "Would promote" } else { "Promoted" },
        codes_of(&sent),
        args.from,
        args.to,
        status_of(&sent),
    );
    context.ui.result(
        &human,
        &json!({
            "packageName": app,
            "from": args.from,
            "track": args.to,
            "release": sent,
            "changed": true,
            "committed": changed.committed.is_some(),
            "dryRun": dry_run,
        }),
    )
}

/// `droidless release notes`: replaces the notes of one release with `play/release-notes/`
/// (D15). Nothing is sent when the release already has them.
///
/// # Errors
///
/// Fails in the `listing` stage when `play/release-notes/` holds no notes or one `store
/// validate` refuses; in the `usage` stage without a valid `--app` and when the track holds no
/// release or several that can be annotated; and in the `account` stage when Google refuses a
/// request.
pub(crate) fn notes(context: &mut Context<'_>, args: &ReleaseNotesArgs) -> Result<()> {
    let app = context.require_app()?.to_owned();
    segment("track", &args.track)?;
    form_factor(&args.track)?;
    let local = local_notes(context)?;
    if local.is_empty() {
        return Err(
            Error::new(Stage::Listing, "play/release-notes/ has no notes")
                .with_fix("write play/release-notes/<language>.txt"),
        );
    }
    let dry_run = args.dry.dry_run;
    let changed = context
        .play()?
        .change(&app, args.commit.options(), |edit| {
            let found = edit.call(tracks::get(edit.package(), edit.id(), &args.track)?)?;
            let release = choose_for_notes(&found, args.version_code)?;
            if same_notes(release.release_notes.as_deref().unwrap_or_default(), &local) {
                return Ok(Change::Discard((release, false)));
            }
            refuse_unreviewed_release(edit, &args.track, &release)?;
            let mut next = release;
            next.release_notes = Some(local.clone());
            if dry_run {
                return Ok(Change::Discard((next, true)));
            }
            send(edit, &args.track, next.clone())?;
            Ok(Change::Commit((next, true)))
        })?;
    let (release, differs) = changed.value;
    let committed = changed.committed.is_some();
    let codes = codes_of(&release);
    let track = &args.track;
    let human = if !differs {
        format!("The notes of {codes} on {track} are already as play/release-notes/ has them.")
    } else if committed {
        format!(
            "Set the notes of {codes} on {track} in {} language(s).",
            local.len()
        )
    } else {
        format!(
            "Would set the notes of {codes} on {track} in {} language(s).",
            local.len()
        )
    };
    context.ui.result(
        &human,
        &json!({
            "packageName": app,
            "track": args.track,
            "release": release,
            "changed": differs,
            "committed": committed,
            "dryRun": dry_run,
        }),
    )
}

/// `droidless release submit`: the only way to the production track (D11). The bundle is read
/// and the flags are settled before any token; then the pre-flight runs, and when no check fails
/// and the user agrees, the bundle (when given) is sent, the release written and the edit
/// committed, which sends it to review (D22).
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, for a track that is not a production
/// track, for `--hold-review`, for a bundle of another app and for a status or fraction that do
/// not fit; in the `check` stage for a bundle it cannot read; in the `release` stage when a check
/// fails (21) or a release is in review (22); in the `input` stage when the question cannot be
/// asked; in the `web` stage when the release waits for the Console's "send for review" (with a
/// session held, as `release review send` ends: its checklist when changes wait); and in
/// the `account` stage when Google refuses a request.
pub(crate) fn submit(context: &mut Context<'_>, args: &ReleaseSubmitArgs) -> Result<()> {
    if args.commit.hold_review {
        return Err(
            Error::new(Stage::Usage, "release submit sends the release to review")
                .with_fix("run it without --hold-review"),
        );
    }
    let bundle = args.bundle.as_deref().map(read_bundle).transpose()?;
    let app = context.require_app()?.to_owned();
    if let Some(bundle) = &bundle {
        refuse_other_app(bundle, &app)?;
    }
    let track = args.track.as_str();
    segment("track", track)?;
    form_factor(track)?;
    if !is_production(track) {
        return Err(Error::new(
            Stage::Usage,
            format!(
                "release submit sends to production, not {}",
                quoted(track, MAX_SHOWN)
            ),
        )
        .with_fix("use a production track, or droidless release create for a testing track"));
    }
    let code = match (&bundle, args.version_code) {
        (Some(bundle), _) => version_code(bundle)?,
        (None, Some(code)) => code,
        (None, None) => {
            return Err(
                Error::new(Stage::Usage, "no bundle and no version code given")
                    .with_fix("pass --bundle <file> or --version-code <n>"),
            );
        }
    };
    let project = context.project_file()?.cloned();
    let wanted = args.release.wanted(project.as_ref())?;
    refuse_unreviewed(&wanted, args, project.as_ref())?;
    let local = load(&context.play_dir()?)?;
    let developer = context.developer()?.map(str::to_owned);
    let options = SubmitOptions {
        track,
        bundle: bundle.as_ref(),
        version_code: code,
        wanted,
        name: args.release.name.as_deref(),
        commit: args.commit.options(),
        dry_run: args.dry.dry_run,
        developer: developer.as_deref(),
        now: context.seams.clock.now(),
        workers: context.seams.media_workers,
        strict: strict(project.as_ref(), &args.strict),
    };
    let play = context.play()?;
    let mut asked = false;
    let mut approve = |found: &[Check]| {
        asked = true;
        context.ui.message(&check_lines(found));
        context.confirm(&format!(
            "Send version {code} of {app} to review on {track}?"
        ))
    };
    let submitted = match droidless_store::submit(
        &play,
        &app,
        local.as_ref(),
        project.as_ref(),
        &options,
        &mut approve,
    ) {
        // The release waits for the Console's "send for review": with a session, the CLI sends
        // it (the store cannot reach the Console).
        Err(waits)
            if waits.stage() == Stage::WebSession && context.console_session()?.is_some() =>
        {
            return Err(send_for_submit(context, waits));
        }
        submitted => submitted?,
    };
    let failing = submitted
        .checks
        .iter()
        .filter(|check| check.ok == Some(false) && check.severity == Severity::Error)
        .count();
    let outcome = match submitted.outcome {
        Submit::Submitted => format!("Sent version {code} of {app} to review on {track}."),
        Submit::DryRun if submitted.declined => String::from("Sent nothing."),
        Submit::DryRun => {
            format!("Dry run: would send version {code} of {app} to review on {track}.")
        }
        Submit::PreflightFailed => format!("Sent nothing: {}.", counted(failing, "check failed")),
        Submit::AlreadyInReview => format!("Sent nothing: a release of {app} is in review."),
    };
    let human = if asked {
        outcome
    } else {
        format!("{}\n{outcome}", check_lines(&submitted.checks))
    };
    let reviewed = submitted.outcome == Submit::Submitted && submitted.committed;
    context.ui.result(
        &human,
        &json!({
            "outcome": submitted.outcome,
            "packageName": app,
            "track": track,
            "versionCode": code,
            "checks": submitted.checks,
            "sent": submitted.sent,
            "committed": submitted.committed,
            "sentForReview": reviewed,
            "dryRun": args.dry.dry_run,
            "declined": submitted.declined,
        }),
    )?;
    if submitted.outcome == Submit::AlreadyInReview {
        return Err(
            Error::new(Stage::InReview, format!("a release of {app} is in review"))
                .with_fix("wait for it to end, or run it again with --if-in-review cancel"),
        );
    }
    if submitted.outcome == Submit::PreflightFailed {
        return Err(
            Error::new(Stage::Preflight, counted(failing, "check failed"))
                .with_fix("fix them and run it again"),
        );
    }
    Ok(())
}

/// Refuses a status Google does not send to review: a draft, and a halted release (D14, D22).
fn refuse_unreviewed(
    wanted: &Wanted,
    args: &ReleaseSubmitArgs,
    project: Option<&ProjectFile>,
) -> Result<()> {
    let word = match wanted.status {
        ReleaseStatus::Draft => "draft",
        ReleaseStatus::Halted => "halted",
        ReleaseStatus::InProgress | ReleaseStatus::Completed => return Ok(()),
    };
    let from_file = args.release.status.is_none()
        && project
            .and_then(|file| file.release.as_ref())
            .is_some_and(|section| section.status.is_some());
    let cause = if from_file {
        format!(
            "release.status in droidless.yml is {word}, and release submit sends a release to \
             review, which a {word} release is not"
        )
    } else {
        format!("release submit sends a release to review, and a {word} release is not reviewed")
    };
    Err(Error::new(Stage::Usage, cause)
        .with_fix("pass --status completed, or --status inProgress with --fraction"))
}

/// `3 checks failed`, `1 check failed`.
fn counted(count: usize, what: &str) -> String {
    let (noun, rest) = what.split_once(' ').unwrap_or((what, ""));
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{plural} {rest}")
}

/// One line per check: `✓` passed, `✗` failed, `!` failed as a warning, `?` not checked; the fix
/// under it, and for a step of the Console its title and address.
fn check_lines(found: &[Check]) -> String {
    let mut lines = Vec::new();
    for check in found {
        let mark = match (check.ok, check.severity) {
            (Some(true), _) => '\u{2713}',
            (Some(false), Severity::Error) => '\u{2717}',
            (Some(false), Severity::Warning) => '!',
            (None, _) => '?',
        };
        lines.push(format!("{mark} {}: {}", check.id, check.message));
        if let Some(fix) = &check.fix {
            lines.push(format!("    {fix}"));
        }
        if let Some(step) = &check.checklist {
            lines.push(format!("    {}: {}", step.title, step.console));
        }
    }
    lines.join("\n")
}

/// What a rollout command found and did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    /// Already as asked: nothing to send.
    Unchanged,
    /// Under `--dry-run`: the change was worked out, not sent.
    Planned,
    /// The user answered no.
    Declined,
    /// Sent and committed, or refused later by Google.
    Sent,
}

/// `droidless release status`: the releases of every track, or of `--track`, each with the
/// lifecycle state `releases.list` gives it (D9). The tracks are read in an edit that is then
/// deleted; `releases.list` is read after it.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or with a track that is not a track name,
/// and in the `account` stage when Google refuses a read.
pub(crate) fn status(context: &mut Context<'_>, args: &ReleaseStatusArgs) -> Result<()> {
    let app = context.require_app()?.to_owned();
    if let Some(track) = args.track.as_deref() {
        segment("track", track)?;
        form_factor(track)?;
    }
    let play = context.play()?;
    let found: Vec<Track> = play.read(&app, |edit| match args.track.as_deref() {
        Some(track) => Ok(vec![edit.call(tracks::get(
            edit.package(),
            edit.id(),
            track,
        )?)?]),
        None => Ok(edit
            .call(tracks::list(edit.package(), edit.id())?)?
            .tracks
            .unwrap_or_default()),
    })?;
    let mut shown = Vec::new();
    for track in &found {
        let name = track.track.clone().unwrap_or_default();
        let held = track.releases.as_deref().unwrap_or_default();
        let summaries = if held.is_empty() {
            Vec::new()
        } else {
            play.call(releases::list(&format!(
                "applications/{app}/tracks/{name}"
            ))?)?
            .releases
            .unwrap_or_default()
        };
        let rows: Vec<StatusRow> = held
            .iter()
            .map(|release| StatusRow::new(release, &summaries))
            .collect();
        shown.push((name, rows));
    }
    let human = if shown.is_empty() {
        "No tracks found.".to_owned()
    } else {
        shown
            .iter()
            .map(|(name, rows)| {
                if rows.is_empty() {
                    return format!("{name}  (empty)");
                }
                let lines: Vec<String> = rows.iter().map(StatusRow::line).collect();
                format!("{name}\n{}", lines.join("\n"))
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let tracks: Vec<Value> = shown
        .iter()
        .map(|(name, rows)| {
            let releases: Vec<Value> = rows.iter().map(StatusRow::value).collect();
            json!({"track": name, "releases": releases})
        })
        .collect();
    context
        .ui
        .result(&human, &json!({"packageName": app, "tracks": tracks}))
}

/// One release of a track as `release status` shows it.
struct StatusRow {
    name: Option<String>,
    status: Option<String>,
    codes: Vec<String>,
    fraction: Option<f64>,
    /// Google's value, such as `RELEASE_LIFECYCLE_STATE_IN_REVIEW`.
    lifecycle: Option<String>,
}

/// What a word Google leaves out shows as.
const NONE: &str = "-";

impl StatusRow {
    /// The release with the lifecycle state of the summary that holds one of its version codes.
    fn new(release: &TrackRelease, summaries: &[ReleaseSummary]) -> Self {
        let codes = release.version_codes.clone().unwrap_or_default();
        let lifecycle = summaries
            .iter()
            .find(|summary| {
                summary
                    .active_artifacts
                    .as_deref()
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|artifact| artifact.version_code)
                    .any(|code| codes.contains(&code.to_string()))
            })
            .and_then(|summary| summary.release_lifecycle_state.as_ref())
            .map(|state| state.as_str().to_owned());
        Self {
            name: release.name.clone(),
            status: release
                .status
                .as_ref()
                .map(|status| status.as_str().to_owned()),
            codes,
            fraction: release.user_fraction,
            lifecycle,
        }
    }

    /// `name  status  codes  fraction  state`, indented under the track.
    fn line(&self) -> String {
        let codes = if self.codes.is_empty() {
            NONE.to_owned()
        } else {
            self.codes.join(",")
        };
        let fraction = self
            .fraction
            .map_or_else(|| NONE.to_owned(), |fraction| fraction.to_string());
        let state = self.lifecycle.as_deref().map_or_else(
            || NONE.to_owned(),
            |state| {
                state
                    .strip_prefix("RELEASE_LIFECYCLE_STATE_")
                    .unwrap_or(state)
                    .to_lowercase()
                    .replace('_', " ")
            },
        );
        format!(
            "  {}  {}  {codes}  {fraction}  {state}",
            self.name.as_deref().unwrap_or(NONE),
            self.status.as_deref().unwrap_or(NONE),
        )
    }

    fn value(&self) -> Value {
        json!({
            "name": self.name,
            "status": self.status,
            "versionCodes": self.codes,
            "userFraction": self.fraction,
            "releaseLifecycleState": self.lifecycle,
        })
    }
}

/// `droidless release rollout set`: rolls the release out to `FRACTION` of users (D13). The
/// fraction is checked before any token.
///
/// # Errors
///
/// Fails in the `usage` stage for a fraction that is not above 0 and below 1, without a valid
/// `--app`, and when the track holds no release or several the change fits or one it does not;
/// and in the `account` stage when Google refuses a request.
pub(crate) fn rollout_set(context: &mut Context<'_>, args: &RolloutSetArgs) -> Result<()> {
    Wanted::new(ReleaseStatus::InProgress, Some(args.fraction))?;
    rollout(context, &args.target, Rollout::Set(args.fraction))
}

/// A rollout change of the release `target` names (D12, D13). `halt` and `complete` ask first;
/// nothing is sent when the release is already so, under `--dry-run`, or when the user declines.
///
/// # Errors
///
/// As [`rollout_set`], and in the `input` stage when the question cannot be asked.
pub(crate) fn rollout(
    context: &mut Context<'_>,
    target: &RolloutTarget,
    change: Rollout,
) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let track = target.track.as_str();
    segment("track", track)?;
    form_factor(track)?;
    let dry_run = target.dry.dry_run;
    let play = context.play()?;
    let changed = play.change(&app, target.commit.options(), |edit| {
        let found = edit.call(tracks::get(edit.package(), edit.id(), track)?)?;
        let release = pick(&found, target.version_code, change)?;
        let Some(next) = rolled_out(&release, change, track)? else {
            return Ok(Change::Discard((release, Outcome::Unchanged)));
        };
        refuse_unreviewed_release(edit, track, &release)?;
        if dry_run {
            return Ok(Change::Discard((next, Outcome::Planned)));
        }
        let codes = codes_of(&release);
        let question = match change {
            Rollout::Halt => Some(format!("Halt {codes} on {track}?")),
            Rollout::Complete => Some(format!(
                "Complete the rollout of {codes} on {track} to every user?"
            )),
            Rollout::Set(_) | Rollout::Resume => None,
        };
        if let Some(question) = question
            && !context.confirm(&question)?
        {
            return Ok(Change::Discard((release, Outcome::Declined)));
        }
        write_release(edit, track, next.clone())?;
        Ok(Change::Commit((next, Outcome::Sent)))
    })?;
    let (release, outcome) = changed.value;
    let codes = codes_of(&release);
    let verb = match change {
        Rollout::Set(fraction) => format!("the rollout of {codes} on {track} to {fraction}"),
        Rollout::Halt => format!("{codes} on {track}"),
        Rollout::Resume => format!("the rollout of {codes} on {track}"),
        Rollout::Complete => format!("the rollout of {codes} on {track} to every user"),
    };
    let (past, future) = match change {
        Rollout::Set(_) => ("Set", "set"),
        Rollout::Halt => ("Halted", "halt"),
        Rollout::Resume => ("Resumed", "resume"),
        Rollout::Complete => ("Completed", "complete"),
    };
    let human = match outcome {
        Outcome::Unchanged => format!("{codes} on {track} is already so; nothing sent."),
        Outcome::Planned => format!("Would {future} {verb}."),
        Outcome::Declined => format!("Kept {codes} on {track} as it is."),
        Outcome::Sent => format!("{past} {verb}."),
    };
    context.ui.result(
        &human,
        &json!({
            "packageName": app,
            "track": track,
            "release": release,
            "changed": matches!(outcome, Outcome::Planned | Outcome::Sent),
            "committed": changed.committed.is_some(),
            "declined": outcome == Outcome::Declined,
            "dryRun": dry_run,
        }),
    )
}

/// The release a rollout change acts on (D12). Without a version code `halt` takes the only
/// `inProgress` release, else the only `completed` one; and when no release can take the change
/// but exactly one is already in its target state, that one is returned, for `rolled_out` to
/// find nothing to send. A status the change does not list is refused by `rolled_out`.
fn pick(track: &Track, version_code: Option<u32>, change: Rollout) -> Result<TrackRelease> {
    use TrackReleaseStatus::{Completed, Halted, InProgress};
    let purpose = match change {
        Rollout::Set(_) => "can be set",
        Rollout::Halt => "can be halted",
        Rollout::Resume => "can be resumed",
        Rollout::Complete => "can be completed",
    };
    let releases = track.releases.as_deref().unwrap_or_default();
    let with = |wanted: TrackReleaseStatus| {
        releases
            .iter()
            .filter(|release| release.status.as_ref() == Some(&wanted))
            .count()
    };
    if version_code.is_none() {
        let choose = |wanted: TrackReleaseStatus| {
            choose_release(
                track,
                None,
                &|release| release.status.as_ref() == Some(&wanted),
                purpose,
            )
        };
        match change {
            Rollout::Halt if with(InProgress) > 0 => return choose(InProgress),
            Rollout::Halt if with(Completed) > 0 => return choose(Completed),
            Rollout::Halt if with(Halted) == 1 => return choose(Halted),
            Rollout::Complete if with(InProgress) + with(Halted) == 0 && with(Completed) == 1 => {
                return choose(Completed);
            }
            _ => {}
        }
    }
    choose_release(
        track,
        version_code,
        &|release| fits(release, change),
        purpose,
    )
}

/// Whether a rollout change acts on a release of this status (D12).
fn fits(release: &TrackRelease, change: Rollout) -> bool {
    use TrackReleaseStatus::{Completed, Halted, InProgress};
    let status = release.status.as_ref();
    match change {
        Rollout::Halt => matches!(status, Some(InProgress | Completed)),
        _ => matches!(status, Some(InProgress | Halted)),
    }
}

/// The release whose notes change (D12): the only one not completed, else the only completed.
fn choose_for_notes(
    found: &droidless_play::types::Track,
    version_code: Option<u32>,
) -> Result<TrackRelease> {
    let unfinished = |release: &TrackRelease| release.status != Some(TrackReleaseStatus::Completed);
    let any_unfinished = found
        .releases
        .as_deref()
        .unwrap_or_default()
        .iter()
        .any(unfinished);
    if any_unfinished || version_code.is_some() {
        choose_release(found, version_code, &unfinished, "is not completed")
    } else {
        choose_release(
            found,
            None,
            &|release| release.status == Some(TrackReleaseStatus::Completed),
            "is completed",
        )
    }
}

fn send(edit: &Edit<'_>, track: &str, release: TrackRelease) -> Result<()> {
    write_release(edit, track, release).map(|_| ())
}

/// Whether two sets of notes say the same, whatever their order.
fn same_notes(have: &[LocalizedText], wanted: &[LocalizedText]) -> bool {
    let key = |notes: &[LocalizedText]| {
        let mut pairs: Vec<(Option<String>, Option<String>)> = notes
            .iter()
            .map(|note| (note.language.clone(), note.text.clone()))
            .collect();
        pairs.sort();
        pairs
    };
    key(have) == key(wanted)
}

fn codes_of(release: &TrackRelease) -> String {
    quoted(
        &release
            .version_codes
            .as_deref()
            .unwrap_or_default()
            .join(", "),
        MAX_SHOWN,
    )
}

fn status_of(release: &TrackRelease) -> &str {
    release.status.as_ref().map_or("", |status| status.as_str())
}

#[cfg(test)]
#[path = "release_test.rs"]
mod tests;
