//! `droidless release …`: releases of builds that are on Play.

use droidless_core::{Error, Result, Stage, quoted};
use droidless_play::call::segment;
use droidless_play::generated::edits::tracks;
use droidless_play::types::{LocalizedText, TrackRelease, TrackReleaseStatus};
use droidless_play::{Change, Edit};
use droidless_store::{
    choose_release, codes_on_play, form_factor, new_release, refuse_production, write_release,
};
use serde_json::json;

use super::upload::{local_notes, release_track};
use crate::cli::{ReleaseCreateArgs, ReleaseNotesArgs, ReleasePromoteArgs};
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
    context.require_no_overlay()?;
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
    context.require_no_overlay()?;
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
    context.require_no_overlay()?;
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
