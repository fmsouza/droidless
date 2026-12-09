//! `droidless testers …`: the Google Groups that test a track, through the API, and the email
//! lists, through the Play Console session.

use droidless_console::{Console, TrackLists, app_id, console_track, email_lists, write_verified};
use droidless_core::{Error, Result, Stage, quoted};
use droidless_play::Change;
use droidless_play::call::{closed_testing_refusal, segment};
use droidless_play::generated::edits::testers;
use droidless_play::types::Testers;
use droidless_store::declarations::track_lists_checklist;
use serde_json::{Map, Value, json};

use super::address;
use super::email_lists::list_name;
use crate::cli::{TestersChange, TestersTrack};
use crate::context::Context;

/// How much of a typed group an error shows.
const MAX_SHOWN: usize = 60;

/// What `list` adds for the testers the API does not return.
const EMAIL_LISTS: &str = "Email lists are not in the API; droidless testers lists list reads them with a Play Console session.";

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

/// What a change of the groups did: the groups changed and kept, and whether it was committed.
struct GroupsDone {
    planned: Planned,
    committed: bool,
}

/// What a change of the email lists did.
struct ListsDone {
    /// The lists added or removed, by name.
    changed: Vec<String>,
    /// The lists that test the track after the change, by name.
    lists: Vec<String>,
    /// Whether the Testers tab was saved and read back.
    saved: bool,
    /// Whether the user declined the removal.
    declined: bool,
}

/// Whether a change adds to the testers or removes from them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    Add,
    Remove,
}

/// The plural of "email list" for `count`.
fn list_noun(count: usize) -> &'static str {
    if count == 1 {
        "email list"
    } else {
        "email lists"
    }
}

/// The email lists the user named with `--list`, each checked not to be blank, without repeats,
/// in the order given.
fn typed_lists(args: &TestersChange) -> Result<Vec<String>> {
    let mut lists: Vec<String> = Vec::new();
    for name in &args.lists {
        let name = list_name(name)?;
        if !lists.iter().any(|known| known == name) {
            lists.push(name.to_owned());
        }
    }
    Ok(lists)
}

/// The refusal of a list name the developer has no list by.
fn unknown_list(developer: &str, name: &str) -> Error {
    Error::new(
        Stage::Usage,
        format!(
            "developer {developer} has no email list named {}",
            quoted(name, MAX_SHOWN)
        ),
    )
    .with_fix(
        "droidless testers lists list shows the lists; create one with droidless testers lists create",
    )
}

/// The lists half of a change, resolved before anything is committed: the session, the track,
/// the developer's lists and, for a removal, the user's answer. `write` is the Testers tab's
/// change still to save, `None` when nothing is to be written.
struct ListsPlan {
    console: Box<dyn Console>,
    /// The app's Console ID.
    app: String,
    write: Option<(TrackLists, Vec<String>)>,
    done: ListsDone,
}

impl ListsPlan {
    /// Saves the Testers tab's change, if any, and reads it back.
    fn write(&mut self) -> Result<()> {
        if let Some((op, want)) = &self.write {
            write_verified(op, &mut *self.console, &self.app, want)?;
            self.done.saved = true;
        }
        Ok(())
    }
}

/// Plans adding the email lists `names` to the testers of `track_name`, or removing them,
/// through the Play Console session: the track and the developer's lists are read, an unknown
/// name is refused, and a removal is confirmed. Nothing is written: `ListsPlan::write` saves the
/// tab, and nothing is to save when nothing changes, under `--dry-run`, or when the user declines
/// a removal.
fn plan_lists(
    context: &mut Context<'_>,
    package: &str,
    track_name: &str,
    names: &[String],
    direction: Direction,
    dry_run: bool,
) -> Result<ListsPlan> {
    let step = track_lists_checklist(context.developer()?, track_name);
    let mut console = context.console(&step)?;
    let developer = console.developer().to_owned();
    let app = app_id(&mut *console, package)?;
    let track = console_track(&mut *console, &app, track_name)?;
    let lists = email_lists(&mut *console)?;
    let mut want = track.lists.clone();
    let mut changed = Vec::new();
    for name in names {
        let list = lists
            .iter()
            .find(|list| list.name == *name)
            .ok_or_else(|| unknown_list(&developer, name))?;
        let at = want.iter().position(|id| *id == list.id);
        match (direction, at) {
            (Direction::Add, None) => {
                want.push(list.id.clone());
                changed.push(name.clone());
            }
            (Direction::Remove, Some(at)) => {
                want.remove(at);
                changed.push(name.clone());
            }
            (Direction::Add, Some(_)) => {}
            (Direction::Remove, None) => context.ui.message(&format!(
                "{} does not test {track_name}; skipped.",
                quoted(name, MAX_SHOWN)
            )),
        }
    }
    let names_of = |ids: &[String]| -> Vec<String> {
        ids.iter()
            .map(|id| {
                lists
                    .iter()
                    .find(|list| list.id == *id)
                    .map_or_else(|| id.clone(), |list| list.name.clone())
            })
            .collect()
    };
    let mut plan = ListsPlan {
        console,
        app,
        write: None,
        done: ListsDone {
            lists: names_of(&want),
            changed,
            saved: false,
            declined: false,
        },
    };
    if plan.done.changed.is_empty() || dry_run {
        return Ok(plan);
    }
    if direction == Direction::Remove {
        let count = plan.done.changed.len();
        let question = format!(
            "Remove {count} {} from the testers of {track_name}?",
            list_noun(count)
        );
        if !context.confirm(&question)? {
            plan.done.lists = names_of(&track.lists);
            plan.done.declined = true;
            return Ok(plan);
        }
    }
    want.sort();
    want.dedup();
    plan.write = Some((TrackLists::new(track, lists), want));
    Ok(plan)
}

/// `a`, `a and b`, `a, b and c`.
fn and_list(items: &[String]) -> String {
    match items.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// The failure of the lists' write after the groups were committed (D10): the result printed so
/// far names the groups that landed, with the lists marked failed, and the error's cause names
/// them too; its stage, fix and status are kept. Without committed groups it is `error` as it is.
fn after_groups(
    context: &mut Context<'_>,
    error: Error,
    groups: Option<&GroupsDone>,
    plan: &ListsPlan,
    direction: Direction,
    report: (&[String], Map<String, Value>),
) -> Error {
    let Some(groups) = groups.filter(|done| done.committed && !done.planned.changed.is_empty())
    else {
        return error;
    };
    let track = report
        .1
        .get("track")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let (human, mut document) = report;
    let (_, mut part) = lists_outcome(&plan.done, direction, &track);
    if let Some(part) = part.as_object_mut() {
        part.insert("failed".to_owned(), json!(true));
    }
    document.insert("emailLists".to_owned(), part);
    // The failure is the command's outcome; a result that cannot be written changes nothing.
    let _written = context
        .ui
        .result(&human.join("\n"), &Value::Object(document));
    let changed = &groups.planned.changed;
    let (verb, way) = match (changed.len(), direction) {
        (1, Direction::Add) => ("was", "added to"),
        (_, Direction::Add) => ("were", "added to"),
        (1, Direction::Remove) => ("was", "removed from"),
        (_, Direction::Remove) => ("were", "removed from"),
    };
    let mut told = Error::new(
        error.stage(),
        format!(
            "the {} {} {verb} {way} the testers of {track}, but {}",
            noun(changed.len()),
            and_list(changed),
            error.cause()
        ),
    );
    if let Some(fix) = error.fix() {
        told = told.with_fix(fix);
    }
    match error.status() {
        Some(status) => told.with_status(status),
        None => told,
    }
}

/// What a change of the lists says, and its part of the JSON document.
fn lists_outcome(done: &ListsDone, direction: Direction, track: &str) -> (String, Value) {
    let count = done.changed.len();
    let noun = list_noun(count);
    let human = match direction {
        Direction::Add if count == 0 => format!("Every email list given already tests {track}."),
        Direction::Add if done.saved => format!("Added {count} {noun} to the testers of {track}."),
        Direction::Add => format!("Would add {count} {noun} to the testers of {track}."),
        Direction::Remove if count == 0 => format!("No email list given tests {track}."),
        Direction::Remove if done.saved => {
            format!("Removed {count} {noun} from the testers of {track}.")
        }
        Direction::Remove if done.declined => format!("Kept the email lists of {track}."),
        Direction::Remove => format!("Would remove {count} {noun} from the testers of {track}."),
    };
    let key = match direction {
        Direction::Add => "added",
        Direction::Remove => "removed",
    };
    let mut part = Map::new();
    part.insert(key.to_owned(), json!(done.changed));
    part.insert("lists".to_owned(), json!(done.lists));
    part.insert("saved".to_owned(), json!(done.saved));
    (human, Value::Object(part))
}

/// The groups half of `add`: the given groups that do not already test the track, committed
/// unless there are none or under `--dry-run`.
fn add_groups(
    context: &mut Context<'_>,
    app: &str,
    track: &str,
    wanted: &[String],
    args: &TestersChange,
) -> Result<GroupsDone> {
    let dry_run = args.dry.dry_run;
    let changed = context
        .play()?
        .change(app, args.commit.options(), |edit| {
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
    Ok(GroupsDone {
        committed: changed.committed.is_some(),
        planned: changed.value,
    })
}

/// `droidless testers add`: the given groups that do not already test the track, through the
/// API, and the given email lists, through the Play Console session. The lists are checked (the
/// session, the track, their names) before the groups are committed, and a list write that fails
/// after them names the groups that landed (D10). Nothing is sent for either when none is new, or
/// under `--dry-run`.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, with a track that is empty, `.` or `..`,
/// with a group that is not an address or a blank or unknown list, in the `account` stage when
/// Google refuses the edit, the testers or the commit, and in the `web` stage without a session
/// or when the Testers tab does not take the lists.
pub(crate) fn add(context: &mut Context<'_>, args: &TestersChange) -> Result<()> {
    let app = context.require_app()?.to_owned();
    segment("track", &args.track.track)?;
    let wanted = typed(args)?;
    let lists = typed_lists(args)?;
    let track = args.track.track.as_str();
    let dry_run = args.dry.dry_run;
    let mut human = Vec::new();
    let mut document = Map::new();
    document.insert("packageName".to_owned(), json!(app));
    document.insert("track".to_owned(), json!(track));
    document.insert("dryRun".to_owned(), json!(dry_run));
    let mut lists_plan = if lists.is_empty() {
        None
    } else {
        Some(plan_lists(
            context,
            &app,
            track,
            &lists,
            Direction::Add,
            dry_run,
        )?)
    };
    let mut groups = None;
    if !wanted.is_empty() {
        let done = add_groups(context, &app, track, &wanted, args)?;
        let planned = &done.planned;
        human.push(if planned.changed.is_empty() {
            format!("Every group given already tests {track}.")
        } else if done.committed {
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
        });
        document.insert("added".to_owned(), json!(planned.changed));
        document.insert("googleGroups".to_owned(), json!(planned.groups));
        document.insert("committed".to_owned(), json!(done.committed));
        groups = Some(done);
    }
    if let Some(plan) = lists_plan.as_mut() {
        if let Err(error) = plan.write() {
            let report = (human.as_slice(), document);
            return Err(after_groups(
                context,
                error,
                groups.as_ref(),
                plan,
                Direction::Add,
                report,
            ));
        }
        let (line, part) = lists_outcome(&plan.done, Direction::Add, track);
        human.push(line);
        document.insert("emailLists".to_owned(), part);
    }
    context
        .ui
        .result(&human.join("\n"), &Value::Object(document))
}

/// The groups half of `remove`: the given groups that test the track, after a confirmation; the
/// others are reported and skipped.
fn remove_groups(
    context: &mut Context<'_>,
    app: &str,
    track: &str,
    unwanted: &[String],
    args: &TestersChange,
) -> Result<GroupsDone> {
    let dry_run = args.dry.dry_run;
    let play = context.play()?;
    let changed = play
        .change(app, args.commit.options(), |edit| {
            let mut found = edit.call(testers::get(edit.package(), edit.id(), track)?)?;
            let groups = found.google_groups.take().unwrap_or_default();
            let (removed, kept): (Vec<String>, Vec<String>) = groups
                .into_iter()
                .partition(|group| contains(unwanted, group));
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
    Ok(GroupsDone {
        committed: changed.committed.is_some(),
        planned: changed.value,
    })
}

/// `droidless testers remove`: the given groups that test the track, through the API, and the
/// given email lists, through the Play Console session, each after a confirmation; the others are
/// reported and skipped. The lists are checked and confirmed before the groups are committed, and
/// a list write that fails after them names the groups that landed (D10). Nothing is sent for
/// either when none is left, when the user declines, or under `--dry-run`.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, with a track that is empty, `.` or `..`,
/// with a group that is not an address or a blank or unknown list, in the `input` stage when the
/// question cannot be asked, in the `account` stage when Google refuses the edit, the testers or
/// the commit, and in the `web` stage without a session or when the Testers tab does not take the
/// change.
pub(crate) fn remove(context: &mut Context<'_>, args: &TestersChange) -> Result<()> {
    let app = context.require_app()?.to_owned();
    segment("track", &args.track.track)?;
    let unwanted = typed(args)?;
    let lists = typed_lists(args)?;
    let track = args.track.track.as_str();
    let dry_run = args.dry.dry_run;
    let mut human = Vec::new();
    let mut document = Map::new();
    document.insert("packageName".to_owned(), json!(app));
    document.insert("track".to_owned(), json!(track));
    document.insert("dryRun".to_owned(), json!(dry_run));
    let mut lists_plan = if lists.is_empty() {
        None
    } else {
        Some(plan_lists(
            context,
            &app,
            track,
            &lists,
            Direction::Remove,
            dry_run,
        )?)
    };
    let mut groups = None;
    if !unwanted.is_empty() {
        let done = remove_groups(context, &app, track, &unwanted, args)?;
        let count = done.planned.changed.len();
        human.push(if count == 0 {
            format!("No group given tests {track}.")
        } else if done.committed {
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
        });
        document.insert("removed".to_owned(), json!(done.planned.changed));
        document.insert("googleGroups".to_owned(), json!(done.planned.groups));
        document.insert("committed".to_owned(), json!(done.committed));
        groups = Some(done);
    }
    if let Some(plan) = lists_plan.as_mut() {
        if let Err(error) = plan.write() {
            let report = (human.as_slice(), document);
            return Err(after_groups(
                context,
                error,
                groups.as_ref(),
                plan,
                Direction::Remove,
                report,
            ));
        }
        let (line, part) = lists_outcome(&plan.done, Direction::Remove, track);
        human.push(line);
        document.insert("emailLists".to_owned(), part);
    }
    context
        .ui
        .result(&human.join("\n"), &Value::Object(document))
}

#[cfg(test)]
#[path = "testers_test.rs"]
mod tests;
