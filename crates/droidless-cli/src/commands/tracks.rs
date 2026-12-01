//! `droidless tracks …`: an app's release tracks, and new closed testing tracks.

use droidless_core::{Error, Result, Stage, quoted};
use droidless_play::Change;
use droidless_play::call::segment;
use droidless_play::generated::edits::tracks;
use droidless_play::types::{Track, TrackConfig, TrackConfigFormFactor, TrackConfigType};
use serde_json::json;

use crate::cli::{TrackName, TracksCreateArgs};
use crate::context::Context;

/// How much of a typed prefix an error shows.
const MAX_SHOWN: usize = 40;

/// What a track with no release prints after its name.
const EMPTY: &str = "(empty)";

/// What a release prints for a status or version codes Google leaves out.
const NONE: &str = "-";

/// `droidless tracks list`: every track of the app with its releases, read in an edit that is
/// then deleted.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, and in the `account` stage when Google
/// refuses the edit or the read.
pub(crate) fn list(context: &mut Context<'_>) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let found = context.play()?.read(&app, |edit| {
        edit.call(tracks::list(edit.package(), edit.id())?)
    })?;
    let found = found.tracks.unwrap_or_default();
    let human = if found.is_empty() {
        "No tracks found.".to_owned()
    } else {
        found.iter().map(lines).collect::<Vec<_>>().join("\n")
    };
    context
        .ui
        .result(&human, &json!({ "packageName": app, "tracks": found }))
}

/// `droidless tracks show`: one track as Google sends it.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or with a track that is empty, `.` or `..`,
/// and in the `account` stage when Google refuses the edit or has no such track.
pub(crate) fn show(context: &mut Context<'_>, args: &TrackName) -> Result<()> {
    let app = context.require_app()?.to_owned();
    segment("track", &args.track)?;
    let found = context.play()?.read(&app, |edit| {
        edit.call(tracks::get(edit.package(), edit.id(), &args.track)?)
    })?;
    context.ui.result(&lines(&found), &found)
}

/// One line for each release of `track`: the track, the status, the version codes and the
/// fraction of users; a track without releases is one line.
fn lines(track: &Track) -> String {
    let name = track.track.as_deref().unwrap_or(NONE);
    let releases = track.releases.as_deref().unwrap_or_default();
    if releases.is_empty() {
        return format!("{name}  {EMPTY}");
    }
    releases
        .iter()
        .map(|release| {
            let status = release
                .status
                .as_ref()
                .map_or(NONE, |status| status.as_str());
            let codes = release
                .version_codes
                .as_deref()
                .filter(|codes| !codes.is_empty())
                .map_or_else(|| NONE.to_owned(), |codes| codes.join(","));
            let mut line = format!("{name}  {status}  {codes}");
            if let Some(fraction) = release.user_fraction {
                line.push_str(&format!("  {fraction}"));
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The form factor a new track's name asks for: its prefix, or the default one without a prefix.
fn form_factor(name: &str) -> Result<TrackConfigFormFactor> {
    let Some((prefix, _)) = name.split_once(':') else {
        return Ok(TrackConfigFormFactor::Default);
    };
    match prefix {
        "wear" => Ok(TrackConfigFormFactor::Wear),
        "automotive" => Ok(TrackConfigFormFactor::Automotive),
        "tv" | "android_xr" => Err(Error::new(
            Stage::Usage,
            "the API creates closed tracks only for the default, wear and automotive form factors",
        )
        .with_fix("create tv and android_xr tracks in Play Console")),
        _ => Err(Error::new(
            Stage::Usage,
            format!(
                "the track name starts with \"{}\", which is not a form factor prefix",
                quoted(prefix, MAX_SHOWN)
            ),
        )
        .with_fix("use the prefix wear: or automotive:, or no prefix")),
    }
}

/// `droidless tracks create`: a closed testing track named `TRACK`, unless the app has one by
/// that name; nothing is sent then, or under `--dry-run`.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or with a name the API cannot create, and
/// in the `account` stage when Google refuses the edit, the track or the commit.
pub(crate) fn create(context: &mut Context<'_>, args: &TracksCreateArgs) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let factor = form_factor(&args.track)?;
    let dry_run = args.dry.dry_run;
    let changed = context
        .play()?
        .change(&app, args.commit.options(), |edit| {
            let found = edit.call(tracks::list(edit.package(), edit.id())?)?;
            let exists = found
                .tracks
                .unwrap_or_default()
                .iter()
                .any(|track| track.track.as_deref() == Some(args.track.as_str()));
            if exists || dry_run {
                return Ok(Change::Discard(exists));
            }
            let config = TrackConfig {
                form_factor: Some(factor.clone()),
                track: Some(args.track.clone()),
                r#type: Some(TrackConfigType::ClosedTesting),
                ..TrackConfig::default()
            };
            edit.call(tracks::create(edit.package(), edit.id(), &config)?)?;
            Ok(Change::Commit(false))
        })?;
    let created = changed.committed.is_some();
    let human = if created {
        format!("Created track {} in {app}.", args.track)
    } else if changed.value {
        format!("{app} already has the track {}.", args.track)
    } else {
        format!("Would create track {} in {app}.", args.track)
    };
    context.ui.result(
        &human,
        &json!({
            "packageName": app,
            "track": args.track,
            "formFactor": factor.as_str(),
            "created": created,
            "dryRun": dry_run,
            "committed": created,
        }),
    )
}

#[cfg(test)]
#[path = "tracks_test.rs"]
mod tests;
