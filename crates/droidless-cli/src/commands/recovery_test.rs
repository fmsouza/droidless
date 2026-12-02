use droidless_http::Body;
use serde_json::{Value, json};

use crate::home::{Home, Ran};

const APP: &str = "com.example.app";
const RECOVERIES: &str = "/androidpublisher/v3/applications/com.example.app/appRecoveries";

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

fn draft() -> Value {
    json!({"appRecoveryId": "7", "status": "RECOVERY_STATUS_DRAFT", "createTime": "2026-12-01T10:00:00Z"})
}

#[test]
fn recovery_list_sends_the_version_code_when_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"recoveryActions": [draft()]}));
    // Act
    let ran = run(&home, &["recovery", "list", "--version-code", "12"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("GET {RECOVERIES}?versionCode=12")]);
    assert_eq!(ran.out, "7  RECOVERY_STATUS_DRAFT  2026-12-01T10:00:00Z\n");
}

#[test]
fn recovery_list_says_so_when_the_version_has_none() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    // Act
    let ran = run(&home, &["recovery", "list", "--version-code", "12"]);
    // Assert
    assert_eq!(ran.out, "No recovery actions found.\n");
}

#[test]
fn recovery_list_holds_google_json_when_in_json_mode() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"recoveryActions": [draft()]}));
    // Act
    let ran = run(
        &home,
        &["recovery", "list", "--version-code", "12", "--json"],
    );
    // Assert
    assert_eq!(
        ran.json(),
        json!({"packageName": APP, "recoveryActions": [draft()]})
    );
}

#[test]
fn recovery_list_is_exit_64_when_the_version_code_is_not_a_number() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["recovery", "list", "--version-code", "twelve"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[usage] twelve is not a version code — use a whole number such as 12"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn recovery_create_sends_a_version_list_and_regions_when_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, draft());
    // Act
    let ran = run(
        &home,
        &[
            "recovery",
            "create",
            "--versions",
            "10,11",
            "--regions",
            "US,BR",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("POST {RECOVERIES}")]);
    assert_eq!(
        last_body(&home),
        json!({
            "remoteInAppUpdate": {"isRemoteInAppUpdateRequested": true},
            "targeting": {
                "versionList": {"versionCodes": ["10", "11"]},
                "regions": {"regionCode": ["US", "BR"]},
            },
        })
    );
    assert_eq!(
        ran.out,
        "Created recovery action 7 (RECOVERY_STATUS_DRAFT).\n"
    );
}

#[test]
fn recovery_create_sends_a_range_sdks_and_all_users_when_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, draft());
    // Act
    let ran = run(
        &home,
        &[
            "recovery",
            "create",
            "--range",
            "10-14",
            "--sdks",
            "29,30",
            "--all-users",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        last_body(&home),
        json!({
            "remoteInAppUpdate": {"isRemoteInAppUpdateRequested": true},
            "targeting": {
                "versionRange": {"versionCodeStart": "10", "versionCodeEnd": "14"},
                "androidSdks": {"sdkLevels": ["29", "30"]},
                "allUsers": {"isAllUsersRequested": true},
            },
        })
    );
}

#[test]
fn recovery_create_is_exit_64_when_the_range_is_reversed() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["recovery", "create", "--range", "14-10"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[usage] 14-10 is not a range of version codes — write it as 10-14"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn recovery_create_is_exit_64_when_a_region_or_an_sdk_level_does_not_fit() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let region = run(
        &home,
        &["recovery", "create", "--versions", "1", "--regions", "us"],
    );
    let sdk = run(
        &home,
        &["recovery", "create", "--versions", "1", "--sdks", "101"],
    );
    // Assert
    assert_eq!(region.code, 64, "{}", region.messages);
    assert!(region.messages.contains("[usage] us is not a region code"));
    assert_eq!(sdk.code, 64, "{}", sdk.messages);
    assert!(
        sdk.messages
            .contains("[usage] 101 is not an Android API level")
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn recovery_create_is_exit_64_when_both_ways_to_name_versions_are_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(
        &home,
        &["recovery", "create", "--versions", "1", "--range", "1-2"],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn recovery_create_prints_the_body_and_sends_nothing_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(
        &home,
        &[
            "recovery",
            "create",
            "--versions",
            "10",
            "--dry-run",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["changed"], false);
    assert_eq!(
        json["body"]["targeting"]["versionList"]["versionCodes"],
        json!(["10"])
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn recovery_deploy_asks_then_posts_when_answered_yes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    // Act
    let ran = home.run_typing(&["--app", APP, "recovery", "deploy", "7"], true, "y\n");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("Deploy recovery action 7 to the users it targets? It cannot be undone."),
        "{}",
        ran.messages
    );
    assert_eq!(home.calls(), [format!("POST {RECOVERIES}/7:deploy")]);
    assert_eq!(ran.out, "Deployed recovery action 7.\n");
}

#[test]
fn recovery_deploy_sends_nothing_when_the_answer_is_no() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = home.run_typing(&["--app", APP, "recovery", "deploy", "7"], true, "n\n");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.calls().is_empty());
    assert_eq!(ran.out, "Kept recovery action 7.\n");
}

#[test]
fn recovery_cancel_is_exit_23_when_no_input_and_no_yes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = home.run(
        &["--app", APP, "--no-input", "recovery", "cancel", "7"],
        true,
    );
    // Assert
    assert!(ran.refused_to_ask(), "{} {}", ran.code, ran.messages);
    assert!(home.calls().is_empty());
}

#[test]
fn recovery_cancel_posts_when_yes_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    // Act
    let ran = run(&home, &["--yes", "recovery", "cancel", "7"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("POST {RECOVERIES}/7:cancel")]);
    assert_eq!(ran.out, "Canceled recovery action 7.\n");
}

#[test]
fn recovery_deploy_dry_run_sends_nothing_when_asked() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["recovery", "deploy", "7", "--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
    assert_eq!(
        ran.out,
        "Would deploy recovery action 7 (not checked: Play has no read of one action).\n"
    );
}

#[test]
fn recovery_cancel_dry_run_sends_nothing_when_asked() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["recovery", "cancel", "7", "--dry-run", "--json"]);
    // Assert
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["changed"], false);
    assert_eq!(json["action"], "cancel");
    assert!(home.transport.sent().is_empty());
}

#[test]
fn recovery_deploy_is_exit_64_when_the_id_is_not_digits() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["--yes", "recovery", "deploy", "7/../8"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[usage] 7/../8 is not a recovery action ID"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn recovery_create_is_exit_64_when_no_versions_are_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["recovery", "create", "--dry-run"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn recovery_create_json_says_it_changed_something_when_google_made_the_draft() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, draft());
    // Act
    let ran = run(&home, &["recovery", "create", "--versions", "10", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP,
            "action": "create",
            "changed": true,
            "dryRun": false,
            "recoveryAction": draft(),
        })
    );
}
