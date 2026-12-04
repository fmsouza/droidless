//! The plan: what was read, turned into one step per area.

use std::collections::BTreeSet;

use droidless_manifest::{ClosedTrack, Part, ProjectFile};

use super::{
    Blocker, CatalogSeen, ConsoleSeen, CredentialSeen, DataSafetySeen, DeclarationsSeen, Drift,
    Observed, PlaySeen, ProvisionPlan, Step, TesterList, TestersSeen,
};
use crate::declarations::email_list_update_checklist;
use crate::web::{ConsolePage, WebStep, console_url};
use crate::{Action, FormFactor, StorePlan, form_factor};

const DEFAULT_UPLOAD_KEY: &str = "DROIDLESS_UPLOAD_KEYSTORE";
const BOOTSTRAP: &str = "droidless cloud bootstrap --project-id <id>";
/// How the access and app steps are seen done.
const EDIT_OPENS: &str = "an edit on the package opens";
const NO_CLOSED_TV: &str =
    "the API creates closed tracks only for the default, wear and automotive form factors";

/// The plan for a project from what was read.
///
/// Nothing here reads anything: a blocker ends the plan where the read stopped.
#[must_use]
pub fn plan(
    developer: Option<&str>,
    project: Option<&ProjectFile>,
    observed: &Observed,
) -> ProvisionPlan {
    let mut out = ProvisionPlan {
        developer: developer.map(str::to_string),
        steps: Vec::new(),
        drift: Vec::new(),
        blockers: Vec::new(),
        notes: Vec::new(),
    };
    if !cloud(&mut out, observed) {
        return out;
    }
    if !access_and_app(&mut out, developer, project, observed) {
        return out;
    }
    if let Some(found) = observed.upload_key {
        // The spec's order puts the key between access and the app.
        let at = out.steps.iter().position(|s| s.area == "app");
        out.steps
            .insert(at.unwrap_or(out.steps.len()), upload_key(project, found));
    }
    if let Some(play) = &observed.play {
        play_areas(&mut out, developer, project, play);
    }
    out.steps.push(declarations(developer));
    if let Some(play) = &observed.play {
        testing(&mut out, project, play);
    }
    products(
        &mut out,
        observed
            .play
            .as_ref()
            .and_then(|play| play.catalog.as_ref()),
    );
    out
}

fn step(area: &'static str, action: &'static str, subject: &str, details: &str) -> Step {
    Step {
        area,
        action,
        subject: subject.to_string(),
        details: details.to_string(),
        web: false,
        checked: false,
        checklist: None,
    }
}

fn web_step(
    area: &'static str,
    action: &'static str,
    subject: &str,
    details: &str,
    checklist: WebStep,
) -> Step {
    Step {
        web: true,
        checklist: Some(checklist),
        ..step(area, action, subject, details)
    }
}

fn checklist(title: &str, steps: &[&str], console: String, verify: Option<&str>) -> WebStep {
    WebStep {
        title: title.to_string(),
        steps: steps.iter().map(|text| (*text).to_string()).collect(),
        console,
        verify: verify.map(str::to_string),
    }
}

/// The cloud step; whether the read can go on.
fn cloud(out: &mut ProvisionPlan, observed: &Observed) -> bool {
    match &observed.api_access {
        CredentialSeen::Works => {
            out.steps.push(Step {
                checked: true,
                ..step("cloud", "none", "API credential", "gives a token")
            });
            true
        }
        CredentialSeen::Missing(cause) => {
            out.steps
                .push(step("cloud", "manual", "API credential", cause));
            out.blockers.push(Blocker {
                area: "cloud",
                cause: cause.clone(),
                fix: BOOTSTRAP.to_string(),
            });
            out.notes.push(format!(
                "run {BOOTSTRAP}: it needs a person's sign-in, so provision does not"
            ));
            false
        }
    }
}

/// The access and app steps; whether the read can go on.
fn access_and_app(
    out: &mut ProvisionPlan,
    developer: Option<&str>,
    project: Option<&ProjectFile>,
    observed: &Observed,
) -> bool {
    if observed.app_opens == Some(true) {
        out.steps.push(Step {
            checked: true,
            ..step("access", "none", "Play Console access", "an edit opens")
        });
        out.steps.push(Step {
            checked: true,
            ..step("app", "none", &package(project), "the app exists")
        });
        return true;
    }
    out.steps.push(web_step(
        "access",
        "manual",
        "invite the API account to Play",
        "droidless cannot invite an account",
        invite_checklist(developer),
    ));
    out.steps.push(web_step(
        "app",
        "manual",
        &package(project),
        "droidless cannot create the app",
        create_app_checklist(developer),
    ));
    out.blockers.push(Blocker {
        area: "app",
        cause: String::from(
            "an edit on the package does not open; Google answers 403 or 404 alike for an app that does not exist and one the account cannot see",
        ),
        fix: String::from(
            "invite the API account to the Play Console, or create the app, by the access and app steps",
        ),
    });
    false
}

/// The checklist of the `access` step: inviting the API account to the Play Console by hand.
#[must_use]
pub fn invite_checklist(developer: Option<&str>) -> WebStep {
    checklist(
        "Invite the API account",
        &[
            "Open Users and permissions",
            "Choose \"Invite new users\", enter the service account's email",
            "Give it the permissions your commands need (docs/cloud.md lists them)",
        ],
        console_url(developer, ConsolePage::UsersAndPermissions),
        Some(EDIT_OPENS),
    )
}

/// The checklist of the `access` step when the API account `email` is already a user of the
/// developer without the app `package`: adding the app to its permissions by hand, which the
/// invite form cannot do.
#[must_use]
pub fn grant_app_checklist(developer: Option<&str>, email: &str, package: &str) -> WebStep {
    let open = format!("Open {email}, then add the app {package} to its app permissions");
    checklist(
        "Give the API account the app",
        &[
            "Open Users and permissions",
            &open,
            "Tick the permissions your commands need (docs/cloud.md lists them), then save",
        ],
        console_url(developer, ConsolePage::UsersAndPermissions),
        Some(EDIT_OPENS),
    )
}

/// The checklist of the `app` step: creating the app record in the Play Console by hand.
#[must_use]
pub fn create_app_checklist(developer: Option<&str>) -> WebStep {
    checklist(
        "Create the app",
        &[
            "Open All apps, then Create app",
            "Enter the app's name, language, app or game, and free or paid",
            "Accept the declarations",
        ],
        console_url(developer, ConsolePage::AppList),
        Some(EDIT_OPENS),
    )
}

fn package(project: Option<&ProjectFile>) -> String {
    project
        .and_then(|file| file.package.clone())
        .unwrap_or_else(|| String::from("the app"))
}

fn upload_key(project: Option<&ProjectFile>, found: bool) -> Step {
    let name = project
        .and_then(|file| file.signing.as_ref())
        .and_then(|signing| signing.upload_key.as_deref())
        .unwrap_or(DEFAULT_UPLOAD_KEY);
    if found {
        Step {
            checked: true,
            ..step("upload-key", "none", name, "the store holds it")
        }
    } else {
        Step {
            checked: true,
            ..step(
                "upload-key",
                "manual",
                name,
                &format!("the store holds no entry {name}: run droidless secrets import"),
            )
        }
    }
}

/// `signing` and `first-upload`, `listing` and `data-safety`.
fn play_areas(
    out: &mut ProvisionPlan,
    developer: Option<&str>,
    project: Option<&ProjectFile>,
    play: &PlaySeen,
) {
    let _ = project;
    let uploaded = play.bundles > 0;
    out.steps.push(Step {
        checked: uploaded,
        ..web_step(
            "signing",
            if uploaded { "none" } else { "manual" },
            "Play App Signing",
            if uploaded {
                "Play lists a bundle, so Play App Signing is on"
            } else {
                "turned on with the first bundle"
            },
            app_signing_checklist(developer),
        )
    });
    out.steps.push(Step {
        checked: uploaded,
        ..web_step(
            "first-upload",
            if uploaded { "none" } else { "manual" },
            "the first bundle",
            if uploaded {
                "Play lists a bundle"
            } else {
                "Play lists no bundle"
            },
            first_bundle_checklist(developer),
        )
    });
    listing(out, play.store_plan.as_ref());
    out.steps.push(data_safety(play.data_safety));
}

fn listing(out: &mut ProvisionPlan, store: Option<&StorePlan>) {
    let Some(store) = store else {
        out.steps.push(step(
            "listing",
            "manual",
            "the listing",
            "the project has no play/: run droidless store pull to start play/",
        ));
        return;
    };
    for only in &store.remote_only {
        out.drift.push(Drift {
            area: "listing",
            subject: only.subject.clone(),
            details: String::from("only on Play"),
            fix: String::from("droidless store push --prune"),
        });
    }
    let mut dropping = false;
    for change in &store.changes {
        let drops = change.action == Action::Delete
            || (change.part == Part::Media && change.fields.iter().any(|f| f.to.is_none()));
        if drops {
            dropping = true;
            out.drift.push(Drift {
                area: "listing",
                subject: change.subject.clone(),
                details: String::from("the local files hold fewer than Play"),
                fix: String::from("droidless store push"),
            });
        }
    }
    let changes = store.in_edit();
    let (action, details) = if dropping || store.deletions() > 0 {
        (
            "none",
            String::from("a push would delete: apply never deletes"),
        )
    } else if changes > 0 {
        ("send", format!("{changes} changes to send"))
    } else {
        ("none", String::from("Play matches play/"))
    };
    out.steps.push(Step {
        checked: true,
        ..step("listing", action, "the listing", &details)
    });
}

/// What `provision apply` tells to run for what only Play holds of the catalog (D22).
const CATALOG_PRUNE: &str = "droidless store push --only products,subscriptions --prune";

/// One step per catalog file: `create` when Play lacks it, `send` when it differs, `none` when
/// they agree; Play-only items are drift. Without a file, one `none` step (D22).
fn products(out: &mut ProvisionPlan, seen: Option<&CatalogSeen>) {
    for only in seen.map_or(&[][..], |seen| seen.plan.remote_only.as_slice()) {
        out.drift.push(Drift {
            area: "products",
            subject: only.subject.clone(),
            details: String::from("only on Play"),
            fix: String::from(CATALOG_PRUNE),
        });
    }
    let Some(seen) = seen.filter(|seen| !seen.files.is_empty()) else {
        out.steps.push(step(
            "products",
            "none",
            "products and subscriptions",
            "no products or subscriptions in play/",
        ));
        return;
    };
    for file in &seen.files {
        let nested = format!("{file}/");
        let mut of_file = StorePlan::new(&seen.plan.package_name);
        of_file.changes = seen
            .plan
            .changes
            .iter()
            .filter(|change| change.subject == *file || change.subject.starts_with(&nested))
            .cloned()
            .collect();
        let changes = &of_file.changes;
        let created = changes
            .iter()
            .any(|change| change.subject == *file && change.action == Action::Create);
        let (action, details) = if created {
            ("create", String::from("Play lacks it"))
        } else if changes.is_empty() {
            ("none", String::from("Play matches play/"))
        } else {
            let mut details = format!("{} changes to send", changes.len());
            // Apply refuses a deactivation; only `store push` asks D8's question (pre-flight 5).
            let stopped = of_file.deactivations();
            if stopped > 0 {
                details.push_str(&format!(
                    "; it deactivates {stopped} item(s), which apply refuses: run droidless store push --only products,subscriptions, which asks first"
                ));
            }
            ("send", details)
        };
        out.steps.push(Step {
            checked: true,
            ..step("products", action, file, &details)
        });
    }
}

fn data_safety(seen: DataSafetySeen) -> Step {
    let subject = "data safety";
    match seen {
        DataSafetySeen::NoFile => step(
            "data-safety",
            "none",
            subject,
            "play/data-safety.csv is absent",
        ),
        DataSafetySeen::Sent => step(
            "data-safety",
            "none",
            subject,
            "sent from this project (play/data-safety.lock matches play/data-safety.csv); Play's form is not read",
        ),
        DataSafetySeen::NotSent => step(
            "data-safety",
            "send",
            subject,
            "play/data-safety.csv is not sent yet; Play's form is not read",
        ),
    }
}

/// How the signing and first-upload steps are seen done.
const BUNDLE_LISTED: &str = "Play lists a bundle";

/// The checklist of the `signing` step: Play App Signing, turned on with the first bundle (M6b).
#[must_use]
pub fn app_signing_checklist(developer: Option<&str>) -> WebStep {
    checklist(
        "Use Play App Signing",
        &[
            "Open the app, then Test and release, App signing",
            "Accept Play App Signing when the first bundle asks",
        ],
        console_url(developer, ConsolePage::AppList),
        Some(BUNDLE_LISTED),
    )
}

/// The checklist of the `first-upload` step: the first bundle, uploaded by hand (M6b).
#[must_use]
pub fn first_bundle_checklist(developer: Option<&str>) -> WebStep {
    checklist(
        "Upload the first bundle",
        &[
            "Open the app, then Test and release, Testing, Internal testing",
            "Create a release and upload the bundle",
        ],
        console_url(developer, ConsolePage::AppList),
        Some(BUNDLE_LISTED),
    )
}

/// The checklist of the `declarations` step: every declaration App content lists.
#[must_use]
pub fn app_content_checklist(developer: Option<&str>) -> WebStep {
    checklist(
        "Fill in the declarations",
        &[
            "Open the app, then Policy and programs, App content",
            "Answer each declaration the page lists",
        ],
        console_url(developer, ConsolePage::AppList),
        None,
    )
}

/// The checklist of the `testing` step of the internal testers: the email list on the internal
/// track. It starts at the Console itself, as it always has.
#[must_use]
pub fn internal_testers_checklist() -> WebStep {
    checklist(
        "Set the internal testers",
        &[
            "Open the app, then Test and release, Testing, Internal testing",
            "Open the Testers tab and add the email list",
        ],
        console_url(None, ConsolePage::AppList),
        None,
    )
}

/// The name of the email list `provision apply` makes for the internal testers of `package`.
#[must_use]
pub fn testers_list_name(package: &str) -> String {
    format!("{package} internal testers")
}

fn declarations(developer: Option<&str>) -> Step {
    web_step(
        "declarations",
        "manual",
        "app content declarations",
        "only the Play Console holds them",
        app_content_checklist(developer),
    )
}

/// `addresses` lowercased, sorted, without repeats: how a list's addresses compare.
fn normalized<'a>(addresses: impl Iterator<Item = &'a String>) -> Vec<String> {
    let set: BTreeSet<String> = addresses.map(|address| address.to_lowercase()).collect();
    set.into_iter().collect()
}

/// The internal testers `wanted` against the developer's email `lists` and the IDs of those on
/// the internal track, `on_track`. Held when the lists on the track name every tester; else the
/// list holding exactly them is put on the track, by its ID; else droidless's own list
/// ([`testers_list_name`]) is created, or, when a list by that name holds other addresses, left by
/// hand. Addresses compare without case or repeats.
#[must_use]
pub fn testers_seen(
    package: &str,
    wanted: &[String],
    lists: &[TesterList],
    on_track: &[String],
) -> TestersSeen {
    let addresses = normalized(wanted.iter());
    let held: BTreeSet<String> = lists
        .iter()
        .filter(|list| on_track.contains(&list.id))
        .flat_map(|list| list.addresses.iter().map(|address| address.to_lowercase()))
        .collect();
    if addresses.iter().all(|address| held.contains(address)) {
        return TestersSeen::Held;
    }
    if let Some(list) = lists
        .iter()
        .find(|list| normalized(list.addresses.iter()) == addresses)
    {
        return TestersSeen::Put {
            id: list.id.clone(),
            name: list.name.clone(),
        };
    }
    let name = testers_list_name(package);
    if lists.iter().any(|list| list.name == name) {
        return TestersSeen::ByHand(name);
    }
    TestersSeen::Create {
        name,
        count: addresses.len(),
    }
}

/// The subject of the internal testers' step.
const INTERNAL_TESTERS: &str = "internal testers";

/// Turns the plan's `declarations` and internal testers' steps into what a Play Console session
/// read for them (pre-flight 15): each read step is checked, and is a step `provision apply`
/// carries out through the Console when it creates, adds or sends. A declaration droidless does
/// not write is a note with its step; a list whose addresses differ is the list's step by hand.
/// A step `seen` did not read stays the plan's checklist.
pub fn with_console(plan: &mut ProvisionPlan, developer: Option<&str>, seen: &ConsoleSeen) {
    for step in &mut plan.steps {
        match (step.area, step.subject.as_str()) {
            ("declarations", _) => {
                if let Some(read) = &seen.declarations {
                    declarations_read(step, read);
                }
            }
            ("testing", INTERNAL_TESTERS) => {
                if let Some(read) = &seen.internal_testers {
                    testers_read(step, developer, read);
                }
            }
            _ => {}
        }
    }
    if let Some(read) = &seen.declarations {
        plan.notes.extend(read.by_hand.iter().map(|item| {
            format!(
                "declarations {}: by hand: {}",
                item.change.subject,
                item.step.instructions()
            )
        }));
    }
}

fn declarations_read(step: &mut Step, read: &DeclarationsSeen) {
    let hand = read.by_hand.len();
    let (action, details) = match (read.writes, hand) {
        (0, 0) => (
            "none",
            String::from("Play Console holds what play/app.yml declares"),
        ),
        (0, hand) => (
            "manual",
            format!("{hand} change(s) by hand in Play Console"),
        ),
        (writes, 0) => (
            "send",
            format!("{writes} change(s) to save in Play Console"),
        ),
        (writes, hand) => (
            "send",
            format!("{writes} change(s) to save in Play Console; {hand} by hand"),
        ),
    };
    step.action = action;
    step.details = details;
    step.checked = true;
}

fn testers_read(step: &mut Step, developer: Option<&str>, read: &TestersSeen) {
    let (action, details) = match read {
        TestersSeen::Held => (
            "none",
            String::from("the email lists on internal hold every tester"),
        ),
        TestersSeen::Put { name, .. } => ("add", format!("put the email list {name} on internal")),
        TestersSeen::Create { name, count } => (
            "create",
            format!(
                "create the email list {name} with {count} address(es), then put it on internal"
            ),
        ),
        TestersSeen::ByHand(name) => {
            step.checklist = Some(email_list_update_checklist(developer, name));
            (
                "manual",
                format!(
                    "the email list {name} holds other addresses, which droidless cannot change"
                ),
            )
        }
    };
    step.action = action;
    step.details = details;
    step.checked = true;
}

fn testing(out: &mut ProvisionPlan, project: Option<&ProjectFile>, play: &PlaySeen) {
    let before = out.steps.len();
    if let Some(section) = project.and_then(|file| file.testing.as_ref()) {
        if let Some(internal) = &section.internal {
            if let Some(emails) = internal.testers.as_ref().filter(|e| !e.is_empty()) {
                out.steps.push(web_step(
                    "testing",
                    "manual",
                    INTERNAL_TESTERS,
                    &format!("email lists have no API: {}", emails.join(", ")),
                    internal_testers_checklist(),
                ));
            }
            groups(
                out,
                play,
                "internal",
                internal.groups.as_deref().unwrap_or_default(),
            );
        }
        for closed in section.closed.as_deref().unwrap_or_default() {
            closed_track(out, play, closed);
        }
    }
    if out.steps.len() == before {
        out.steps.push(Step {
            checked: true,
            ..step(
                "testing",
                "none",
                "testing tracks",
                "droidless.yml names nothing Play lacks",
            )
        });
    }
}

fn closed_track(out: &mut ProvisionPlan, play: &PlaySeen, closed: &ClosedTrack) {
    let track = closed.track.as_str();
    if !play.tracks.contains(track) {
        match form_factor(track) {
            Ok(FormFactor::Tv | FormFactor::Xr) => {
                out.steps.push(Step {
                    checked: true,
                    ..step(
                        "testing",
                        "manual",
                        track,
                        &format!("{NO_CLOSED_TV}: create tv and android_xr tracks in Play Console"),
                    )
                });
                return;
            }
            Ok(_) => out.steps.push(Step {
                checked: true,
                ..step("testing", "create", track, "a closed track Play lacks")
            }),
            Err(error) => {
                out.steps.push(Step {
                    checked: true,
                    ..step("testing", "manual", track, &error.to_string())
                });
                return;
            }
        }
    }
    groups(
        out,
        play,
        track,
        closed.groups.as_deref().unwrap_or_default(),
    );
}

/// The groups `track` should have against those it has: `add` the missing, drift the extra.
fn groups(out: &mut ProvisionPlan, play: &PlaySeen, track: &str, wanted: &[String]) {
    let on_play = play
        .groups
        .get(track)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let has = |list: &[String], group: &str| list.iter().any(|g| g.eq_ignore_ascii_case(group));
    for group in wanted.iter().filter(|group| !has(on_play, group)) {
        out.steps.push(Step {
            checked: true,
            ..step(
                "testing",
                "add",
                &format!("{group} to {track}"),
                "a group the track lacks",
            )
        });
    }
    for group in on_play.iter().filter(|group| !has(wanted, group)) {
        out.drift.push(Drift {
            area: "testing",
            subject: group.clone(),
            details: format!("on track {track} but not in droidless.yml"),
            fix: format!("droidless testers remove --track {track} {group}"),
        });
    }
}

#[cfg(test)]
#[path = "plan_test.rs"]
mod tests;
