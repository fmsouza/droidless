//! Sending a plan: the steps inside one edit, the commit, the data safety form and the locks.

use std::collections::{BTreeMap, BTreeSet};

use droidless_core::{Error, Random, Result, Stage, fs};
use droidless_manifest::{
    DATA_SAFETY, DATA_SAFETY_LOCK, ImageFile, ImageKind, MEDIA_LOCK, Part, Parts, PlayDir, WebPart,
    render_data_safety_lock,
};
use droidless_play::generated::applications;
use droidless_play::generated::edits::{details, images, listings};
use droidless_play::types::SafetyLabelsUpdateRequest;
use droidless_play::{Change, CommitOptions, Edit, Play};

use crate::build::{PlanOptions, shown};
use crate::catalog::{
    Catalog, CatalogStep, check_bodies, plan_catalog, read_catalog, send_catalog,
};
use crate::plan::{Step, StorePlan};
use crate::pool::each_group;
use crate::remote::{Remote, read_remote};
use crate::web_parts::{WebChange, WebParts, WebRead, WebState, WriteFailed, read_web};

/// The media groups a real push sends at once (D9, D11).
pub const MEDIA_WORKERS: usize = 4;

/// What to push, and how.
#[derive(Debug, Clone)]
pub struct PushOptions {
    pub parts: Parts,
    pub prune: bool,
    pub dry_run: bool,
    pub commit: CommitOptions,
    /// How many media groups upload at once.
    pub workers: usize,
}

/// What a push did.
#[derive(Debug)]
pub struct Pushed {
    pub plan: StorePlan,
    /// Images uploaded.
    pub uploaded: usize,
    pub committed: bool,
    /// The user refused the plan; nothing was sent.
    pub declined: bool,
    pub data_safety_sent: bool,
    /// Requests sent for the one-time products and subscriptions (D7).
    pub catalog_sent: usize,
    /// Changes the Play Console session wrote and read back.
    pub web_sent: usize,
    pub warnings: Vec<String>,
}

/// What the steps of an edit left behind.
#[derive(Debug, Default)]
struct Sends {
    uploaded: usize,
    /// `(local hash, Play's hash)` of the uploads Play stored differently.
    entries: Vec<(String, String)>,
    /// Local hashes whose upload Play stored byte for byte.
    matched: BTreeSet<String>,
    warnings: Vec<String>,
}

impl Sends {
    fn absorb(&mut self, other: Self) {
        self.uploaded = self.uploaded.saturating_add(other.uploaded);
        self.entries.extend(other.entries);
        self.matched.extend(other.matched);
        self.warnings.extend(other.warnings);
    }
}

/// One media group: the images of a locale and a type, sent in order by one worker.
struct Group<'a> {
    locale: &'a str,
    kind: ImageKind,
    files: &'a [ImageFile],
    clear: bool,
}

fn not_an_image(local: &PlayDir, file: &ImageFile) -> Error {
    Error::new(
        Stage::Listing,
        format!("{} is not a PNG or JPEG image", shown(local, file)),
    )
    .with_fix("replace the file with a PNG or JPEG, then push again")
}

fn upload_group(edit: &Edit<'_>, local: &PlayDir, group: &Group<'_>) -> Result<Sends> {
    let package = edit.package();
    let kind = images::ImageType::parse(group.kind.wire());
    if group.clear {
        edit.call(images::deleteall(package, edit.id(), group.locale, &kind)?)?;
    }
    let mut sends = Sends::default();
    for file in group.files {
        let Some(info) = file.info else {
            return Err(not_an_image(local, file));
        };
        let call = images::upload(
            package,
            edit.id(),
            group.locale,
            &kind,
            &images::UploadParams::default(),
        )?;
        let answer = edit.upload(call, &file.path, info.format.content_type())?;
        sends.uploaded = sends.uploaded.saturating_add(1);
        match answer.image.and_then(|image| image.sha256) {
            Some(hash) => {
                let hash = hash.to_ascii_lowercase();
                if hash == file.sha256 {
                    sends.matched.insert(file.sha256.clone());
                } else {
                    sends.entries.push((file.sha256.clone(), hash));
                }
            }
            None => sends.warnings.push(format!(
                "Play gave no SHA-256 for {}; the next push may send it again",
                shown(local, file)
            )),
        }
    }
    Ok(sends)
}

fn upload_groups(
    edit: &Edit<'_>,
    local: &PlayDir,
    workers: usize,
    groups: Vec<Group<'_>>,
    sends: &mut Sends,
) -> Result<()> {
    let work = |group: Group<'_>| upload_group(edit, local, &group);
    for done in each_group(workers, groups, &work)? {
        sends.absorb(done);
    }
    Ok(())
}

/// Sends `steps` in their order; the media groups that follow one another go through the pool.
fn send_steps(edit: &Edit<'_>, local: &PlayDir, workers: usize, steps: &[Step]) -> Result<Sends> {
    let package = edit.package();
    let mut sends = Sends::default();
    let mut groups: Vec<Group<'_>> = Vec::new();
    for step in steps {
        if !matches!(step, Step::ReplaceImages { .. }) && !groups.is_empty() {
            upload_groups(
                edit,
                local,
                workers,
                std::mem::take(&mut groups),
                &mut sends,
            )?;
        }
        match step {
            Step::PutListing { locale, body } => {
                edit.call(listings::update(package, edit.id(), locale, body)?)?;
            }
            Step::PatchDetails { body } => {
                edit.call(details::patch(package, edit.id(), body)?)?;
            }
            Step::ReplaceImages {
                locale,
                kind,
                files,
                clear,
            } => groups.push(Group {
                locale,
                kind: *kind,
                files,
                clear: *clear,
            }),
            Step::DeleteListing { locale } => {
                edit.call(listings::delete(package, edit.id(), locale)?)?;
            }
            Step::DeleteImages { locale, kind } => {
                let kind = images::ImageType::parse(kind.wire());
                edit.call(images::deleteall(package, edit.id(), locale, &kind)?)?;
            }
            // Both go outside the edit: the form after the commit, the catalog after the form.
            Step::SendDataSafety | Step::Catalog(_) => {}
        }
    }
    if !groups.is_empty() {
        upload_groups(edit, local, workers, groups, &mut sends)?;
    }
    Ok(sends)
}

/// What the work in the edit, or the plan alone, came to.
#[derive(Debug)]
struct Outcome {
    plan: StorePlan,
    sends: Sends,
    declined: bool,
}

/// Asks `approve` about a plan that is not empty, unless nothing will be sent.
fn declined(
    plan: &StorePlan,
    dry_run: bool,
    approve: &mut dyn FnMut(&StorePlan) -> Result<bool>,
) -> Result<bool> {
    if dry_run || plan.is_empty() {
        return Ok(false);
    }
    Ok(!approve(plan)?)
}

fn in_edit(
    edit: &Edit<'_>,
    local: &PlayDir,
    options: &PushOptions,
    plan_options: &PlanOptions,
    catalog: &Catalog,
    web: Option<&WebRead<'_>>,
    approve: &mut dyn FnMut(&StorePlan) -> Result<bool>,
) -> Result<Change<Outcome>> {
    // The plan compares the images of the languages `play/` has; a language only Play has is
    // read too when `--prune` may remove it.
    let local_languages: BTreeSet<String> = local.listings.keys().cloned().collect();
    let image_languages = (!options.prune).then_some(&local_languages);
    let mut remote = read_remote(edit, &options.parts, image_languages, options.workers)?;
    remote.catalog = catalog.clone();
    let plan = crate::build::plan(edit.package(), local, &remote, plan_options, web)?;
    let mut outcome = Outcome {
        plan,
        sends: Sends::default(),
        declined: false,
    };
    if options.dry_run {
        return Ok(Change::Discard(outcome));
    }
    if declined(&outcome.plan, false, approve)? {
        outcome.declined = true;
        return Ok(Change::Discard(outcome));
    }
    if outcome.plan.in_edit() == 0 {
        return Ok(Change::Discard(outcome));
    }
    outcome.sends = send_steps(edit, local, options.workers, &outcome.plan.steps)?;
    Ok(Change::Commit(outcome))
}

/// `play/media.lock` after a commit: the new entries, and only the hashes `play/` still holds.
fn write_media_lock(local: &PlayDir, sends: &Sends, random: &dyn Random) -> Result<()> {
    let mut lock = local.media_lock.clone();
    for (own, theirs) in &sends.entries {
        lock.insert(own.clone(), theirs.clone());
    }
    let entered: BTreeSet<&String> = sends.entries.iter().map(|(own, _)| own).collect();
    let held: BTreeSet<String> = local
        .listings
        .values()
        .flat_map(|locale| locale.images.values().flatten())
        .map(|file| file.sha256.clone())
        // A file Play stores byte for byte needs no entry; one it re-encoded keeps its new one.
        .filter(|hash| entered.contains(hash) || !sends.matched.contains(hash))
        .collect();
    lock.retain(&held);
    if lock == local.media_lock {
        return Ok(());
    }
    let path = local.root.join(MEDIA_LOCK);
    if lock.is_empty() {
        fs::remove(&path)?;
    } else {
        fs::write_atomic(&path, lock.render().as_bytes(), random)?;
    }
    Ok(())
}

/// Sends `play/data-safety.csv` as it is; returns its hash.
fn send_form(play: &Play, package: &str, local: &PlayDir) -> Result<String> {
    let Some(file) = &local.data_safety else {
        return Err(
            Error::new(Stage::Config, format!("play/{DATA_SAFETY} does not exist"))
                .with_fix("export the form from Play Console into play/data-safety.csv"),
        );
    };
    let text = String::from_utf8(file.bytes.clone()).map_err(|_| {
        Error::new(
            Stage::Config,
            format!("play/{DATA_SAFETY} is not UTF-8 text"),
        )
        .with_fix("export the form from Play Console again, as a CSV")
    })?;
    let body = SafetyLabelsUpdateRequest {
        safety_labels: Some(text),
        ..SafetyLabelsUpdateRequest::default()
    };
    play.call(applications::data_safety(package, &body)?)?;
    Ok(file.sha256.clone())
}

/// Records `sha256` as the hash of the form Google took; a failure says Google took it.
/// A failure stops the push before the catalog, so with `catalog_due` the error says the catalog
/// was not sent and how to send it.
fn write_form_lock(
    local: &PlayDir,
    sha256: &str,
    random: &dyn Random,
    committed: bool,
    catalog_due: bool,
) -> Result<()> {
    fs::write_atomic(
        &local.root.join(DATA_SAFETY_LOCK),
        render_data_safety_lock(sha256).as_bytes(),
        random,
    )
    .map_err(|error| {
        let lead = if committed {
            "the listing was committed and Google accepted the data safety form"
        } else {
            "Google accepted the data safety form"
        };
        let (tail, then) = if catalog_due {
            (CATALOG_NOT_SENT, format!(", then {SEND_CATALOG}"))
        } else {
            ("", String::new())
        };
        Error::new(
            Stage::Config,
            format!(
                "{lead}, but play/{DATA_SAFETY_LOCK} could not be written: {}{tail}",
                error.cause()
            ),
        )
        .with_fix(format!(
            "make play/ writable, then run droidless store data-safety push{then}"
        ))
    })
}

/// What an error after a send adds when it stopped the push before the catalog (pre-flight 21).
const CATALOG_NOT_SENT: &str = "; products and subscriptions were not sent";

/// Sends `play/data-safety.csv` as it is and records its hash in `play/data-safety.lock`.
///
/// # Errors
///
/// Fails in the `config` stage when the file is absent or not UTF-8 or when the lock cannot be
/// written (the error then says Google accepted the form), and in the `account` stage when
/// Google refuses the form.
pub fn send_data_safety(
    play: &Play,
    package: &str,
    local: &PlayDir,
    random: &dyn Random,
) -> Result<()> {
    let sha256 = send_form(play, package, local)?;
    write_form_lock(local, &sha256, random, false, false)
}

/// Whether `error` carries Google's refusal of the request itself (a 400).
fn was_refused_as_wrong(error: &Error) -> bool {
    error.stage() == Stage::Account && error.status() == Some(400)
}

/// `error` with [`CATALOG_NOT_SENT`] added to its cause; its stage, fix and status are kept.
fn catalog_not_sent(error: Error) -> Error {
    let mut told = Error::new(
        error.stage(),
        format!("{}{CATALOG_NOT_SENT}", error.cause()),
    );
    if let Some(fix) = error.fix() {
        told = told.with_fix(fix);
    }
    match error.status() {
        Some(status) => told.with_status(status),
        None => told,
    }
}

/// The error of a data safety form that failed after the commit, worded by its cause; it says
/// so when the catalog's steps, due after the form, were not sent (pre-flight 21).
fn form_failed_after_commit(error: &Error, catalog_due: bool) -> Error {
    let fix = if error.stage() == Stage::Config || was_refused_as_wrong(error) {
        "fix play/data-safety.csv, then run droidless store data-safety push"
    } else {
        "run droidless store data-safety push to send the form"
    };
    let tail = if catalog_due { CATALOG_NOT_SENT } else { "" };
    Error::new(
        Stage::Account,
        format!("the listing was committed, but {}{tail}", error.cause()),
    )
    .with_fix(fix)
}

/// What sends the catalog again after a failure.
const SEND_CATALOG: &str = "run droidless store push --only products,subscriptions";

/// The error of the catalog failing after the commit: the cause's own fix is kept (a 403 names
/// its permission), then how to send the catalog again (D7, pre-flight 21).
fn catalog_failed_after_commit(error: &Error) -> Error {
    let fix = error.fix().map_or_else(
        || SEND_CATALOG.to_string(),
        |fix| format!("{fix}, then {SEND_CATALOG}"),
    );
    let failed = Error::new(
        Stage::Account,
        format!("the listing was committed, but {}", error.cause()),
    )
    .with_fix(fix);
    match error.status() {
        Some(status) => failed.with_status(status),
        None => failed,
    }
}

/// Whether `parts` reads a catalog part of `local` (D6).
fn reads_catalog(parts: &Parts, local: &PlayDir) -> bool {
    [Part::Products, Part::Subscriptions]
        .into_iter()
        .any(|part| parts.reads(part, local))
}

/// Play's catalog for the parts `options` reads of `local`, read before any edit opens so the
/// one question covers it (D8); each body the plan would send is typed before the edit, so a file
/// that does not fit Google's schema opens none.
fn catalog_before_edit(
    play: &Play,
    package: &str,
    local: &PlayDir,
    plan_options: &PlanOptions,
) -> Result<Catalog> {
    if !reads_catalog(&plan_options.parts, local) {
        return Ok(Catalog::default());
    }
    let catalog = read_catalog(play, package, &plan_options.parts, local)?;
    let mut planned = StorePlan::new(package);
    plan_catalog(local, &catalog, plan_options, &mut planned)?;
    let steps: Vec<CatalogStep> = catalog_steps(&planned);
    check_bodies(&steps)?;
    Ok(catalog)
}

/// The catalog's steps of `plan`, in their order.
fn catalog_steps(plan: &StorePlan) -> Vec<CatalogStep> {
    plan.steps
        .iter()
        .filter_map(|step| match step {
            Step::Catalog(step) => Some(step.clone()),
            _ => None,
        })
        .collect()
}

/// The error of `play/media.lock` failing to be written after the commit, naming what it left
/// unsent; `store push` again sends all of it.
fn media_lock_failed(error: &Error, form_waiting: bool, catalog_due: bool) -> Error {
    let tail = match (form_waiting, catalog_due) {
        (true, true) => "; the data safety form, products and subscriptions were not sent",
        (true, false) => "; the data safety form was not sent",
        (false, true) => CATALOG_NOT_SENT,
        (false, false) => "",
    };
    Error::new(
        Stage::Config,
        format!(
            "the listing was committed, but play/{MEDIA_LOCK} could not be written: {}{tail}",
            error.cause()
        ),
    )
    .with_fix("make play/ writable, then run droidless store push again")
}

/// Reads what `web` (the Play Console session, when one is held) covers of the web parts asked,
/// and Play's catalog when a catalog part is read; plans inside an edit, asks `approve` (never
/// under dry run, never for an empty plan), sends and commits; then writes `play/media.lock`;
/// then sends the data safety form and writes its lock; then sends the catalog (D7); then writes
/// the web changes one at a time, each read back. With only catalog or web parts no edit opens. A
/// failure of the media lock after the commit skips the form, and says so.
///
/// # Errors
///
/// Fails when reading the Console or Play, planning or a request fails (the edit is then deleted
/// and no lock is written), in the `listing` stage before any edit when a catalog body does not
/// fit Google's schema, when `approve` fails, in the `config` stage when `play/media.lock` cannot
/// be written after the commit, in the `account` stage when the data safety form or the catalog
/// is refused after the commit, saying so, and as the web write does when one fails, naming what
/// already landed (D10).
pub fn push(
    play: &Play,
    package: &str,
    local: &PlayDir,
    options: &PushOptions,
    approve: &mut dyn FnMut(&StorePlan) -> Result<bool>,
    random: &dyn Random,
    mut web: Option<&mut dyn WebParts>,
) -> Result<Pushed> {
    let plan_options = PlanOptions {
        parts: options.parts.clone(),
        prune: options.prune,
    };
    // The Console is read first: a session that fails stops the push before anything is sent.
    let held: Option<BTreeMap<WebPart, WebState>> = match web.as_deref_mut() {
        Some(web) => Some(read_web(
            web,
            package,
            &options.parts.web(local.app.as_ref()),
        )?),
        None => None,
    };
    let read = match (web.as_deref(), held.as_ref()) {
        (Some(parts), Some(held)) => Some(WebRead { held, parts }),
        _ => None,
    };
    // Never send a catalog step Play's catalog was not read for: the patch would hold the file
    // alone.
    let catalog = catalog_before_edit(play, package, local, &plan_options)?;
    let mut committed = false;
    let outcome = if options.parts.edit() {
        let changed = play.change(package, options.commit, |edit| {
            in_edit(
                edit,
                local,
                options,
                &plan_options,
                &catalog,
                read.as_ref(),
                approve,
            )
        })?;
        committed = changed.committed.is_some();
        changed.value
    } else {
        let remote = Remote {
            catalog,
            ..Remote::default()
        };
        let plan = crate::build::plan(package, local, &remote, &plan_options, read.as_ref())?;
        let declined = declined(&plan, options.dry_run, approve)?;
        Outcome {
            plan,
            sends: Sends::default(),
            declined,
        }
    };
    let asked = outcome
        .plan
        .steps
        .iter()
        .any(|step| matches!(step, Step::SendDataSafety));
    let form_due = asked && !outcome.declined && !options.dry_run;
    let catalog = catalog_steps(&outcome.plan);
    let catalog_due = !catalog.is_empty() && !outcome.declined && !options.dry_run;
    if committed && options.parts.has(Part::Media) {
        write_media_lock(local, &outcome.sends, random)
            .map_err(|error| media_lock_failed(&error, form_due, catalog_due))?;
    }
    let mut data_safety_sent = false;
    if form_due {
        let sha256 = send_form(play, package, local).map_err(|error| {
            if committed {
                form_failed_after_commit(&error, catalog_due)
            } else if catalog_due {
                catalog_not_sent(error)
            } else {
                error
            }
        })?;
        write_form_lock(local, &sha256, random, committed, catalog_due)?;
        data_safety_sent = true;
    }
    let mut catalog_sent = 0;
    if catalog_due {
        catalog_sent = send_catalog(play, package, &catalog).map_err(|error| {
            if committed {
                catalog_failed_after_commit(&error)
            } else {
                error
            }
        })?;
    }
    let mut web_sent = 0;
    if let Some(web) = web
        && !outcome.declined
        && !options.dry_run
    {
        let landed = Landed {
            committed,
            data_safety_sent,
            catalog_sent,
        };
        web_sent = send_web(web, package, local, &outcome.plan.web_changes, &landed)?;
    }
    Ok(Pushed {
        plan: outcome.plan,
        uploaded: outcome.sends.uploaded,
        committed,
        declined: outcome.declined,
        data_safety_sent,
        catalog_sent,
        web_sent,
        warnings: outcome.sends.warnings,
    })
}

/// What a push sent before its web changes.
struct Landed {
    committed: bool,
    data_safety_sent: bool,
    catalog_sent: usize,
}

/// Writes `changes` one at a time, as `play/app.yml` declares them; returns how many were written.
/// A failure keeps its stage and fix, and its cause names what already landed (D10).
fn send_web(
    web: &mut dyn WebParts,
    package: &str,
    local: &PlayDir,
    changes: &[WebChange],
    landed: &Landed,
) -> Result<usize> {
    let mut written: Vec<&WebChange> = Vec::new();
    for change in changes {
        let want = local
            .app
            .as_ref()
            .and_then(|app| WebState::declared(change.part, app));
        let sent = match want {
            Some(want) => web.write(package, change, &want),
            None => Err(WriteFailed::from(
                Error::new(
                    Stage::Run,
                    format!(
                        "droidless planned a change to {} without its values",
                        change.part.as_str()
                    ),
                )
                .with_fix("report this as a bug"),
            )),
        };
        if let Err(failed) = sent {
            return Err(web_failed(failed, change, landed, &written));
        }
        written.push(change);
    }
    Ok(written.len())
}

/// `failed`'s error with what had landed before it named in its cause: the commit, the form, the
/// catalog, the web changes already read back, and `change` itself when its form was saved before
/// it failed. Its stage, fix and status are kept.
fn web_failed(
    failed: WriteFailed,
    change: &WebChange,
    landed: &Landed,
    written: &[&WebChange],
) -> Error {
    let WriteFailed { error, saved } = failed;
    let mut done: Vec<String> = Vec::new();
    if landed.committed {
        done.push("the listing was committed".to_owned());
    }
    if landed.data_safety_sent {
        done.push("the data safety form was sent".to_owned());
    }
    if landed.catalog_sent > 0 {
        done.push("products and subscriptions were sent".to_owned());
    }
    if !written.is_empty() {
        let names: Vec<String> = written
            .iter()
            .map(|change| format!("{} {}", change.part.as_str(), change.subject))
            .collect();
        let verb = if names.len() == 1 { "was" } else { "were" };
        done.push(format!(
            "{} {verb} saved in the Play Console",
            and_list(&names)
        ));
    }
    if saved {
        done.push(format!(
            "{} {} may have landed",
            change.part.as_str(),
            change.subject
        ));
    }
    if done.is_empty() {
        return error;
    }
    let mut told = Error::new(
        error.stage(),
        format!("{}, but {}", and_list(&done), error.cause()),
    );
    if let Some(fix) = error.fix() {
        told = told.with_fix(fix);
    }
    match error.status() {
        Some(status) => told.with_status(status),
        None => told,
    }
}

/// `a`, `a and b`, `a, b and c`.
fn and_list(names: &[String]) -> String {
    match names.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
#[path = "push_test.rs"]
mod tests;
