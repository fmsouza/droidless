//! `droidless testers …`: the Google Groups that test a track.

use droidless_core::{Error, Result, Stage, quoted};
use droidless_play::Change;
use droidless_play::call::{closed_testing_refusal, segment};
use droidless_play::generated::edits::testers;
use droidless_play::types::Testers;
use serde_json::json;

use super::address;
use crate::cli::{TestersChange, TestersTrack};
use crate::context::Context;

/// How much of a typed group an error shows.
const MAX_SHOWN: usize = 60;

/// What `list` adds for the testers the API does not return.
const EMAIL_LISTS: &str =
    "Email lists of testers are kept in Play Console only; droidless cannot read them.";

/// What `list` prints for a track without groups.
const NO_GROUPS: &str = "No Google Groups test this track. A track that uses closed testing in \
     Play Console may have testers the API cannot see.";

/// `droidless testers list`: the Google Groups that test the track, read in an edit that is then
/// deleted. Email lists are not in the API, and the output says so.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or with a track that is empty, `.` or `..`,
/// and in the `account` stage when Google refuses the edit or the read.
pub(crate) fn list(context: &mut Context<'_>, args: &TestersTrack) -> Result<()> {
    let app = context.require_app()?.to_owned();
    segment("track", &args.track)?;
    let groups = current(context, &app, &args.track)?;
    let mut human = if groups.is_empty() {
        NO_GROUPS.to_owned()
    } else {
        groups.join("\n")
    };
    human.push('\n');
    human.push_str(EMAIL_LISTS);
    context.ui.result(
        &human,
        &json!({
            "packageName": app,
            "track": args.track,
            "googleGroups": groups,
            "notChecked": ["emailLists"],
        }),
    )
}

/// The groups of the track now.
fn current(context: &Context<'_>, app: &str, track: &str) -> Result<Vec<String>> {
    let found = context
        .play()?
        .read(app, |edit| {
            edit.call(testers::get(edit.package(), edit.id(), track)?)
        })
        .map_err(|error| closed_testing_refusal(error, track))?;
    Ok(found.google_groups.unwrap_or_default())
}

/// The groups the user typed, each checked to be an address, without repeats (compared without
/// case), in the order given.
fn typed(args: &TestersChange) -> Result<Vec<String>> {
    let mut groups: Vec<String> = Vec::new();
    for group in &args.groups {
        let group = address(group, || {
            Error::new(
                Stage::Usage,
                format!(
                    "{} is not a Google Group's address",
                    quoted(group, MAX_SHOWN)
                ),
            )
            .with_fix("pass the group's email address, such as testers@example.com")
        })?;
        if !contains(&groups, group) {
            groups.push(group.to_owned());
        }
    }
    Ok(groups)
}

/// Whether `groups` has `group`, compared without case.
fn contains(groups: &[String], group: &str) -> bool {
    groups.iter().any(|found| found.eq_ignore_ascii_case(group))
}

/// The plural of "Google Group" for `count`.
fn noun(count: usize) -> &'static str {
    if count == 1 {
        "Google Group"
    } else {
        "Google Groups"
    }
}

/// What a change found and decided.
struct Planned {
    /// The groups added or removed.
    changed: Vec<String>,
    /// The groups the track has after the change.
    groups: Vec<String>,
}

/// The testers to send in place of `found`, the testers as read: `testers.update` replaces the
/// whole resource, so it starts from what was read, and a field the pin does not list is sent
/// back as Google gave it.
fn replacement(found: Testers, planned: &Planned) -> Testers {
    Testers {
        google_groups: Some(planned.groups.clone()),
        ..found
    }
}

/// `droidless testers add`: the given groups that do not already test the track; nothing is sent
/// when there are none, or under `--dry-run`.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, with a track that is empty, `.` or `..`, or
/// with a group that is not an address, and in the `account` stage when Google refuses the edit,
/// the testers or the commit.
pub(crate) fn add(context: &mut Context<'_>, args: &TestersChange) -> Result<()> {
    let app = context.require_app()?.to_owned();
    segment("track", &args.track.track)?;
    let wanted = typed(args)?;
    let track = args.track.track.as_str();
    let dry_run = args.dry.dry_run;
    let changed = context
        .play()?
        .change(&app, args.commit.options(), |edit| {
            let mut found = edit.call(testers::get(edit.package(), edit.id(), track)?)?;
            let mut groups = found.google_groups.take().unwrap_or_default();
            let added: Vec<String> = wanted
                .iter()
                .filter(|group| !contains(&groups, group))
                .cloned()
                .collect();
            groups.extend(added.iter().cloned());
            let planned = Planned {
                changed: added,
                groups,
            };
            if planned.changed.is_empty() || dry_run {
                return Ok(Change::Discard(planned));
            }
            let body = replacement(found, &planned);
            edit.call(testers::update(edit.package(), edit.id(), track, &body)?)?;
            Ok(Change::Commit(planned))
        })
        .map_err(|error| closed_testing_refusal(error, track))?;
    let committed = changed.committed.is_some();
    let planned = changed.value;
    let human = if planned.changed.is_empty() {
        format!("Every group given already tests {track}.")
    } else if committed {
        format!(
            "Added {} {} to the testers of {track}.",
            planned.changed.len(),
            noun(planned.changed.len())
        )
    } else {
        format!(
            "Would add {} {} to the testers of {track}.",
            planned.changed.len(),
            noun(planned.changed.len())
        )
    };
    context.ui.result(
        &human,
        &json!({
            "packageName": app,
            "track": track,
            "added": planned.changed,
            "googleGroups": planned.groups,
            "dryRun": dry_run,
            "committed": committed,
        }),
    )
}

/// `droidless testers remove`: the given groups that test the track, after a confirmation; the
/// others are reported and skipped. Nothing is sent when none is left, when the user declines, or
/// under `--dry-run`.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, with a track that is empty, `.` or `..`, or
/// with a group that is not an address, in the `input` stage when the question cannot be asked,
/// and in the `account` stage when Google refuses the edit, the testers or the commit.
pub(crate) fn remove(context: &mut Context<'_>, args: &TestersChange) -> Result<()> {
    let app = context.require_app()?.to_owned();
    segment("track", &args.track.track)?;
    let unwanted = typed(args)?;
    let track = args.track.track.as_str();
    let dry_run = args.dry.dry_run;
    let play = context.play()?;
    let changed = play
        .change(&app, args.commit.options(), |edit| {
            let mut found = edit.call(testers::get(edit.package(), edit.id(), track)?)?;
            let groups = found.google_groups.take().unwrap_or_default();
            let (removed, kept): (Vec<String>, Vec<String>) = groups
                .into_iter()
                .partition(|group| contains(&unwanted, group));
            for group in unwanted.iter().filter(|group| !contains(&removed, group)) {
                context.ui.message(&format!(
                    "{} does not test {track}; skipped.",
                    quoted(group, MAX_SHOWN)
                ));
            }
            let planned = Planned {
                changed: removed,
                groups: kept,
            };
            if planned.changed.is_empty() || dry_run {
                return Ok(Change::Discard(planned));
            }
            let question = format!(
                "Remove {} {} from the testers of {track}?",
                planned.changed.len(),
                noun(planned.changed.len())
            );
            if !context.confirm(&question)? {
                return Ok(Change::Discard(planned));
            }
            let body = replacement(found, &planned);
            edit.call(testers::update(edit.package(), edit.id(), track, &body)?)?;
            Ok(Change::Commit(planned))
        })
        .map_err(|error| closed_testing_refusal(error, track))?;
    let committed = changed.committed.is_some();
    let planned = changed.value;
    let count = planned.changed.len();
    let human = if count == 0 {
        format!("No group given tests {track}.")
    } else if committed {
        format!(
            "Removed {count} {} from the testers of {track}.",
            noun(count)
        )
    } else if dry_run {
        format!(
            "Would remove {count} {} from the testers of {track}.",
            noun(count)
        )
    } else {
        format!("Kept the testers of {track}.")
    };
    context.ui.result(
        &human,
        &json!({
            "packageName": app,
            "track": track,
            "removed": planned.changed,
            "googleGroups": planned.groups,
            "dryRun": dry_run,
            "committed": committed,
        }),
    )
}

#[cfg(test)]
#[path = "testers_test.rs"]
mod tests;
