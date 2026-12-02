use droidless_http::Body;
use serde_json::{Value, json};

use crate::home::{Home, Ran};

const APP: &str = "com.example.app";
const SUBSCRIPTIONS: &str = "/androidpublisher/v3/applications/com.example.app/subscriptions";
const FILE: &[u8] =
    b"regionsVersion: \"2022/02\"\nbasePlans:\n  - basePlanId: monthly\n    state: ACTIVE\n";

fn run(home: &Home, args: &[&str]) -> Ran {
    let mut argv = vec!["--app", APP];
    argv.extend_from_slice(args);
    home.run(&argv, false)
}

/// The JSON body of the last request sent.
fn last_body(home: &Home) -> Value {
    match home
        .transport
        .sent()
        .last()
        .map(|request| request.body.clone())
    {
        Some(Body::Json(value)) => value,
        other => panic!("not a JSON body: {other:?}"),
    }
}

fn pro() -> Value {
    json!({
        "packageName": APP,
        "productId": "pro",
        "listings": [{"languageCode": "en-US", "title": "Pro"}],
        "basePlans": [
            {"basePlanId": "monthly", "state": "ACTIVE"},
            {"basePlanId": "yearly", "state": "DRAFT"},
        ],
    })
}

/// A home with a project whose `play/subscriptions/pro.yml` is `file`, and the answer of a base
/// plan change.
fn with_file(file: &[u8]) -> (Home, String) {
    let home = Home::new(&[]).with_play();
    let project = home.project(&[("play/subscriptions/pro.yml", file)]);
    home.answer(200, pro());
    (home, project.display().to_string())
}

#[test]
fn subscriptions_list_prints_ids_and_base_plan_states_when_play_has_one() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"subscriptions": [pro()]}));
    // Act
    let ran = run(&home, &["subscriptions", "list"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "pro  Pro  monthly: ACTIVE, yearly: DRAFT\n");
    assert_eq!(home.calls(), [format!("GET {SUBSCRIPTIONS}?pageSize=1000")]);
}

#[test]
fn subscriptions_list_holds_google_json_under_subscriptions_when_in_json_mode() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"subscriptions": [pro()]}));
    // Act
    let ran = run(&home, &["subscriptions", "list", "--json"]);
    // Assert
    assert_eq!(
        ran.json(),
        json!({"packageName": APP, "subscriptions": [pro()]})
    );
}

#[test]
fn subscriptions_show_holds_google_json_under_subscription_when_in_json_mode() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, pro());
    // Act
    let ran = run(&home, &["subscriptions", "show", "pro", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json(),
        json!({"packageName": APP, "subscription": pro()})
    );
    assert_eq!(home.calls(), [format!("GET {SUBSCRIPTIONS}/pro")]);
}

#[test]
fn subscriptions_show_is_exit_64_when_the_id_has_a_capital() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["subscriptions", "show", "Pro"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert_eq!(
        ran.messages.trim_end(),
        "[usage] Pro is not a subscription ID: lower-case letters, digits, . and _, at most 40 \
         — pass the ID that droidless subscriptions list prints"
    );
    assert_eq!(ran.messages.matches(" — ").count(), 1, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn subscriptions_commands_are_exit_64_when_an_id_is_not_one() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let long = "a".repeat(41);
    let attempts: [&[&str]; 3] = [
        &["subscriptions", "show", &long],
        &["subscriptions", "activate", "pro", "--base-plan", "Monthly"],
        &["subscriptions", "delete", "a/b"],
    ];
    // Act
    let codes: Vec<u8> = attempts.iter().map(|args| run(&home, args).code).collect();
    // Assert
    assert_eq!(codes, [64, 64, 64]);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn subscriptions_activate_posts_the_base_plan_when_named() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, pro());
    // Act
    let ran = run(
        &home,
        &[
            "subscriptions",
            "activate",
            "pro",
            "--base-plan",
            "yearly",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!(
            "POST {SUBSCRIPTIONS}/pro/basePlans/yearly:activate"
        )]
    );
    assert_eq!(
        last_body(&home),
        json!({"packageName": APP, "productId": "pro", "basePlanId": "yearly"})
    );
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP,
            "subject": "base plan yearly of pro",
            "action": "activate",
            "changed": true,
            "dryRun": false,
        })
    );
}

#[test]
fn subscriptions_deactivate_asks_then_posts_when_answered_yes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, pro());
    // Act
    let ran = home.run_typing(
        &[
            "--app",
            APP,
            "subscriptions",
            "deactivate",
            "pro",
            "--base-plan",
            "monthly",
        ],
        true,
        "y\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("Deactivate base plan monthly of pro? New subscribers then cannot buy it."),
        "{}",
        ran.messages
    );
    assert_eq!(
        home.calls(),
        [format!(
            "POST {SUBSCRIPTIONS}/pro/basePlans/monthly:deactivate"
        )]
    );
    assert_eq!(
        last_body(&home),
        json!({"packageName": APP, "productId": "pro", "basePlanId": "monthly"})
    );
    assert_eq!(ran.out, "Deactivated base plan monthly of pro.\n");
}

#[test]
fn subscriptions_deactivate_is_exit_23_when_no_input_and_no_yes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = home.run(
        &[
            "--app",
            APP,
            "--no-input",
            "subscriptions",
            "deactivate",
            "pro",
            "--base-plan",
            "monthly",
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(ran.refused_to_ask(), "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn subscriptions_deactivate_sends_nothing_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(
        &home,
        &[
            "subscriptions",
            "deactivate",
            "pro",
            "--base-plan",
            "monthly",
            "--dry-run",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "Would deactivate base plan monthly of pro.\n");
    assert!(home.transport.sent().is_empty());
}

#[test]
fn subscriptions_deactivate_says_the_file_disagrees_when_play_dir_has_it() {
    // Arrange
    let (home, project) = with_file(FILE);
    // Act
    let ran = run(
        &home,
        &[
            "--yes",
            "--project",
            &project,
            "subscriptions",
            "deactivate",
            "pro",
            "--base-plan",
            "monthly",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "play/subscriptions/pro.yml still says ACTIVE; the next store push sets it back"
        ),
        "{}",
        ran.messages
    );
}

#[test]
fn subscriptions_deactivate_adds_no_line_when_there_is_no_play_dir() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, pro());
    // Act
    let ran = run(
        &home,
        &[
            "--yes",
            "subscriptions",
            "deactivate",
            "pro",
            "--base-plan",
            "monthly",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!ran.messages.contains("still says"), "{}", ran.messages);
    assert!(!ran.messages.contains("play/"), "{}", ran.messages);
}

#[test]
fn subscriptions_deactivate_adds_no_line_when_the_play_dir_cannot_be_read() {
    // Arrange
    let (home, project) = with_file(b"basePlans: [unclosed\n");
    // Act
    let ran = run(
        &home,
        &[
            "--yes",
            "--project",
            &project,
            "subscriptions",
            "deactivate",
            "pro",
            "--base-plan",
            "monthly",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!ran.messages.contains("still says"), "{}", ran.messages);
    assert!(!ran.messages.contains("[config]"), "{}", ran.messages);
}

#[test]
fn subscriptions_deactivate_adds_no_line_when_the_file_does_not_list_the_base_plan() {
    // Arrange
    let (home, project) = with_file(
        b"regionsVersion: \"2022/02\"\nbasePlans:\n  - basePlanId: yearly\n    state: ACTIVE\n",
    );
    // Act
    let ran = run(
        &home,
        &[
            "--yes",
            "--project",
            &project,
            "subscriptions",
            "deactivate",
            "pro",
            "--base-plan",
            "monthly",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!ran.messages.contains("still says"), "{}", ran.messages);
}

#[test]
fn subscriptions_delete_asks_then_deletes_when_answered_yes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.empty(200);
    // Act
    let ran = home.run_typing(
        &["--app", APP, "subscriptions", "delete", "pro"],
        true,
        "y\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "Delete subscription pro? Google allows it only if no base plan was ever published, and it cannot be undone."
        ),
        "{}",
        ran.messages
    );
    assert_eq!(home.calls(), [format!("DELETE {SUBSCRIPTIONS}/pro")]);
    assert_eq!(ran.out, "Deleted subscription pro.\n");
}

#[test]
fn subscriptions_delete_sends_nothing_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(
        &home,
        &["subscriptions", "delete", "pro", "--dry-run", "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["dryRun"], json!(true));
    assert_eq!(ran.json()["changed"], json!(false));
    assert!(home.transport.sent().is_empty());
}

#[test]
fn subscriptions_delete_is_exit_20_when_google_refuses_a_published_one() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        400,
        json!({"error": {"code": 400, "message": "has published base plans", "status": "FAILED_PRECONDITION"}}),
    );
    // Act
    let ran = run(&home, &["--yes", "subscriptions", "delete", "pro"]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages.contains("has published base plans"),
        "{}",
        ran.messages
    );
}
