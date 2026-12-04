use std::collections::{BTreeMap, BTreeSet};

use droidless_manifest::{ClosedTrack, Part, ProjectFile, TesterSet, TestingSection};

use super::*;
use crate::provision::{AREAS, CredentialSeen, DataSafetySeen, PlaySeen, Step};
use crate::{Action, FieldChange, RemoteOnly, StoreChange, StorePlan};

fn play(bundles: usize) -> PlaySeen {
    PlaySeen {
        bundles,
        apks: 0,
        tracks: BTreeSet::new(),
        groups: BTreeMap::new(),
        store_plan: Some(StorePlan::new("com.example.app")),
        data_safety: DataSafetySeen::NoFile,
        catalog: None,
    }
}

fn observed(play: PlaySeen) -> Observed {
    Observed {
        api_access: CredentialSeen::Works,
        app_opens: Some(true),
        upload_key: Some(true),
        play: Some(play),
    }
}

fn closed(track: &str, groups: &[&str]) -> ClosedTrack {
    ClosedTrack {
        track: track.to_string(),
        groups: Some(groups.iter().map(|g| (*g).to_string()).collect()),
    }
}

fn project(internal: Option<TesterSet>, closed: Vec<ClosedTrack>) -> ProjectFile {
    ProjectFile {
        package: Some(String::from("com.example.app")),
        testing: Some(TestingSection {
            internal,
            closed: Some(closed),
        }),
        ..ProjectFile::default()
    }
}

fn areas(plan: &ProvisionPlan) -> Vec<&'static str> {
    let mut seen: Vec<&'static str> = Vec::new();
    for step in &plan.steps {
        if seen.last() != Some(&step.area) {
            seen.push(step.area);
        }
    }
    seen
}

fn step<'a>(plan: &'a ProvisionPlan, area: &str) -> &'a Step {
    plan.steps.iter().find(|s| s.area == area).unwrap()
}

fn change(action: Action, part: Part, subject: &str, fields: Vec<FieldChange>) -> StoreChange {
    StoreChange {
        action,
        part,
        subject: subject.to_string(),
        fields,
    }
}

fn field(name: &str, from: Option<&str>, to: Option<&str>) -> FieldChange {
    FieldChange {
        name: name.to_string(),
        from: from.map(str::to_string),
        to: to.map(str::to_string),
    }
}

#[test]
fn plan_lists_the_eleven_areas_in_order_when_everything_is_read() {
    // Arrange
    let project = project(None, vec![closed("alpha", &["a@x.org"])]);
    let seen = observed(play(1));
    // Act
    let plan = plan(Some("4976052831"), Some(&project), &seen);
    // Assert
    assert_eq!(areas(&plan), AREAS.to_vec());
    assert_eq!(plan.developer.as_deref(), Some("4976052831"));
    assert!(plan.blockers.is_empty());
    assert!(plan.notes.iter().all(|note| !note.contains("milestone 9")));
}

#[test]
fn plan_blocks_on_the_credential_and_reads_nothing_else_when_it_is_missing() {
    // Arrange
    let mut seen = observed(play(1));
    seen.api_access = CredentialSeen::Missing(String::from("no credential found"));
    seen.app_opens = None;
    seen.upload_key = None;
    seen.play = None;
    // Act
    let plan = plan(None, None, &seen);
    // Assert
    assert_eq!(plan.blockers.len(), 1);
    assert_eq!(plan.blockers[0].area, "cloud");
    assert!(plan.blockers[0].fix.contains("droidless cloud bootstrap"));
    assert_eq!(areas(&plan), vec!["cloud"]);
    assert!(!step(&plan, "cloud").checked);
    assert!(plan.notes.iter().any(|note| note.contains("bootstrap")));
}

#[test]
fn plan_gives_access_and_app_steps_and_one_blocker_when_the_app_does_not_open() {
    // Arrange
    let mut seen = observed(play(0));
    seen.app_opens = Some(false);
    seen.upload_key = None;
    seen.play = None;
    // Act
    let plan = plan(Some("4976052831"), None, &seen);
    // Assert
    assert_eq!(plan.blockers.len(), 1);
    assert_eq!(plan.blockers[0].area, "app");
    for area in ["access", "app"] {
        let found = step(&plan, area);
        assert_eq!(found.action, "manual");
        assert!(found.web);
        assert!(found.checklist.is_some());
    }
    assert!(plan.to_do().is_empty());
}

#[test]
fn plan_marks_signing_and_first_upload_done_when_play_lists_a_bundle() {
    // Arrange
    let with = observed(play(1));
    let without = observed(play(0));
    // Act
    let done = plan(None, None, &with);
    let todo = plan(None, None, &without);
    // Assert
    for area in ["signing", "first-upload"] {
        let found = step(&done, area);
        assert!(found.web && found.checked);
        assert_eq!(found.action, "none");
        assert!(found.checklist.is_some());
        let found = step(&todo, area);
        assert!(found.web && !found.checked);
        assert_eq!(found.action, "manual");
    }
}

#[test]
fn plan_asks_to_create_a_closed_track_when_droidless_yml_names_one_play_lacks() {
    // Arrange
    let project = project(None, vec![closed("alpha", &[])]);
    let seen = observed(play(1));
    // Act
    let plan = plan(None, Some(&project), &seen);
    // Assert
    let todo = plan.to_do();
    assert_eq!(todo.len(), 1);
    assert_eq!(todo[0].area, "testing");
    assert_eq!(todo[0].action, "create");
    assert_eq!(todo[0].subject, "alpha");
    assert!(todo[0].checked);
}

#[test]
fn plan_adds_only_the_groups_play_lacks_when_some_are_there() {
    // Arrange
    let project = project(None, vec![closed("alpha", &["Team@X.org", "new@x.org"])]);
    let mut seen = play(1);
    seen.tracks.insert(String::from("alpha"));
    seen.groups
        .insert(String::from("alpha"), vec![String::from("team@x.org")]);
    // Act
    let plan = plan(None, Some(&project), &observed(seen));
    // Assert
    let todo = plan.to_do();
    assert_eq!(todo.len(), 1);
    assert_eq!(todo[0].action, "add");
    assert!(todo[0].subject.contains("new@x.org"));
    assert!(plan.drift.is_empty());
}

#[test]
fn plan_reports_drift_with_the_remove_command_when_play_has_an_extra_group() {
    // Arrange
    let project = project(None, vec![closed("alpha", &["a@x.org"])]);
    let mut seen = play(1);
    seen.tracks.insert(String::from("alpha"));
    seen.groups.insert(
        String::from("alpha"),
        vec![String::from("a@x.org"), String::from("old@x.org")],
    );
    // Act
    let plan = plan(None, Some(&project), &observed(seen));
    // Assert
    assert_eq!(plan.drift.len(), 1);
    assert_eq!(plan.drift[0].area, "testing");
    assert_eq!(plan.drift[0].subject, "old@x.org");
    assert_eq!(
        plan.drift[0].fix,
        "droidless testers remove --track alpha old@x.org"
    );
    assert!(plan.to_do().is_empty());
}

#[test]
fn plan_makes_internal_testers_a_web_step_when_droidless_yml_lists_emails() {
    // Arrange
    let internal = TesterSet {
        testers: Some(vec![String::from("me@x.org")]),
        groups: None,
    };
    let project = project(Some(internal), vec![]);
    let seen = observed(play(1));
    // Act
    let plan = plan(None, Some(&project), &seen);
    // Assert
    let testing = step(&plan, "testing");
    assert_eq!(testing.action, "manual");
    assert!(testing.web);
    assert!(!testing.checked);
    assert!(testing.checklist.is_some());
    assert!(plan.to_do().is_empty());
}

#[test]
fn plan_sends_the_listing_when_the_store_plan_has_changes() {
    // Arrange
    let mut seen = play(1);
    let mut store = StorePlan::new("com.example.app");
    store.changes.push(change(
        Action::Update,
        Part::Text,
        "listings/en-US",
        vec![field("title", Some("Old"), Some("New"))],
    ));
    seen.store_plan = Some(store);
    // Act
    let plan = plan(None, None, &observed(seen));
    // Assert
    let listing = step(&plan, "listing");
    assert_eq!(listing.action, "send");
    assert!(listing.checked);
    assert_eq!(plan.to_do().len(), 1);
}

#[test]
fn plan_reports_drift_when_a_language_is_only_on_play() {
    // Arrange
    let mut seen = play(1);
    let mut store = StorePlan::new("com.example.app");
    store.remote_only.push(RemoteOnly {
        part: Part::Text,
        subject: String::from("listings/fr-FR"),
    });
    seen.store_plan = Some(store);
    // Act
    let plan = plan(None, None, &observed(seen));
    // Assert
    assert_eq!(plan.drift.len(), 1);
    assert_eq!(plan.drift[0].area, "listing");
    assert_eq!(plan.drift[0].subject, "listings/fr-FR");
    assert_eq!(plan.drift[0].fix, "droidless store push --prune");
    assert_eq!(step(&plan, "listing").action, "none");
}

#[test]
fn plan_leaves_data_safety_unchecked_when_the_lock_matches() {
    // Arrange
    let mut seen = play(1);
    seen.data_safety = DataSafetySeen::Sent;
    let mut unsent = play(1);
    unsent.data_safety = DataSafetySeen::NotSent;
    // Act
    let sent = plan(None, None, &observed(seen));
    let unsent = plan(None, None, &observed(unsent));
    // Assert
    let found = step(&sent, "data-safety");
    assert_eq!(found.action, "none");
    assert!(!found.checked);
    let found = step(&unsent, "data-safety");
    assert_eq!(found.action, "send");
    assert!(!found.checked);
}

#[test]
fn plan_reports_drift_and_no_send_when_the_listing_plan_drops_images() {
    // Arrange
    let mut seen = play(1);
    let mut store = StorePlan::new("com.example.app");
    store.changes.push(change(
        Action::Update,
        Part::Media,
        "listings/en-US/screenshots/phoneScreenshots",
        vec![field("3", Some("sha256:bb"), None)],
    ));
    seen.store_plan = Some(store);
    // Act
    let plan = plan(None, None, &observed(seen));
    // Assert
    assert_eq!(plan.drift.len(), 1);
    assert_eq!(plan.drift[0].area, "listing");
    assert_eq!(plan.drift[0].fix, "droidless store push");
    assert_eq!(
        plan.drift[0].subject,
        "listings/en-US/screenshots/phoneScreenshots"
    );
    assert!(plan.to_do().iter().all(|step| step.area != "listing"));
}

#[test]
fn plan_makes_the_listing_manual_when_play_dir_is_absent() {
    // Arrange
    let mut seen = play(1);
    seen.store_plan = None;
    // Act
    let plan = plan(None, None, &observed(seen));
    // Assert
    let listing = step(&plan, "listing");
    assert_eq!(listing.action, "manual");
    assert!(listing.details.contains("droidless store pull"));
    assert!(!listing.web);
}

#[test]
fn plan_makes_a_tv_track_manual_when_droidless_yml_names_one() {
    // Arrange
    let project = project(
        None,
        vec![closed("tv:beta", &[]), closed("android_xr:beta", &[])],
    );
    let seen = observed(play(1));
    // Act
    let plan = plan(None, Some(&project), &seen);
    // Assert
    let manual: Vec<&Step> = plan
        .steps
        .iter()
        .filter(|step| step.area == "testing")
        .collect();
    assert_eq!(manual.len(), 2);
    for step in manual {
        assert_eq!(step.action, "manual");
        assert!(
            step.details
                .contains("only for the default, wear and automotive")
        );
    }
    assert!(plan.to_do().is_empty());
}

#[test]
fn plan_gives_each_catalog_file_its_step_when_one_differs_and_one_matches() {
    // Arrange
    let mut store = StorePlan::new("com.example.app");
    store.changes.push(StoreChange {
        action: Action::Update,
        part: Part::Subscriptions,
        subject: String::from("subscriptions/pro/monthly/trial"),
        fields: vec![field("phases[0].duration", Some("P7D"), Some("P14D"))],
    });
    let mut seen = play(1);
    seen.catalog = Some(crate::provision::CatalogSeen {
        files: vec![
            String::from("products/coins"),
            String::from("subscriptions/pro"),
        ],
        plan: store,
    });
    // Act
    let plan = plan(None, None, &observed(seen));
    // Assert
    let products: Vec<(&str, &str, bool)> = plan
        .steps
        .iter()
        .filter(|step| step.area == "products")
        .map(|step| (step.action, step.subject.as_str(), step.checked))
        .collect();
    assert_eq!(
        products,
        [
            ("none", "products/coins", true),
            ("send", "subscriptions/pro", true),
        ]
    );
    assert_eq!(plan.to_do().len(), 1);
}

#[test]
fn plan_says_apply_refuses_when_a_catalog_file_would_deactivate() {
    // Arrange
    let mut store = StorePlan::new("com.example.app");
    store.changes.push(StoreChange {
        action: Action::Update,
        part: Part::Subscriptions,
        subject: String::from("subscriptions/pro"),
        fields: vec![field(
            "basePlans[monthly].state",
            Some("ACTIVE"),
            Some("INACTIVE"),
        )],
    });
    let mut seen = play(1);
    seen.catalog = Some(crate::provision::CatalogSeen {
        files: vec![String::from("subscriptions/pro")],
        plan: store,
    });
    // Act
    let plan = plan(None, None, &observed(seen));
    // Assert
    let step = plan
        .steps
        .iter()
        .find(|step| step.area == "products")
        .unwrap();
    assert_eq!(step.action, "send");
    assert_eq!(
        step.details,
        "1 changes to send; it deactivates 1 item(s), which apply refuses: run droidless store push --only products,subscriptions, which asks first"
    );
}

#[test]
fn grant_app_checklist_names_the_account_and_the_app_when_both_are_given() {
    // Arrange
    let email = "droidless@example-project.iam.gserviceaccount.com";
    // Act
    let step = super::grant_app_checklist(Some("1111111111111111111"), email, "com.example.app");
    // Assert
    assert_eq!(step.title, "Give the API account the app");
    assert!(
        step.steps[1].contains(email) && step.steps[1].contains("com.example.app"),
        "{:?}",
        step.steps
    );
    assert!(
        step.console
            .ends_with("/developers/1111111111111111111/users-and-permissions"),
        "{}",
        step.console
    );
}
