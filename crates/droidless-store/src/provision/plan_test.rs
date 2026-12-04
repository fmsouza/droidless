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

/// The checklist of the plan's step in `area` about `subject`, as `--json` shows it.
fn checklist_json(plan: &ProvisionPlan, area: &str, subject: &str) -> serde_json::Value {
    let step = plan
        .steps
        .iter()
        .find(|step| step.area == area && step.subject == subject)
        .unwrap();
    serde_json::to_value(&step.checklist).unwrap()
}

fn with_internal_testers(testers: &[&str]) -> ProjectFile {
    let internal = TesterSet {
        testers: Some(testers.iter().map(|t| (*t).to_string()).collect()),
        groups: None,
    };
    project(Some(internal), Vec::new())
}

#[test]
fn plan_keeps_each_checklist_json_when_its_text_is_a_function() {
    // Arrange
    let file = with_internal_testers(&["a@example.com"]);
    let developer = Some("1111111111111111111");
    let app_list = "https://play.google.com/console/u/0/developers/1111111111111111111/app-list";
    // Act
    let plan = plan(developer, Some(&file), &observed(play(0)));
    // Assert
    assert_eq!(
        checklist_json(&plan, "signing", "Play App Signing"),
        serde_json::json!({
            "title": "Use Play App Signing",
            "steps": [
                "Open the app, then Test and release, App signing",
                "Accept Play App Signing when the first bundle asks",
            ],
            "console": app_list,
            "verify": "Play lists a bundle",
        })
    );
    assert_eq!(
        checklist_json(&plan, "first-upload", "the first bundle"),
        serde_json::json!({
            "title": "Upload the first bundle",
            "steps": [
                "Open the app, then Test and release, Testing, Internal testing",
                "Create a release and upload the bundle",
            ],
            "console": app_list,
            "verify": "Play lists a bundle",
        })
    );
    assert_eq!(
        checklist_json(&plan, "declarations", "app content declarations"),
        serde_json::json!({
            "title": "Fill in the declarations",
            "steps": [
                "Open the app, then Policy and programs, App content",
                "Answer each declaration the page lists",
            ],
            "console": app_list,
        })
    );
    assert_eq!(
        checklist_json(&plan, "testing", "internal testers"),
        serde_json::json!({
            "title": "Set the internal testers",
            "steps": [
                "Open the app, then Test and release, Testing, Internal testing",
                "Open the Testers tab and add the email list",
            ],
            "console": "https://play.google.com/console",
        })
    );
    let checklist_of = |area: &str| step(&plan, area).checklist.clone();
    assert_eq!(
        checklist_of("signing"),
        Some(app_signing_checklist(developer))
    );
    assert_eq!(
        checklist_of("first-upload"),
        Some(first_bundle_checklist(developer))
    );
    assert_eq!(
        checklist_of("declarations"),
        Some(app_content_checklist(developer))
    );
    assert_eq!(checklist_of("testing"), Some(internal_testers_checklist()));
}

/// A plan in which the app opens, with `testers` as the internal testers.
fn read_plan(testers: &[&str]) -> ProvisionPlan {
    let file = with_internal_testers(testers);
    plan(Some("1111111111111111111"), Some(&file), &observed(play(1)))
}

fn by_hand(subject: &str) -> crate::ByHand {
    crate::ByHand {
        change: crate::WebChange {
            part: droidless_manifest::WebPart::Declarations,
            subject: subject.to_string(),
            fields: Vec::new(),
        },
        step: crate::declarations::health_checklist(None),
    }
}

#[test]
fn with_console_marks_the_declarations_to_send_when_the_console_differs() {
    // Arrange
    let mut plan = read_plan(&[]);
    let seen = ConsoleSeen {
        declarations: Some(DeclarationsSeen {
            writes: 2,
            by_hand: vec![by_hand("healthFeatures")],
        }),
        internal_testers: None,
    };
    // Act
    with_console(&mut plan, Some("1111111111111111111"), &seen);
    // Assert
    let step = step(&plan, "declarations");
    assert_eq!((step.action, step.web, step.checked), ("send", true, true));
    assert_eq!(
        step.details,
        "2 change(s) to save in Play Console; 1 by hand"
    );
    assert_eq!(
        plan.notes,
        [
            "declarations healthFeatures: by hand: Declare the health features: Open the app, then Policy and programs, App content; Open Health apps, tick each health feature the app offers, or that it is not a health app, and save; start at https://play.google.com/console"
        ]
    );
    assert_eq!(plan.to_do().len(), 1);
}

#[test]
fn with_console_marks_the_declarations_done_when_the_console_holds_them() {
    // Arrange
    let mut plan = read_plan(&[]);
    let seen = ConsoleSeen {
        declarations: Some(DeclarationsSeen::default()),
        internal_testers: None,
    };
    // Act
    with_console(&mut plan, None, &seen);
    // Assert
    let step = step(&plan, "declarations");
    assert_eq!((step.action, step.checked), ("none", true));
    assert_eq!(
        step.details,
        "Play Console holds what play/app.yml declares"
    );
}

#[test]
fn with_console_marks_the_internal_testers_to_create_when_no_list_holds_them() {
    // Arrange
    let mut plan = read_plan(&["a@example.com", "b@example.com"]);
    let seen = ConsoleSeen {
        declarations: None,
        internal_testers: Some(TestersSeen::Create {
            name: testers_list_name("com.example.app"),
            count: 2,
        }),
    };
    // Act
    with_console(&mut plan, None, &seen);
    // Assert
    let testers = step(&plan, "testing");
    assert_eq!(
        (testers.action, testers.web, testers.checked),
        ("create", true, true)
    );
    assert_eq!(
        testers.details,
        "create the email list com.example.app internal testers with 2 address(es), then put it on internal"
    );
    assert_eq!(
        step(&plan, "declarations").action,
        "manual",
        "the declarations were not read"
    );
}

#[test]
fn with_console_gives_the_list_update_step_when_the_list_holds_other_addresses() {
    // Arrange
    let mut plan = read_plan(&["a@example.com"]);
    let name = testers_list_name("com.example.app");
    let seen = ConsoleSeen {
        declarations: None,
        internal_testers: Some(TestersSeen::ByHand(name.clone())),
    };
    // Act
    with_console(&mut plan, Some("1111111111111111111"), &seen);
    // Assert
    let step = step(&plan, "testing");
    assert_eq!((step.action, step.checked), ("manual", true));
    assert_eq!(
        step.checklist,
        Some(crate::declarations::email_list_update_checklist(
            Some("1111111111111111111"),
            &name
        ))
    );
}

fn list(id: &str, name: &str, addresses: &[&str]) -> TesterList {
    TesterList {
        id: id.to_string(),
        name: name.to_string(),
        addresses: addresses.iter().map(|a| (*a).to_string()).collect(),
    }
}

fn wanted(addresses: &[&str]) -> Vec<String> {
    addresses.iter().map(|a| (*a).to_string()).collect()
}

#[test]
fn testers_seen_is_held_when_the_lists_on_the_track_name_every_tester() {
    // Arrange
    let lists = [
        list("1", "QA team", &["A@example.com"]),
        list("2", "Others", &["b@example.com"]),
    ];
    // Act
    let seen = testers_seen(
        "com.example.app",
        &wanted(&["a@example.com", "b@example.com"]),
        &lists,
        &[String::from("1"), String::from("2")],
    );
    // Assert
    assert_eq!(seen, TestersSeen::Held);
}

#[test]
fn testers_seen_puts_the_list_holding_exactly_the_testers_when_it_is_off_the_track() {
    // Arrange
    let lists = [list("1", "QA team", &["a@example.com", "B@example.com"])];
    // Act
    let seen = testers_seen(
        "com.example.app",
        &wanted(&["b@example.com", "a@example.com"]),
        &lists,
        &[],
    );
    // Assert
    assert_eq!(
        seen,
        TestersSeen::Put {
            id: String::from("1"),
            name: String::from("QA team"),
        }
    );
}

#[test]
fn testers_seen_puts_the_exact_list_by_id_when_two_lists_share_its_name() {
    // Arrange
    let lists = [
        list("1", "QA team", &["a@example.com", "c@example.com"]),
        list("2", "QA team", &["a@example.com"]),
    ];
    // Act
    let seen = testers_seen("com.example.app", &wanted(&["a@example.com"]), &lists, &[]);
    // Assert
    assert_eq!(
        seen,
        TestersSeen::Put {
            id: String::from("2"),
            name: String::from("QA team"),
        }
    );
}

#[test]
fn testers_seen_is_by_hand_when_droidless_list_holds_other_addresses() {
    // Arrange
    let lists = [list(
        "1",
        "com.example.app internal testers",
        &["c@example.com"],
    )];
    // Act
    let seen = testers_seen("com.example.app", &wanted(&["a@example.com"]), &lists, &[]);
    // Assert
    assert_eq!(
        seen,
        TestersSeen::ByHand(String::from("com.example.app internal testers"))
    );
}

#[test]
fn testers_seen_creates_droidless_list_when_no_list_holds_the_testers() {
    // Arrange
    let lists = [list("1", "QA team", &["c@example.com"])];
    // Act
    let seen = testers_seen(
        "com.example.app",
        &wanted(&["a@example.com", "A@example.com", "b@example.com"]),
        &lists,
        &[String::from("1")],
    );
    // Assert
    assert_eq!(
        seen,
        TestersSeen::Create {
            name: String::from("com.example.app internal testers"),
            count: 2,
        }
    );
}
