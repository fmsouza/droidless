use serde_json::{Value, json};

use crate::home::{Home, Ran};

const TOPIC: &str = "/v1/projects/p1/topics/play-notifications";
const SERVICE: &str = "/v1/projects/p1/services/pubsub.googleapis.com";
const PLAY: &str = "serviceAccount:google-play-developer-notifications@system.gserviceaccount.com";

/// A home with a Cloud login.
fn with_login() -> Home {
    Home::new(&[]).with_env("DROIDLESS_GCLOUD_ACCESS_TOKEN", "tok")
}

fn setup(home: &Home, extra: &[&str]) -> Ran {
    let mut args = vec![
        "--developer",
        "123",
        "notifications",
        "setup",
        "--cloud-project",
        "p1",
    ];
    args.extend_from_slice(extra);
    home.run(&args, false)
}

fn enabled() -> Value {
    json!({"name": "projects/42/services/pubsub.googleapis.com", "state": "ENABLED"})
}

fn actions(json: &Value) -> Vec<&str> {
    json["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["action"].as_str().unwrap())
        .collect()
}

#[test]
fn notifications_setup_prints_the_steps_by_hand_when_there_is_no_cloud_login() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let ran = setup(&home, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    let details: Vec<&str> = json["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["details"].as_str().unwrap())
        .collect();
    assert!(
        details.contains(&"gcloud pubsub topics create play-notifications --project p1"),
        "{details:?}"
    );
    assert_eq!(json["project"], "p1");
    assert_eq!(json["topic"], "projects/p1/topics/play-notifications");
    assert_eq!(json["dryRun"], false);
    let left = json["left"].as_array().unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(
        left[0]["verify"],
        "Play Console shows the topic and Send Test Message succeeds"
    );
    assert_eq!(
        left[0]["console"],
        "https://play.google.com/console/u/0/developers/123/app-list"
    );
    assert!(left[0]["steps"].as_array().unwrap().iter().any(|step| {
        step.as_str()
            .unwrap()
            .contains("projects/p1/topics/play-notifications")
    }));
    assert!(home.transport.sent().is_empty());
}

#[test]
fn notifications_setup_says_how_to_log_in_when_there_is_no_cloud_login() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let ran = setup(&home, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out.contains(
            "gcloud pubsub topics add-iam-policy-binding play-notifications --project p1"
        ),
        "{}",
        ran.out
    );
    assert!(
        ran.out.contains("DROIDLESS_GCLOUD_ACCESS_TOKEN"),
        "{}",
        ran.out
    );
    assert!(ran.out.contains("Send Test Message"), "{}", ran.out);
}

#[test]
fn notifications_setup_dry_run_sends_no_change_when_a_login_exists() {
    // Arrange
    let home = with_login();
    home.answer(200, enabled());
    home.answer(
        200,
        json!({"name": "projects/p1/topics/play-notifications"}),
    );
    home.answer(200, json!({"etag": "BwX"}));
    // Act
    let ran = setup(&home, &["--json", "--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("GET {SERVICE}"),
            format!("GET {TOPIC}"),
            format!("GET {TOPIC}:getIamPolicy?options.requestedPolicyVersion=3"),
        ]
    );
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(actions(&json), ["none", "none", "grant"]);
    assert_eq!(json["left"].as_array().unwrap().len(), 1);
}

#[test]
fn notifications_setup_creates_the_topic_and_grants_play_when_a_login_exists() {
    // Arrange
    let home = with_login();
    home.answer(200, enabled());
    home.answer(
        200,
        json!({"name": "projects/p1/topics/play-notifications"}),
    );
    home.answer(200, json!({"etag": "BwX"}));
    home.answer(200, json!({}));
    // Act
    let ran = setup(&home, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("GET {SERVICE}"),
            format!("PUT {TOPIC}"),
            format!("GET {TOPIC}:getIamPolicy?options.requestedPolicyVersion=3"),
            format!("POST {TOPIC}:setIamPolicy"),
        ]
    );
    assert!(
        ran.out
            .contains("+ create topic projects/p1/topics/play-notifications"),
        "{}",
        ran.out
    );
    assert!(ran.out.contains(PLAY), "{}", ran.out);
    assert!(ran.out.contains("Send Test Message"), "{}", ran.out);
}

#[test]
fn notifications_setup_is_exit_64_when_the_topic_starts_with_goog() {
    // Arrange
    let home = with_login();
    // Act
    let ran = setup(&home, &["--topic", "google-play"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .starts_with("[usage] google-play is not a Pub/Sub topic name — start with a letter"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
    assert!(ran.out.is_empty());
}

#[test]
fn notifications_setup_is_exit_20_when_the_policy_changed_meanwhile() {
    // Arrange
    let home = with_login();
    home.answer(200, enabled());
    home.answer(409, json!({"error": {"status": "ALREADY_EXISTS"}}));
    home.answer(200, json!({"etag": "BwX"}));
    home.answer(409, json!({"error": {"status": "ABORTED"}}));
    // Act
    let ran = setup(&home, &[]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[account] the topic's policy changed while droidless edited it — run droidless \
             notifications setup again"
        ),
        "{}",
        ran.messages
    );
}

#[test]
fn notifications_setup_is_exit_64_when_the_project_is_not_an_id_and_there_is_no_login() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let ran = home.run(
        &["notifications", "setup", "--cloud-project", "p1; rm -rf ~"],
        false,
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(ran.messages.starts_with("[usage] "), "{}", ran.messages);
    assert!(
        ran.messages.contains("is not a Cloud project ID"),
        "{}",
        ran.messages
    );
    assert!(ran.out.is_empty(), "{}", ran.out);
    assert!(home.transport.sent().is_empty());
}
