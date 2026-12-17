use std::sync::Arc;

use droidless_http::testing::ScriptedTransport;
use droidless_http::{Body, Method};
use droidless_testkit::{SequenceRandom, png, sha256_hex};
use serde_json::{Value, json};

use super::*;
use crate::fixture_test::{PACKAGE, play_over, tree};

const EDIT: &str = "/androidpublisher/v3/applications/com.example.app/edits/e1";
const COMMIT: &str = "POST /androidpublisher/v3/applications/com.example.app/edits/e1:commit?changesInReviewBehavior=ERROR_IF_IN_REVIEW";
const PHONE: &str = "listings/en-US/screenshots/phoneScreenshots";

fn step(area: &'static str, action: &'static str, subject: &str) -> Step {
    Step {
        area,
        action,
        subject: subject.to_string(),
        details: String::new(),
        web: false,
        checked: true,
        checklist: None,
    }
}

fn plan_of(steps: Vec<Step>) -> ProvisionPlan {
    ProvisionPlan {
        developer: None,
        steps,
        drift: Vec::new(),
        blockers: Vec::new(),
        notes: Vec::new(),
    }
}

fn options() -> ApplyOptions {
    ApplyOptions {
        commit: CommitOptions::default(),
        workers: 1,
    }
}

/// Every request sent but the token's, as `METHOD path?query`.
fn sent(transport: &ScriptedTransport) -> Vec<String> {
    transport
        .sent()
        .iter()
        .filter(|request| request.url.host() != "oauth2.googleapis.com")
        .map(|request| match request.url.query() {
            Some(query) => format!("{} {}?{query}", request.method.as_str(), request.url.path()),
            None => format!("{} {}", request.method.as_str(), request.url.path()),
        })
        .collect()
}

fn put_bodies(transport: &ScriptedTransport) -> Vec<Value> {
    transport
        .sent()
        .iter()
        .filter(|request| request.method == Method::Put)
        .filter_map(|request| match &request.body {
            Body::Json(value) => Some(value.clone()),
            _ => None,
        })
        .collect()
}

fn edit(transport: &ScriptedTransport) {
    transport.then_json(200, json!({"id": "e1", "expiryTimeSeconds": "1"}));
}

fn shot(seed: u8) -> Vec<u8> {
    png(1080, 1920, false, seed)
}

#[test]
fn apply_creates_the_closed_track_and_adds_its_group_when_both_steps_are_planned() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    edit(&transport);
    transport.then_json(200, json!({"tracks": [{"track": "internal"}]}));
    transport.then_json(200, json!({"track": "alpha"}));
    transport.then_json(200, json!({"googleGroups": ["qa@example.com"]}));
    transport.then_json(200, json!({"id": "e1"}));
    let plan = plan_of(vec![
        step("testing", "create", "alpha"),
        step("testing", "add", "qa@example.com to alpha"),
    ]);
    // Act
    let applied = apply(
        &play,
        PACKAGE,
        None,
        None,
        plan,
        &options(),
        &SequenceRandom::new(),
    );
    // Assert
    assert!(applied.failed.is_none(), "{:?}", applied.failed);
    assert_eq!(applied.done.len(), 2);
    assert!(applied.committed);
    assert_eq!(
        sent(&transport),
        [
            format!("POST {}", EDIT.trim_end_matches("/e1")),
            format!("GET {EDIT}/tracks"),
            format!("POST {EDIT}/tracks"),
            format!("PUT {EDIT}/testers/alpha"),
            COMMIT.to_string(),
        ]
    );
    assert_eq!(
        put_bodies(&transport),
        [json!({"googleGroups": ["qa@example.com"]})]
    );
}

#[test]
fn apply_keeps_the_groups_play_has_when_it_adds_one() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    edit(&transport);
    transport.then_json(200, json!({"tracks": [{"track": "beta"}]}));
    transport.then_json(200, json!({"googleGroups": ["Old@example.com"]}));
    transport.then_json(200, json!({"googleGroups": []}));
    transport.then_json(200, json!({"id": "e1"}));
    let plan = plan_of(vec![step("testing", "add", "new@example.com to beta")]);
    // Act
    let applied = apply(
        &play,
        PACKAGE,
        None,
        None,
        plan,
        &options(),
        &SequenceRandom::new(),
    );
    // Assert
    assert!(applied.failed.is_none(), "{:?}", applied.failed);
    assert_eq!(
        put_bodies(&transport),
        [json!({"googleGroups": ["Old@example.com", "new@example.com"]})]
    );
}

#[test]
fn apply_sends_nothing_and_stays_uncommitted_when_the_group_is_already_there() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    edit(&transport);
    transport.then_json(200, json!({"tracks": [{"track": "beta"}]}));
    transport.then_json(200, json!({"googleGroups": ["a@example.com"]}));
    transport.then(droidless_http::Response {
        status: 204,
        headers: Vec::new(),
        body: Vec::new(),
    });
    let plan = plan_of(vec![step("testing", "add", "A@example.com to beta")]);
    // Act
    let applied = apply(
        &play,
        PACKAGE,
        None,
        None,
        plan,
        &options(),
        &SequenceRandom::new(),
    );
    // Assert
    assert!(applied.failed.is_none());
    assert_eq!(applied.done.len(), 1);
    assert!(!applied.committed);
    assert!(put_bodies(&transport).is_empty());
}

#[test]
fn apply_fails_the_step_and_lists_the_rest_when_google_refuses_the_testers() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    edit(&transport);
    transport.then_json(200, json!({"tracks": [{"track": "beta"}]}));
    transport.then_json(
        403,
        json!({"error": {"code": 403, "message": "no", "status": "PERMISSION_DENIED"}}),
    );
    transport.then(droidless_http::Response {
        status: 204,
        headers: Vec::new(),
        body: Vec::new(),
    });
    let mut manual = step("app", "manual", "com.example.app");
    manual.web = true;
    let plan = plan_of(vec![
        manual,
        step("testing", "add", "a@example.com to beta"),
        step("testing", "add", "b@example.com to beta"),
    ]);
    // Act
    let applied = apply(
        &play,
        PACKAGE,
        None,
        None,
        plan,
        &options(),
        &SequenceRandom::new(),
    );
    // Assert
    let failed = applied.failed.unwrap();
    assert_eq!(failed.step.subject, "a@example.com to beta");
    assert!(failed.error.starts_with("[account]"), "{}", failed.error);
    assert!(applied.done.is_empty());
    assert!(!applied.committed);
    let left: Vec<&str> = applied.left.iter().map(|s| s.subject.as_str()).collect();
    assert_eq!(left, ["com.example.app", "b@example.com to beta"]);
}

#[test]
fn apply_sends_no_listing_when_a_screenshot_group_got_shorter() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    edit(&transport);
    transport.then_json(200, json!({"defaultLanguage": "en-US"}));
    transport.then_json(
        200,
        json!({"listings": [{"language": "en-US", "title": "T"}]}),
    );
    let on_play = [sha256_hex(&shot(1)), sha256_hex(&shot(2))];
    let phone: Vec<Value> = on_play
        .iter()
        .enumerate()
        .map(|(index, hash)| json!({"id": format!("p{index}"), "sha256": hash}))
        .collect();
    transport.then_json(200, json!({"images": phone}));
    for _ in 0..7 {
        transport.then_json(200, json!({}));
    }
    transport.then(droidless_http::Response {
        status: 204,
        headers: Vec::new(),
        body: Vec::new(),
    });
    let one = shot(1);
    let (_dir, local) = tree(&[(&format!("{PHONE}/01-s.png"), &one)]);
    let plan = plan_of(vec![step("listing", "send", "the listing")]);
    // Act
    let applied = apply(
        &play,
        PACKAGE,
        Some(&local),
        None,
        plan,
        &options(),
        &SequenceRandom::new(),
    );
    // Assert
    let failed = applied.failed.unwrap();
    assert_eq!(
        failed.error,
        "[listing] the listing now drops images on Play \u{2014} run droidless store push, which asks first"
    );
    assert!(applied.done.is_empty());
    assert!(!applied.committed);
    let calls = sent(&transport);
    assert!(
        calls
            .iter()
            .all(|call| !call.starts_with("DELETE ") || call == &format!("DELETE {EDIT}")),
        "{calls:?}"
    );
    assert!(
        calls
            .iter()
            .all(|call| !call.contains("upload") && !call.contains("commit"))
    );
}

#[test]
fn apply_sends_the_data_safety_form_and_writes_its_lock_when_the_step_is_listed() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    transport.then_json(200, json!({}));
    let (dir, local) = tree(&[("data-safety.csv", b"a,b\n")]);
    let plan = plan_of(vec![step("data-safety", "send", "data safety")]);
    // Act
    let applied = apply(
        &play,
        PACKAGE,
        Some(&local),
        None,
        plan,
        &options(),
        &SequenceRandom::new(),
    );
    // Assert
    assert!(applied.failed.is_none(), "{:?}", applied.failed);
    assert_eq!(applied.done.len(), 1);
    assert!(dir.path().join("play/data-safety.lock").exists());
}

#[test]
fn apply_fails_the_track_when_its_form_factor_cannot_be_created() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let plan = plan_of(vec![step("testing", "create", "tv:alpha")]);
    // Act
    let applied = apply(
        &play,
        PACKAGE,
        None,
        None,
        plan,
        &options(),
        &SequenceRandom::new(),
    );
    // Assert
    let failed = applied.failed.unwrap();
    assert!(failed.error.starts_with("[usage]"), "{}", failed.error);
    assert!(sent(&transport).is_empty());
}

#[test]
fn apply_fails_the_step_with_a_fix_when_its_area_is_unknown() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let (_dir, local) = tree(&[]);
    let plan = plan_of(vec![step("billing", "send", "invoice")]);
    // Act
    let applied = apply(
        &play,
        PACKAGE,
        Some(&local),
        None,
        plan,
        &options(),
        &SequenceRandom::new(),
    );
    // Assert
    let failed = applied.failed.unwrap();
    assert_eq!(
        failed.error,
        "[run] provision apply has no way to do a billing step — report this as a bug"
    );
    assert!(sent(&transport).is_empty());
}

#[test]
fn work_is_an_error_with_a_fix_when_a_testing_step_names_no_group_and_track() {
    // Arrange
    let broken = step("testing", "add", "just-a-name");
    // Act
    let Err(error) = work(&broken) else {
        panic!("a step without a group and track gave work");
    };
    // Assert
    assert_eq!(
        error.to_string(),
        "[run] the testing step \"just-a-name\" names no group and track — report this as a bug"
    );
}

#[test]
fn apply_leaves_a_web_step_to_the_console_when_it_sends() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let (_dir, local) = tree(&[]);
    let web = Step {
        web: true,
        ..step("declarations", "send", "app content declarations")
    };
    let plan = plan_of(vec![web.clone()]);
    // Act
    let applied = apply(
        &play,
        PACKAGE,
        Some(&local),
        None,
        plan,
        &options(),
        &SequenceRandom::new(),
    );
    // Assert
    assert!(applied.failed.is_none(), "{:?}", applied.failed);
    assert!(applied.done.is_empty());
    assert_eq!(applied.left, [web]);
    assert!(sent(&transport).is_empty());
}
