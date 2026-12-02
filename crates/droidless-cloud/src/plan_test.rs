use droidless_core::Stage;
use droidless_http::Method;

use super::*;
use crate::fixture::{EMAIL, PROJECT, bootstrap, line, rig};
use crate::{APIS, Wanted};

fn actions(plan: &Plan) -> Vec<&'static str> {
    plan.steps.iter().map(|step| step.action).collect()
}

fn enabled(apis: &[&str]) -> serde_json::Value {
    let services: Vec<_> = apis
        .iter()
        .map(|api| {
            serde_json::json!({"name": format!("projects/123/services/{api}"), "state": "ENABLED"})
        })
        .collect();
    serde_json::json!({ "services": services })
}

#[test]
fn plan_changes_nothing_and_lists_what_is_missing_when_the_project_is_new() {
    // Arrange
    let rig = rig();
    rig.transport.then_json(
        404,
        serde_json::json!({"error": {"status": "NOT_FOUND", "message": "gone"}}),
    );
    // Act
    let plan = rig.cloud.plan(&bootstrap(Wanted::Key)).unwrap();
    // Assert
    assert_eq!(
        actions(&plan),
        ["create", "enable", "create", "create", "manual"]
    );
    let sent = rig.transport.sent();
    assert!(sent.iter().all(|request| request.method == Method::Get));
    assert_eq!(
        line(&sent[0]),
        format!("GET https://cloudresourcemanager.googleapis.com/v3/projects/{PROJECT}")
    );
    assert_eq!(sent.len(), 1);
    assert_eq!(plan.service_account, EMAIL);
    assert_eq!(plan.project, PROJECT);
    assert_eq!(plan.developer, "5555555555");
    let subjects: Vec<&str> = plan
        .steps
        .iter()
        .map(|step| step.subject.as_str())
        .collect();
    assert_eq!(subjects[0], format!("project {PROJECT}"));
    assert_eq!(subjects[1], "apis");
    assert_eq!(subjects[2], format!("service account {EMAIL}"));
    assert_eq!(subjects[3], "key");
    assert_eq!(plan.steps[1].details, APIS.join(", "));
}

#[test]
fn plan_is_all_none_but_the_key_and_the_invitation_when_everything_exists() {
    // Arrange
    let rig = rig();
    rig.transport
        .then_json(200, serde_json::json!({"name": "projects/123"}));
    rig.transport.then_json(200, enabled(APIS));
    rig.transport
        .then_json(200, serde_json::json!({"email": EMAIL}));
    // Act
    let plan = rig.cloud.plan(&bootstrap(Wanted::Key)).unwrap();
    // Assert
    assert_eq!(actions(&plan), ["none", "none", "none", "create", "manual"]);
    assert!(plan.steps[..3].iter().all(|step| step.checked));
    let sent = rig.transport.sent();
    assert_eq!(sent.len(), 3);
    let names: Vec<String> = APIS
        .iter()
        .map(|api| format!("names=projects/{PROJECT}/services/{api}"))
        .collect();
    assert_eq!(
        line(&sent[1]),
        format!(
            "GET https://serviceusage.googleapis.com/v1/projects/{PROJECT}/services:batchGet?{}",
            names.join("&")
        )
    );
    assert_eq!(
        line(&sent[2]),
        format!("GET https://iam.googleapis.com/v1/projects/{PROJECT}/serviceAccounts/{EMAIL}")
    );
}

#[test]
fn plan_names_only_the_apis_that_are_not_enabled_and_skips_the_account_read_when_iam_is_one() {
    // Arrange
    let rig = rig();
    rig.transport.then_json(200, serde_json::json!({}));
    let have: Vec<&str> = APIS
        .iter()
        .copied()
        .filter(|api| *api != "iam.googleapis.com" && *api != "sts.googleapis.com")
        .collect();
    rig.transport.then_json(200, enabled(&have));
    // Act
    let plan = rig.cloud.plan(&bootstrap(Wanted::Nothing)).unwrap();
    // Assert
    assert_eq!(actions(&plan), ["none", "enable", "create", "manual"]);
    assert_eq!(
        plan.steps[1].details,
        "iam.googleapis.com, sts.googleapis.com"
    );
    assert_eq!(rig.transport.sent().len(), 2);
}

#[test]
fn plan_fails_with_the_account_stage_when_google_refuses_a_read() {
    // Arrange
    let rig = rig();
    rig.transport.then_json(
        500,
        serde_json::json!({"error": {"status": "INTERNAL", "message": "no"}}),
    );
    // Act
    let error = rig.cloud.plan(&bootstrap(Wanted::Key)).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(error.stage(), Stage::Account);
}

#[test]
fn plan_refuses_an_account_id_google_would_refuse_when_it_is_too_short() {
    // Arrange
    let rig = rig();
    let mut request = bootstrap(Wanted::Key);
    request.account_id = String::from("abc");
    // Act
    let error = rig.cloud.plan(&request).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Usage);
    assert!(rig.transport.sent().is_empty());
}

#[test]
fn plan_refuses_a_project_id_that_would_change_the_request_when_it_holds_a_slash() {
    // Arrange
    let rig = rig();
    let mut request = bootstrap(Wanted::Key);
    request.project = String::from("a/../b");
    // Act
    let error = rig.cloud.plan(&request).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Usage);
    assert!(rig.transport.sent().is_empty());
}

#[test]
fn plan_refusal_has_one_dash_when_the_project_id_holds_one() {
    // Arrange
    let rig = rig();
    let mut request = bootstrap(Wanted::Key);
    request.project = String::from("a — b");
    // Act
    let error = rig.cloud.plan(&request).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[usage] a; b is not a Cloud project ID — use lower-case letters, digits and hyphens"
    );
    assert_eq!(error.to_string().matches(" — ").count(), 1);
}

#[test]
fn check_email_quotes_the_address_when_it_is_not_the_project_s() {
    // Arrange
    let email = "x — y@other.iam.gserviceaccount.com";
    // Act
    let error = check_email("proj", email).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[usage] x; y@other.iam.gserviceaccount.com is not a service account of project proj — \
         use <account>@<project>.iam.gserviceaccount.com"
    );
}

#[test]
fn check_key_id_quotes_the_id_when_it_is_not_hexadecimal() {
    // Arrange
    let key_id = "zz — 1";
    // Act
    let error = check_key_id(key_id).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[usage] zz; 1 is not a key ID — use the key's ID as Google shows it: hexadecimal digits"
    );
}

#[test]
fn check_account_id_quotes_the_id_when_it_is_too_short() {
    // Arrange
    let account_id = "a — b";
    // Act
    let error = check_account_id(account_id).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[usage] a; b is not a service account ID — use 6 to 30 lower-case letters, digits and \
         hyphens"
    );
}

#[test]
fn plan_creates_the_project_and_skips_the_other_reads_when_google_answers_403_for_it() {
    // Arrange
    let rig = rig();
    rig.transport.then_json(
        403,
        serde_json::json!({"error": {"status": "PERMISSION_DENIED", "message": "or it may not exist"}}),
    );
    // Act
    let plan = rig.cloud.plan(&bootstrap(Wanted::Key)).unwrap();
    // Assert
    assert_eq!(
        actions(&plan),
        ["create", "enable", "create", "create", "manual"]
    );
    assert_eq!(rig.transport.sent().len(), 1);
}
