//! Carrying out the steps of a plan that droidless can do itself (D26, D28).

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use droidless_core::{Error, Random, Result, Stage};
use droidless_manifest::{Part, Parts, PlayDir, ProjectFile};
use droidless_play::call::closed_testing_refusal;
use droidless_play::generated::edits::{testers, tracks};
use droidless_play::types::{Testers, TrackConfig, TrackConfigFormFactor, TrackConfigType};
use droidless_play::{Change, CommitOptions, Play};
use serde::Serialize;

use super::{Drift, ProvisionPlan, Step};
use crate::{FormFactor, PushOptions, StorePlan, form_factor, push, send_data_safety};

/// The parts the `listing` step sends; data safety is its own step.
const LISTING_PARTS: [&str; 3] = ["text", "media", "details"];

/// The step that failed and why.
#[derive(Debug, Serialize)]
pub struct Failed {
    pub step: Step,
    /// The error as the user reads it: `[stage] cause — fix`.
    pub error: String,
    /// The error itself, for the exit code.
    #[serde(skip)]
    pub source: Error,
}

/// What `provision apply` did, step by step.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    pub plan: ProvisionPlan,
    pub done: Vec<Step>,
    pub drift: Vec<Drift>,
    pub failed: Option<Failed>,
    pub left: Vec<Step>,
    pub committed: bool,
    pub dry_run: bool,
}

/// How to apply.
#[derive(Debug, Clone)]
pub struct ApplyOptions {
    pub commit: CommitOptions,
    pub workers: usize,
}

impl Applied {
    /// A plan nothing was sent for: every step it would do and every manual one is left.
    #[must_use]
    pub fn unsent(plan: ProvisionPlan, dry_run: bool) -> Self {
        let left = plan
            .steps
            .iter()
            .filter(|step| step.action != "none")
            .cloned()
            .collect();
        Self {
            drift: plan.drift.clone(),
            plan,
            done: Vec::new(),
            failed: None,
            left,
            committed: false,
            dry_run,
        }
    }
}

/// Carries out the `listing`, `data-safety`, `testing` and `products` steps of `plan` that
/// create, add or send, in the plan's order (the testing steps together, in one edit; then the
/// products steps together, with the push's catalog code, D22), and stops at the first failure.
/// Every step reads Play again before it writes; nothing is deleted or deactivated on Play. The
/// steps that are manual, `[web]` (the Play Console's, which the CLI carries out) or not reached
/// are `left`.
#[must_use]
pub fn apply(
    play: &Play,
    package: &str,
    local: Option<&PlayDir>,
    project: Option<&ProjectFile>,
    plan: ProvisionPlan,
    options: &ApplyOptions,
    random: &dyn Random,
) -> Applied {
    let _ = project;
    let todo: Vec<(usize, &Step)> = plan
        .steps
        .iter()
        .enumerate()
        .filter(|(_, step)| !step.web && matches!(step.action, "create" | "add" | "send"))
        .collect();
    let mut done: Vec<usize> = Vec::new();
    let mut failed: Option<(usize, Error)> = None;
    let mut committed = false;
    let together = |area: &str| -> Vec<(usize, &Step)> {
        todo.iter()
            .copied()
            .filter(|(_, step)| step.area == area)
            .collect()
    };
    for &(at, step) in todo
        .iter()
        .filter(|(_, step)| !matches!(step.area, "testing" | "products"))
    {
        match one(play, package, local, step, options, random) {
            Ok(sent) => {
                committed |= sent;
                done.push(at);
            }
            Err(error) => {
                failed = Some((at, error));
                break;
            }
        }
    }
    let testing = together("testing");
    if failed.is_none() {
        match all_testing(play, package, &testing, options) {
            Ok(sent) => {
                committed |= sent;
                done.extend(testing.iter().map(|(at, _)| *at));
            }
            Err(error) => failed = Some(error),
        }
    }
    let products = together("products");
    if failed.is_none()
        && let Some(&(first, _)) = products.first()
    {
        match catalog(play, package, local, options, random) {
            Ok(()) => done.extend(products.iter().map(|(at, _)| *at)),
            Err(error) => failed = Some((first, error)),
        }
    }
    let failed_at = failed.as_ref().map(|(at, _)| *at);
    let left = plan
        .steps
        .iter()
        .enumerate()
        .filter(|(at, step)| step.action != "none" && !done.contains(at) && Some(*at) != failed_at)
        .map(|(_, step)| step.clone())
        .collect();
    let done_steps = plan
        .steps
        .iter()
        .enumerate()
        .filter(|(at, _)| done.contains(at))
        .map(|(_, step)| step.clone())
        .collect();
    let failed = failed.and_then(|(at, source)| {
        let step = plan.steps.get(at)?.clone();
        Some(Failed {
            step,
            error: source.to_string(),
            source,
        })
    });
    Applied {
        drift: plan.drift.clone(),
        done: done_steps,
        failed,
        left,
        committed,
        dry_run: false,
        plan,
    }
}

/// A `listing` or `data-safety` step; whether it committed an edit.
fn one(
    play: &Play,
    package: &str,
    local: Option<&PlayDir>,
    step: &Step,
    options: &ApplyOptions,
    random: &dyn Random,
) -> Result<bool> {
    let Some(local) = local else {
        return Err(no_play_dir());
    };
    match step.area {
        "listing" => listing(play, package, local, options, random),
        "data-safety" => send_data_safety(play, package, local, random).map(|()| false),
        area => Err(Error::new(
            Stage::Run,
            format!("provision apply has no way to do a {area} step"),
        )
        .with_fix("report this as a bug")),
    }
}

/// Pushes the listing as the step's plan once more asks: it never deletes, so a plan that now
/// drops images on Play is refused before anything is sent (pre-flight F6).
fn listing(
    play: &Play,
    package: &str,
    local: &PlayDir,
    options: &ApplyOptions,
    random: &dyn Random,
) -> Result<bool> {
    let names = LISTING_PARTS.map(str::to_string);
    let push_options = PushOptions {
        parts: Parts::only(&names)?,
        prune: false,
        dry_run: false,
        commit: options.commit,
        workers: options.workers,
    };
    let mut drops = false;
    let mut approve = |plan: &StorePlan| -> Result<bool> {
        drops = plan.deletions() > 0;
        Ok(!drops)
    };
    let pushed = push(
        play,
        package,
        local,
        &push_options,
        &mut approve,
        random,
        None,
    )?;
    if drops {
        return Err(
            Error::new(Stage::Listing, "the listing now drops images on Play")
                .with_fix("run droidless store push, which asks first"),
        );
    }
    Ok(pushed.committed)
}

/// Pushes the catalog parts `play/` holds a directory of, without pruning, as the products
/// steps once more ask: a plan that now deactivates is refused before anything is sent, so
/// D8's question stays `store push`'s (D22, pre-flight 5).
fn catalog(
    play: &Play,
    package: &str,
    local: Option<&PlayDir>,
    options: &ApplyOptions,
    random: &dyn Random,
) -> Result<()> {
    let Some(local) = local else {
        return Err(no_play_dir());
    };
    let names: Vec<String> = [Part::Products, Part::Subscriptions]
        .into_iter()
        .filter(|part| Parts::all().reads(*part, local))
        .map(|part| part.as_str().to_string())
        .collect();
    // No name would be every part.
    if names.is_empty() {
        return Ok(());
    }
    let push_options = PushOptions {
        parts: Parts::only(&names)?,
        prune: false,
        dry_run: false,
        commit: options.commit,
        workers: options.workers,
    };
    let mut deactivations = 0;
    let mut approve = |plan: &StorePlan| -> Result<bool> {
        deactivations = plan.deactivations();
        Ok(deactivations == 0)
    };
    push(
        play,
        package,
        local,
        &push_options,
        &mut approve,
        random,
        None,
    )?;
    if deactivations > 0 {
        return Err(Error::new(
            Stage::Listing,
            format!("the products area now deactivates {deactivations} item(s)"),
        )
        .with_fix("run droidless store push --only products,subscriptions, which asks first"));
    }
    Ok(())
}

fn no_play_dir() -> Error {
    Error::new(Stage::Config, "the project has no play/")
        .with_fix("run droidless store pull to start play/")
}

/// What a testing step names: a track to create, or a group to add to a track.
enum Work<'a> {
    Create(&'a str, TrackConfigFormFactor),
    Add { track: &'a str, group: &'a str },
}

fn work<'a>(step: &'a Step) -> Result<Work<'a>> {
    if step.action == "create" {
        let factor = match form_factor(&step.subject)? {
            FormFactor::Phone => TrackConfigFormFactor::Default,
            FormFactor::Wear => TrackConfigFormFactor::Wear,
            FormFactor::Automotive => TrackConfigFormFactor::Automotive,
            FormFactor::Tv | FormFactor::Xr => {
                return Err(Error::new(
                    Stage::Usage,
                    "the API creates closed tracks only for the default, wear and automotive form factors",
                )
                .with_fix("create tv and android_xr tracks in Play Console"));
            }
        };
        return Ok(Work::Create(&step.subject, factor));
    }
    step.subject
        .split_once(" to ")
        .map(|(group, track)| Work::Add { track, group })
        .ok_or_else(|| {
            Error::new(
                Stage::Run,
                format!(
                    "the testing step {:?} names no group and track",
                    step.subject
                ),
            )
            .with_fix("report this as a bug")
        })
}

/// The groups of one track as read in the edit, and whether one was added.
struct Held {
    found: Testers,
    groups: Vec<String>,
    added: bool,
}

/// All `testing` steps in one edit: the closed tracks first as the plan lists them, then each
/// track's testers read, the missing groups added after Play's own and sent once. On failure,
/// the index of the step the edit was at and the error.
fn all_testing(
    play: &Play,
    package: &str,
    testing: &[(usize, &Step)],
    options: &ApplyOptions,
) -> core::result::Result<bool, (usize, Error)> {
    let Some(&(first, _)) = testing.first() else {
        return Ok(false);
    };
    let mut works = Vec::new();
    for &(index, step) in testing {
        works.push((index, work(step).map_err(|error| (index, error))?));
    }
    // The last step of each track is the one that sends its testers.
    let mut last: BTreeMap<&str, usize> = BTreeMap::new();
    for (index, item) in &works {
        if let Work::Add { track, .. } = item {
            last.insert(track, *index);
        }
    }
    let current = Cell::new(first);
    let changed = play.change(package, options.commit, |edit| {
        let listed: BTreeSet<String> = edit
            .call(tracks::list(edit.package(), edit.id())?)?
            .tracks
            .unwrap_or_default()
            .into_iter()
            .filter_map(|track| track.track)
            .collect();
        let mut created: BTreeSet<&str> = BTreeSet::new();
        let mut held: BTreeMap<&str, Held> = BTreeMap::new();
        let mut wrote = false;
        for (index, item) in &works {
            current.set(*index);
            match item {
                Work::Create(track, factor) => {
                    if listed.contains(*track) {
                        continue;
                    }
                    let config = TrackConfig {
                        form_factor: Some(factor.clone()),
                        track: Some((*track).to_string()),
                        r#type: Some(TrackConfigType::ClosedTesting),
                        ..TrackConfig::default()
                    };
                    edit.call(tracks::create(edit.package(), edit.id(), &config)?)?;
                    created.insert(track);
                    wrote = true;
                }
                Work::Add { track, group } => {
                    if !held.contains_key(track) {
                        // A track made in this edit has no testers to read yet.
                        let mut found = if created.contains(track) {
                            Testers::default()
                        } else {
                            edit.call(testers::get(edit.package(), edit.id(), track)?)
                                .map_err(|error| closed_testing_refusal(error, track))?
                        };
                        let groups = found.google_groups.take().unwrap_or_default();
                        held.insert(
                            track,
                            Held {
                                found,
                                groups,
                                added: false,
                            },
                        );
                    }
                    if let Some(now) = held.get_mut(track)
                        && !now.groups.iter().any(|g| g.eq_ignore_ascii_case(group))
                    {
                        now.groups.push((*group).to_string());
                        now.added = true;
                    }
                    if last.get(track) == Some(index)
                        && let Some(now) = held.remove(track).filter(|now| now.added)
                    {
                        let body = Testers {
                            google_groups: Some(now.groups),
                            ..now.found
                        };
                        edit.call(testers::update(edit.package(), edit.id(), track, &body)?)
                            .map_err(|error| closed_testing_refusal(error, track))?;
                        wrote = true;
                    }
                }
            }
        }
        Ok(if wrote {
            Change::Commit(())
        } else {
            Change::Discard(())
        })
    });
    match changed {
        Ok(changed) => Ok(changed.committed.is_some()),
        Err(error) => Err((current.get(), error)),
    }
}

#[cfg(test)]
#[path = "apply_test.rs"]
mod tests;
