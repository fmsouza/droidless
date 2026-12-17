//! What Play holds of a project, read in one edit that is then deleted (D26).

use std::collections::{BTreeMap, BTreeSet};

use droidless_core::Result;
use droidless_manifest::{PRODUCTS_DIR, Parts, PlayDir, ProjectFile, SUBSCRIPTIONS_DIR};
use droidless_play::generated::edits::{self, apks, bundles, testers, tracks};
use droidless_play::types::AppEdit;
use droidless_play::{Edit, Play, refused_status};

use super::{CatalogSeen, DataSafetySeen, PlaySeen};
use crate::catalog::plan_catalog;
use crate::{PlanOptions, StorePlan, plan, read_catalog, read_remote};

/// The parts the `listing` area compares; data safety is its own area (pre-flight D5).
const LISTING_PARTS: [&str; 3] = ["text", "media", "details"];

/// Reads what Play holds of `package` in one edit that is deleted afterwards: the bundles and
/// APKs, the tracks, the tester groups of the tracks `project` names that Play has, and the
/// listing against `local`; then, outside the edit, the catalog parts `local` holds a directory
/// of, planned without pruning (D22). Nothing is changed.
///
/// `Ok(None)` is Google's 403 or 404 to opening the edit: it answers alike for an app that does
/// not exist and one the account cannot see (acceptance C10). A 404 inside the edit is an error:
/// `testers.get` is read only for the tracks `tracks.list` names, so a closed track Play lacks
/// is not one.
///
/// # Errors
///
/// Fails in the `account` stage when Google refuses a read or the edit for another reason, and
/// in the `listing` stage as [`plan`] does.
pub fn observe_play(
    play: &Play,
    package: &str,
    local: Option<&PlayDir>,
    project: Option<&ProjectFile>,
    workers: usize,
) -> Result<Option<PlaySeen>> {
    // The request that opens an edit, to tell its refusal from another call's (M3).
    let opening = edits::insert(package, &AppEdit::default())?.request;
    match play.read(package, |edit| read(edit, local, project, workers)) {
        Ok(mut seen) => {
            seen.catalog = local.map(|dir| catalog(play, package, dir)).transpose()?;
            Ok(Some(seen))
        }
        Err(error) if matches!(refused_status(&error, &opening), Some(403 | 404)) => Ok(None),
        Err(error) => Err(error),
    }
}

fn read(
    edit: &Edit<'_>,
    local: Option<&PlayDir>,
    project: Option<&ProjectFile>,
    workers: usize,
) -> Result<PlaySeen> {
    let (package, id) = (edit.package(), edit.id());
    let bundles = edit
        .call(bundles::list(package, id)?)?
        .bundles
        .unwrap_or_default()
        .len();
    let apks = edit
        .call(apks::list(package, id)?)?
        .apks
        .unwrap_or_default()
        .len();
    let listed: BTreeSet<String> = edit
        .call(tracks::list(package, id)?)?
        .tracks
        .unwrap_or_default()
        .into_iter()
        .filter_map(|track| track.track)
        .collect();
    let mut groups = BTreeMap::new();
    for track in named_tracks(project).filter(|track| listed.contains(*track)) {
        let found = edit.call(testers::get(package, id, track)?)?;
        groups.insert(track.to_string(), found.google_groups.unwrap_or_default());
    }
    let store_plan = local
        .map(|dir| {
            let parts = Parts::only(&LISTING_PARTS.map(str::to_string))?;
            let remote = read_remote(edit, &parts, None, workers)?;
            plan(
                package,
                dir,
                &remote,
                &PlanOptions {
                    parts,
                    prune: false,
                },
                None,
            )
        })
        .transpose()?;
    Ok(PlaySeen {
        bundles,
        apks,
        tracks: listed,
        groups,
        store_plan,
        data_safety: data_safety(local),
        catalog: None,
    })
}

/// The catalog files of `local` against Play's catalog, read for each part whose directory
/// `play/` holds (D6) and planned with `prune: false`.
fn catalog(play: &Play, package: &str, local: &PlayDir) -> Result<CatalogSeen> {
    let parts = Parts::all();
    let held = read_catalog(play, package, &parts, local)?;
    let mut plan = StorePlan::new(package);
    plan_catalog(
        local,
        &held,
        &PlanOptions {
            parts,
            prune: false,
        },
        &mut plan,
    )?;
    let files = local
        .products
        .keys()
        .map(|id| format!("{PRODUCTS_DIR}/{id}"))
        .chain(
            local
                .subscriptions
                .keys()
                .map(|id| format!("{SUBSCRIPTIONS_DIR}/{id}")),
        )
        .collect();
    Ok(CatalogSeen { files, plan })
}

/// The tracks `droidless.yml` gives testers: `internal`, then the closed ones.
fn named_tracks(project: Option<&ProjectFile>) -> impl Iterator<Item = &str> {
    let section = project.and_then(|file| file.testing.as_ref());
    let internal = section
        .and_then(|section| section.internal.as_ref())
        .map(|_| "internal");
    let closed = section
        .and_then(|section| section.closed.as_deref())
        .unwrap_or_default()
        .iter()
        .map(|closed| closed.track.as_str());
    internal.into_iter().chain(closed)
}

/// Play's form is write-only (M4 D1): the lock is all droidless knows (D25).
fn data_safety(local: Option<&PlayDir>) -> DataSafetySeen {
    let Some(file) = local.and_then(|dir| dir.data_safety.as_ref()) else {
        return DataSafetySeen::NoFile;
    };
    if local.and_then(|dir| dir.data_safety_lock.as_deref()) == Some(file.sha256.as_str()) {
        DataSafetySeen::Sent
    } else {
        DataSafetySeen::NotSent
    }
}

#[cfg(test)]
#[path = "observe_test.rs"]
mod tests;
