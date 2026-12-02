use droidless_core::Stage;
use droidless_http::{Body, Request};
use serde_json::{Value, json};

use super::*;
use crate::fixture::{line, rig};

const SERVICE: &str =
    "https://serviceusage.googleapis.com/v1/projects/p1/services/pubsub.googleapis.com";
const TOPIC: &str = "https://pubsub.googleapis.com/v1/projects/p1/topics/play-notifications";
const VERSION_3: &str = "options.requestedPolicyVersion=3";

fn request() -> Notifications {
    Notifications {
        project: String::from("p1"),
        topic: String::from("play-notifications"),
    }
}

fn enabled() -> Value {
    json!({"name": "projects/123/services/pubsub.googleapis.com", "state": "ENABLED"})
}

fn granted() -> Value {
    json!({
        "bindings": [{"role": PUBLISHER_ROLE, "members": [PLAY_NOTIFIER]}],
        "etag": "BwX",
    })
}

fn actions(steps: &[Step]) -> Vec<&'static str> {
    steps.iter().map(|step| step.action).collect()
}

fn lines(sent: &[Request]) -> Vec<String> {
    sent.iter().map(line).collect()
}

fn json_body(request: &Request) -> Value {
    match &request.body {
        Body::Json(value) => value.clone(),
        other => panic!("not a JSON body: {other:?}"),
    }
}

#[test]
fn topic_name_is_the_full_resource_name_when_asked() {
    // Arrange
    let request = request();
    // Act
    let name = request.topic_name();
    // Assert
    assert_eq!(name, "projects/p1/topics/play-notifications");
}

#[test]
fn notifications_plan_finds_nothing_to_do_when_the_topic_and_grant_exist() {
    // Arrange
    let rig = rig();
    rig.transport.then_json(200, enabled());
    rig.transport.then_json(
        200,
        json!({"name": "projects/p1/topics/play-notifications"}),
    );
    rig.transport.then_json(200, granted());
    // Act
    let steps = rig.cloud.notifications_plan(&request()).unwrap();
    // Assert
    assert_eq!(
        lines(&rig.transport.sent()),
        [
            format!("GET {SERVICE}"),
            format!("GET {TOPIC}"),
            format!("GET {TOPIC}:getIamPolicy?{VERSION_3}"),
        ]
    );
    assert_eq!(actions(&steps), ["none", "none", "none"]);
    assert!(
        steps
            .iter()
            .all(|step| step.area == "notifications" && step.checked)
    );
}

#[test]
fn notifications_plan_cannot_read_the_topic_when_pubsub_is_off() {
    // Arrange
    let rig = rig();
    rig.transport.then_json(
        200,
        json!({"name": "projects/123/services/pubsub.googleapis.com", "state": "DISABLED"}),
    );
    // Act
    let steps = rig.cloud.notifications_plan(&request()).unwrap();
    // Assert
    assert_eq!(lines(&rig.transport.sent()), [format!("GET {SERVICE}")]);
    assert_eq!(actions(&steps), ["enable", "create", "grant"]);
    let checked: Vec<bool> = steps.iter().map(|step| step.checked).collect();
    assert_eq!(checked, [true, false, false]);
}

#[test]
fn notifications_plan_grants_without_reading_the_policy_when_the_topic_is_missing() {
    // Arrange
    let rig = rig();
    rig.transport.then_json(200, enabled());
    rig.transport
        .then_json(404, json!({"error": {"status": "NOT_FOUND"}}));
    // Act
    let steps = rig.cloud.notifications_plan(&request()).unwrap();
    // Assert
    assert_eq!(rig.transport.sent().len(), 2);
    assert_eq!(actions(&steps), ["none", "create", "grant"]);
    assert!(!steps[2].checked);
}

#[test]
fn notifications_apply_creates_the_topic_and_grants_play_when_both_are_missing() {
    // Arrange
    let rig = rig();
    rig.transport.then_json(200, enabled());
    rig.transport.then_json(
        200,
        json!({"name": "projects/p1/topics/play-notifications"}),
    );
    rig.transport.then_json(200, json!({"etag": "BwX"}));
    rig.transport.then_json(200, granted());
    // Act
    let steps = rig.cloud.notifications_apply(&request()).unwrap();
    // Assert
    let sent = rig.transport.sent();
    assert_eq!(
        lines(&sent),
        [
            format!("GET {SERVICE}"),
            format!("PUT {TOPIC}"),
            format!("GET {TOPIC}:getIamPolicy?{VERSION_3}"),
            format!("POST {TOPIC}:setIamPolicy"),
        ]
    );
    assert_eq!(json_body(&sent[1]), json!({}));
    assert_eq!(
        json_body(&sent[3]),
        json!({"policy": {"bindings": [{"role": "roles/pubsub.publisher", "members": ["serviceAccount:google-play-developer-notifications@system.gserviceaccount.com"]}], "etag": "BwX"}})
    );
    assert_eq!(actions(&steps), ["none", "create", "grant"]);
}

#[test]
fn notifications_apply_adds_the_member_to_an_existing_publisher_binding_when_one_exists() {
    // Arrange
    let rig = rig();
    rig.transport.then_json(200, enabled());
    rig.transport
        .then_json(409, json!({"error": {"status": "ALREADY_EXISTS"}}));
    rig.transport.then_json(
        200,
        json!({
            "version": 1,
            "bindings": [
                {"role": "roles/pubsub.viewer", "members": ["user:b@example.com"]},
                {"role": PUBLISHER_ROLE, "members": ["user:a@example.com"]},
            ],
            "etag": "BwY",
        }),
    );
    rig.transport.then_json(200, json!({}));
    // Act
    let steps = rig.cloud.notifications_apply(&request()).unwrap();
    // Assert
    let sent = rig.transport.sent();
    assert_eq!(sent.len(), 4);
    assert_eq!(
        json_body(&sent[3]),
        json!({"policy": {
            "version": 1,
            "bindings": [
                {"role": "roles/pubsub.viewer", "members": ["user:b@example.com"]},
                {"role": PUBLISHER_ROLE, "members": ["user:a@example.com", PLAY_NOTIFIER]},
            ],
            "etag": "BwY",
        }})
    );
    assert_eq!(actions(&steps), ["none", "none", "grant"]);
}

#[test]
fn notifications_apply_accepts_a_topic_that_exists_when_put_answers_409() {
    // Arrange
    let rig = rig();
    rig.transport.then_json(200, enabled());
    rig.transport
        .then_json(409, json!({"error": {"status": "ALREADY_EXISTS"}}));
    rig.transport.then_json(200, granted());
    // Act
    let steps = rig.cloud.notifications_apply(&request()).unwrap();
    // Assert
    assert_eq!(
        lines(&rig.transport.sent()),
        [
            format!("GET {SERVICE}"),
            format!("PUT {TOPIC}"),
            format!("GET {TOPIC}:getIamPolicy?{VERSION_3}"),
        ]
    );
    assert_eq!(actions(&steps), ["none", "none", "none"]);
}

#[test]
fn notifications_apply_enables_pubsub_and_waits_when_the_api_is_off() {
    // Arrange
    let rig = rig();
    rig.transport.then_json(
        200,
        json!({"name": "projects/123/services/pubsub.googleapis.com", "state": "DISABLED"}),
    );
    rig.transport
        .then_json(200, json!({"name": "operations/op1", "done": false}));
    rig.transport
        .then_json(200, json!({"name": "operations/op1", "done": true}));
    rig.transport.then_json(200, json!({}));
    rig.transport.then_json(200, granted());
    // Act
    let steps = rig.cloud.notifications_apply(&request()).unwrap();
    // Assert
    let sent = rig.transport.sent();
    assert_eq!(
        lines(&sent)[..3],
        [
            format!("GET {SERVICE}"),
            format!("POST {SERVICE}:enable"),
            String::from("GET https://serviceusage.googleapis.com/v1/operations/op1"),
        ]
    );
    assert_eq!(actions(&steps), ["enable", "create", "none"]);
}

#[test]
fn notifications_apply_is_an_account_error_when_the_policy_changed_meanwhile() {
    // Arrange
    let rig = rig();
    rig.transport.then_json(200, enabled());
    rig.transport
        .then_json(409, json!({"error": {"status": "ALREADY_EXISTS"}}));
    rig.transport.then_json(200, json!({"etag": "BwX"}));
    rig.transport
        .then_json(409, json!({"error": {"status": "ABORTED"}}));
    // Act
    let error = rig.cloud.notifications_apply(&request()).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Account);
    assert_eq!(
        error.to_string(),
        "[account] the topic's policy changed while droidless edited it — run droidless \
         notifications setup again"
    );
    assert_eq!(rig.transport.sent().len(), 4);
}

#[test]
fn check_is_a_usage_error_when_the_topic_breaks_pubsub_rules() {
    // Arrange
    let refused =
        ["googley", "1abc", "ab", "a b c", "a/b/c", &"a".repeat(256)].map(|topic| Notifications {
            project: String::from("p1"),
            topic: topic.to_string(),
        });
    let accepted = Notifications {
        project: String::from("p1"),
        topic: format!("A{}", "b._~+%-".repeat(36)),
    };
    // Act
    let errors: Vec<_> = refused.iter().map(Notifications::check).collect();
    // Assert
    assert!(accepted.check().is_ok());
    for error in errors {
        let error = error.unwrap_err();
        assert_eq!(error.exit_code(), 64);
        assert!(
            error.to_string().contains(
                "is not a Pub/Sub topic name — start with a letter, 3 to 255 characters, not goog"
            ),
            "{error}"
        );
    }
}

#[test]
fn notifications_plan_sends_nothing_when_the_project_is_not_an_id() {
    // Arrange
    let rig = rig();
    let request = Notifications {
        project: String::from("P1/x"),
        topic: String::from("play-notifications"),
    };
    // Act
    let error = rig.cloud.notifications_plan(&request).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 64);
    assert!(rig.transport.sent().is_empty());
}

#[test]
fn notifications_by_hand_gives_the_gcloud_commands_when_asked() {
    // Arrange
    let request = request();
    // Act
    let steps = notifications_by_hand(&request);
    // Assert
    let details: Vec<&str> = steps.iter().map(|step| step.details.as_str()).collect();
    assert_eq!(
        details,
        [
            "gcloud services enable pubsub.googleapis.com --project p1",
            "gcloud pubsub topics create play-notifications --project p1",
            "gcloud pubsub topics add-iam-policy-binding play-notifications --project p1 \
             --member serviceAccount:google-play-developer-notifications@system.gserviceaccount.com \
             --role roles/pubsub.publisher",
        ]
    );
    assert!(
        steps
            .iter()
            .all(|step| step.action == "manual" && step.area == "notifications" && !step.checked)
    );
}

#[test]
fn notifications_apply_adds_a_publisher_binding_when_only_other_roles_are_bound() {
    // Arrange
    let rig = rig();
    rig.transport.then_json(200, enabled());
    rig.transport
        .then_json(409, json!({"error": {"status": "ALREADY_EXISTS"}}));
    rig.transport.then_json(
        200,
        json!({
            "version": 3,
            "bindings": [
                {"role": "roles/pubsub.viewer", "members": ["user:b@example.com"]},
                {"role": PUBLISHER_ROLE, "members": [PLAY_NOTIFIER], "condition": {"title": "t"}},
            ],
            "etag": "BwZ",
        }),
    );
    rig.transport.then_json(200, json!({}));
    // Act
    let steps = rig.cloud.notifications_apply(&request()).unwrap();
    // Assert
    let sent = rig.transport.sent();
    assert_eq!(json_body(&sent[3])["policy"]["version"], 3);
    assert_eq!(
        json_body(&sent[3])["policy"]["bindings"],
        json!([
            {"role": "roles/pubsub.viewer", "members": ["user:b@example.com"]},
            {"role": PUBLISHER_ROLE, "members": [PLAY_NOTIFIER], "condition": {"title": "t"}},
            {"role": PUBLISHER_ROLE, "members": [PLAY_NOTIFIER]},
        ])
    );
    assert_eq!(actions(&steps), ["none", "none", "grant"]);
}

#[test]
fn notifications_apply_encodes_the_topic_in_the_path_when_it_holds_a_percent() {
    // Arrange
    let rig = rig();
    let request = Notifications {
        project: String::from("p1"),
        topic: String::from("a%41b+c"),
    };
    rig.transport.then_json(200, enabled());
    rig.transport.then_json(200, json!({}));
    rig.transport.then_json(200, granted());
    // Act
    let steps = rig.cloud.notifications_apply(&request).unwrap();
    // Assert
    let topic = "https://pubsub.googleapis.com/v1/projects/p1/topics/a%2541b%2Bc";
    assert_eq!(
        lines(&rig.transport.sent()),
        [
            format!("GET {SERVICE}"),
            format!("PUT {topic}"),
            format!("GET {topic}:getIamPolicy?{VERSION_3}"),
        ]
    );
    assert_eq!(request.topic_name(), "projects/p1/topics/a%41b+c");
    assert_eq!(steps[1].subject, "topic projects/p1/topics/a%41b+c");
}

#[test]
fn notifications_apply_sends_no_policy_when_the_policy_read_has_no_etag() {
    // Arrange
    let rig = rig();
    rig.transport.then_json(200, enabled());
    rig.transport
        .then_json(409, json!({"error": {"status": "ALREADY_EXISTS"}}));
    rig.transport.then_json(
        200,
        json!({"bindings": [{"role": "roles/pubsub.viewer", "members": ["user:b@example.com"]}]}),
    );
    // Act
    let error = rig.cloud.notifications_apply(&request()).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Account);
    assert!(
        error.to_string().starts_with(
            "[account] Google's answer for the topic's policy is not one droidless can edit — "
        ),
        "{error}"
    );
    assert_eq!(rig.transport.sent().len(), 3);
}

#[test]
fn notifications_apply_sends_no_policy_when_the_policy_read_is_not_an_object() {
    // Arrange
    let rig = rig();
    rig.transport.then_json(200, enabled());
    rig.transport
        .then_json(409, json!({"error": {"status": "ALREADY_EXISTS"}}));
    rig.transport.then_json(200, json!(["etag", "BwX"]));
    // Act
    let error = rig.cloud.notifications_apply(&request()).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(rig.transport.sent().len(), 3);
}

#[test]
fn notifications_apply_waits_for_iam_when_the_new_topic_is_not_seen_at_once() {
    // Arrange
    let rig = rig();
    rig.transport.then_json(200, enabled());
    rig.transport.then_json(200, json!({}));
    rig.transport
        .then_json(404, json!({"error": {"status": "NOT_FOUND"}}));
    rig.transport.then_json(200, json!({"etag": "BwX"}));
    rig.transport.then_json(200, json!({}));
    // Act
    let steps = rig.cloud.notifications_apply(&request()).unwrap();
    // Assert
    let lines = lines(&rig.transport.sent());
    assert_eq!(
        lines[2..],
        [
            format!("GET {TOPIC}:getIamPolicy?{VERSION_3}"),
            format!("GET {TOPIC}:getIamPolicy?{VERSION_3}"),
            format!("POST {TOPIC}:setIamPolicy"),
        ]
    );
    assert_eq!(rig.sleeper.slept(), [std::time::Duration::from_secs(2)]);
    assert_eq!(actions(&steps), ["none", "create", "grant"]);
}
