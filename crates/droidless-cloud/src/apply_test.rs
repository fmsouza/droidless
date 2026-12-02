use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use droidless_core::Stage;
use droidless_http::{Body, Request};

use super::*;
use crate::fixture::{EMAIL, PROJECT, Rig, bootstrap, line, rig};
use crate::{APIS, Step, Wanted};

const KEY_FILE: &str = r#"{"type":"service_account","private_key":"not-a-real-key"}"#;
const TWO_SECONDS: Duration = Duration::from_secs(2);

fn created_key(id: &str) -> serde_json::Value {
    serde_json::json!({
        "name": format!("projects/{PROJECT}/serviceAccounts/{EMAIL}/keys/{id}"),
        "privateKeyData": STANDARD.encode(KEY_FILE),
    })
}

fn enabled() -> serde_json::Value {
    let services: Vec<_> = APIS
        .iter()
        .map(|api| serde_json::json!({"name": format!("projects/1/services/{api}"), "state": "ENABLED"}))
        .collect();
    serde_json::json!({ "services": services })
}

fn denied() -> serde_json::Value {
    serde_json::json!({"error": {"code": 403, "status": "PERMISSION_DENIED", "message": "no"}})
}

/// A plan for a project that does not exist yet.
fn new_project_plan(rig: &Rig, wanted: Wanted) -> (Bootstrap, Plan) {
    rig.transport
        .then_json(404, serde_json::json!({"error": {"status": "NOT_FOUND"}}));
    let request = bootstrap(wanted);
    let plan = rig.cloud.plan(&request).unwrap();
    (request, plan)
}

/// A plan for a project that has everything but the key.
fn existing_plan(rig: &Rig, wanted: Wanted) -> (Bootstrap, Plan) {
    rig.transport.then_json(200, serde_json::json!({}));
    rig.transport.then_json(200, enabled());
    rig.transport.then_json(200, serde_json::json!({}));
    let request = bootstrap(wanted);
    let plan = rig.cloud.plan(&request).unwrap();
    (request, plan)
}

fn json_body(request: &Request) -> serde_json::Value {
    match &request.body {
        Body::Json(value) => value.clone(),
        other => panic!("not a JSON body: {other:?}"),
    }
}

#[test]
fn apply_creates_in_order_and_waits_for_operations_when_the_plan_says_create() {
    // Arrange
    let rig = rig();
    let (request, plan) = new_project_plan(&rig, Wanted::Key);
    rig.transport.then_json(
        200,
        serde_json::json!({"name": "operations/op1", "done": false}),
    );
    rig.transport.then_json(
        200,
        serde_json::json!({"name": "operations/op1", "done": true}),
    );
    rig.transport.then_json(
        200,
        serde_json::json!({"name": "operations/op2", "done": true}),
    );
    rig.transport
        .then_json(200, serde_json::json!({"email": EMAIL}));
    rig.transport.then_json(200, created_key("k1"));
    // Act
    let applied = rig.cloud.apply(&request, &plan).unwrap();
    // Assert
    let sent: Vec<_> = rig.transport.sent().iter().skip(1).cloned().collect();
    let lines: Vec<String> = sent.iter().map(line).collect();
    assert_eq!(
        lines,
        [
            "POST https://cloudresourcemanager.googleapis.com/v3/projects".to_string(),
            "GET https://cloudresourcemanager.googleapis.com/v3/operations/op1".to_string(),
            format!(
                "POST https://serviceusage.googleapis.com/v1/projects/{PROJECT}/services:batchEnable"
            ),
            format!("POST https://iam.googleapis.com/v1/projects/{PROJECT}/serviceAccounts"),
            format!(
                "POST https://iam.googleapis.com/v1/projects/{PROJECT}/serviceAccounts/{EMAIL}/keys"
            ),
        ]
    );
    assert_eq!(
        json_body(&sent[0]),
        serde_json::json!({"projectId": PROJECT, "displayName": "droidless"})
    );
    assert_eq!(json_body(&sent[2]), serde_json::json!({"serviceIds": APIS}));
    assert_eq!(
        json_body(&sent[3]),
        serde_json::json!({"accountId": "droidless", "serviceAccount": {"displayName": "droidless"}})
    );
    assert_eq!(
        json_body(&sent[4]),
        serde_json::json!({"keyAlgorithm": "KEY_ALG_RSA_2048", "privateKeyType": "TYPE_GOOGLE_CREDENTIALS_FILE"})
    );
    assert_eq!(rig.sleeper.slept(), [TWO_SECONDS]);
    let key = applied.key.unwrap();
    assert_eq!(key.id, "k1");
    assert_eq!(key.json.expose(), KEY_FILE.as_bytes());
    assert!(!format!("{key:?}").contains("not-a-real-key"));
    assert_eq!(applied.done.len(), 4);
    assert_eq!(applied.left.len(), 1);
    assert_eq!(applied.left[0].action, "manual");
    assert!(applied.federation.is_none());
}

#[test]
fn apply_puts_the_parent_in_the_project_when_the_request_has_one() {
    // Arrange
    let rig = rig();
    let (mut request, plan) = new_project_plan(&rig, Wanted::Nothing);
    request.parent = Some(String::from("organizations/42"));
    rig.transport
        .then_json(200, serde_json::json!({"done": true}));
    rig.transport
        .then_json(200, serde_json::json!({"done": true}));
    rig.transport.then_json(200, serde_json::json!({}));
    // Act
    rig.cloud.apply(&request, &plan).unwrap();
    // Assert
    assert_eq!(
        json_body(&rig.transport.sent()[1]),
        serde_json::json!({"projectId": PROJECT, "displayName": "droidless", "parent": "organizations/42"})
    );
}

#[test]
fn apply_sends_nothing_for_a_step_that_exists_when_run_again() {
    // Arrange
    let rig = rig();
    let (request, plan) = existing_plan(&rig, Wanted::Nothing);
    let before = rig.transport.sent().len();
    // Act
    let applied = rig.cloud.apply(&request, &plan).unwrap();
    // Assert
    assert_eq!(rig.transport.sent().len(), before);
    assert!(applied.done.is_empty());
    assert!(applied.key.is_none());
    assert_eq!(applied.left.len(), 1);
    assert!(rig.sleeper.slept().is_empty());
}

#[test]
fn apply_stops_and_reports_what_is_left_when_a_step_is_refused() {
    // Arrange
    let rig = rig();
    let (request, plan) = new_project_plan(&rig, Wanted::Key);
    rig.transport
        .then_json(200, serde_json::json!({"done": true}));
    rig.transport.then_json(403, denied());
    // Act
    let failed = rig.cloud.apply(&request, &plan).unwrap_err();
    // Assert
    assert_eq!(failed.error.exit_code(), 20);
    let done: Vec<&str> = failed
        .done
        .iter()
        .map(|step| step.subject.as_str())
        .collect();
    assert_eq!(done, [format!("project {PROJECT}")]);
    let left: Vec<&str> = failed
        .left
        .iter()
        .map(|step| step.subject.as_str())
        .collect();
    assert_eq!(left[0], "apis");
    assert_eq!(left.len(), 4);
    assert_eq!(rig.transport.sent().len(), 3);
}

#[test]
fn apply_retries_a_404_right_after_a_create_when_iam_has_not_caught_up() {
    // Arrange
    let rig = rig();
    let (request, plan) = new_project_plan(&rig, Wanted::Key);
    rig.transport
        .then_json(200, serde_json::json!({"done": true}));
    rig.transport
        .then_json(200, serde_json::json!({"done": true}));
    rig.transport.then_json(200, serde_json::json!({}));
    let missing = serde_json::json!({"error": {"code": 404, "status": "NOT_FOUND"}});
    rig.transport.then_json(404, missing.clone());
    rig.transport.then_json(404, missing);
    rig.transport.then_json(200, created_key("k2"));
    // Act
    let applied = rig.cloud.apply(&request, &plan).unwrap();
    // Assert
    assert_eq!(rig.sleeper.slept(), [TWO_SECONDS, TWO_SECONDS]);
    assert_eq!(applied.key.unwrap().id, "k2");
}

#[test]
fn apply_gives_up_on_a_404_after_thirty_seconds_when_iam_never_catches_up() {
    // Arrange
    let rig = rig();
    let (request, plan) = new_project_plan(&rig, Wanted::Key);
    rig.transport
        .then_json(200, serde_json::json!({"done": true}));
    rig.transport
        .then_json(200, serde_json::json!({"done": true}));
    rig.transport.then_json(200, serde_json::json!({}));
    for _ in 0..16 {
        rig.transport.then_json(
            404,
            serde_json::json!({"error": {"code": 404, "status": "NOT_FOUND"}}),
        );
    }
    // Act
    let failed = rig.cloud.apply(&request, &plan).unwrap_err();
    // Assert
    assert_eq!(failed.error.exit_code(), 20);
    assert_eq!(rig.sleeper.slept().len(), 15);
    assert!(failed.done.iter().all(|step| step.subject != "key"));
}

#[test]
fn apply_does_not_retry_a_404_when_nothing_was_created_in_this_run() {
    // Arrange
    let rig = rig();
    let (request, plan) = existing_plan(&rig, Wanted::Key);
    rig.transport.then_json(
        404,
        serde_json::json!({"error": {"code": 404, "status": "NOT_FOUND"}}),
    );
    // Act
    let failed = rig.cloud.apply(&request, &plan).unwrap_err();
    // Assert
    assert_eq!(failed.error.exit_code(), 20);
    assert!(rig.sleeper.slept().is_empty());
}

#[test]
fn apply_points_at_federation_when_the_organisation_forbids_keys() {
    // Arrange
    let rig = rig();
    let (request, plan) = existing_plan(&rig, Wanted::Key);
    rig.transport.then_json(
        400,
        serde_json::json!({"error": {"code": 400, "status": "FAILED_PRECONDITION", "message": "Key creation is not allowed on this service account.", "details": [{"violations": [{"type": "constraints/iam.disableServiceAccountKeyCreation"}]}]}}),
    );
    // Act
    let failed = rig.cloud.apply(&request, &plan).unwrap_err();
    // Assert
    assert_eq!(failed.error.exit_code(), 20);
    assert_eq!(
        failed.error.fix(),
        Some(
            "your organisation forbids keys; use --github <OWNER/REPO> --github-repository-id <ID> for \
             workload identity instead"
        )
    );
    assert!(!failed.error.fix().unwrap().contains(" — "));
    assert_eq!(
        failed
            .left
            .iter()
            .filter(|step| step.subject == "key")
            .count(),
        1
    );
}

#[test]
fn apply_points_at_federation_when_the_message_names_the_policy() {
    // Arrange
    let rig = rig();
    let (request, plan) = existing_plan(&rig, Wanted::Key);
    rig.transport.then_json(
        403,
        serde_json::json!({"error": {"code": 403, "status": "PERMISSION_DENIED", "message": "Constraint constraints/iam.disableServiceAccountKeyCreation violated"}}),
    );
    // Act
    let failed = rig.cloud.apply(&request, &plan).unwrap_err();
    // Assert
    assert!(
        failed
            .error
            .fix()
            .unwrap()
            .contains("--github <OWNER/REPO> --github-repository-id <ID>")
    );
}

#[test]
fn apply_names_the_subject_and_the_message_when_an_operation_fails() {
    // Arrange
    let rig = rig();
    let (request, plan) = new_project_plan(&rig, Wanted::Key);
    let long = "x".repeat(400);
    rig.transport.then_json(
        200,
        serde_json::json!({"name": "operations/op1", "done": true, "error": {"code": 7, "message": long}}),
    );
    // Act
    let failed = rig.cloud.apply(&request, &plan).unwrap_err();
    // Assert
    assert_eq!(failed.error.exit_code(), 20);
    assert_eq!(
        failed.error.cause(),
        format!("project {PROJECT}: {}", "x".repeat(300))
    );
    assert_eq!(
        failed.error.fix(),
        Some("check it in the Google Cloud console, then run the command again")
    );
    assert!(failed.done.is_empty());
}

#[test]
fn apply_puts_the_operations_message_on_one_line_when_it_has_newlines_and_dashes() {
    // Arrange
    let rig = rig();
    let (request, plan) = new_project_plan(&rig, Wanted::Key);
    rig.transport.then_json(
        200,
        serde_json::json!({
            "name": "operations/op1",
            "done": true,
            "error": {"code": 8, "message": "Quota exceeded.\nRetry — later"},
        }),
    );
    // Act
    let failed = rig.cloud.apply(&request, &plan).unwrap_err();
    // Assert
    assert_eq!(
        failed.error.cause(),
        format!("project {PROJECT}: Quota exceeded. Retry; later")
    );
}

#[test]
fn apply_tells_to_run_again_when_an_operation_never_finishes() {
    // Arrange
    let rig = rig();
    let (request, plan) = new_project_plan(&rig, Wanted::Nothing);
    let pending = serde_json::json!({"name": "operations/op1", "done": false});
    rig.transport.then_json(200, pending.clone());
    for _ in 0..150 {
        rig.transport.then_json(200, pending.clone());
    }
    // Act
    let failed = rig.cloud.apply(&request, &plan).unwrap_err();
    // Assert
    assert_eq!(
        failed.error.cause(),
        format!("Google is still working on project {PROJECT}")
    );
    assert_eq!(failed.error.fix(), Some("run the command again"));
    assert_eq!(rig.sleeper.slept().len(), 150);
    assert_eq!(rig.transport.sent().len(), 1 + 1 + 150);
}

#[test]
fn delete_key_is_false_when_google_has_no_such_key() {
    // Arrange
    let rig = rig();
    rig.transport
        .then_json(404, serde_json::json!({"error": {"status": "NOT_FOUND"}}));
    rig.transport.then_json(200, serde_json::json!({}));
    rig.transport.then_json(403, denied());
    // Act
    let missing = rig.cloud.delete_key(PROJECT, EMAIL, "a1").unwrap();
    let deleted = rig.cloud.delete_key(PROJECT, EMAIL, "a1").unwrap();
    let refused = rig.cloud.delete_key(PROJECT, EMAIL, "a1").unwrap_err();
    // Assert
    assert!(!missing);
    assert!(deleted);
    assert_eq!(refused.exit_code(), 20);
    assert_eq!(
        line(&rig.transport.sent()[0]),
        format!(
            "DELETE https://iam.googleapis.com/v1/projects/{PROJECT}/serviceAccounts/{EMAIL}/keys/a1"
        )
    );
}

#[test]
fn apply_gives_the_plain_refusal_when_the_account_has_too_many_keys() {
    // Arrange
    let rig = rig();
    let (request, plan) = existing_plan(&rig, Wanted::Key);
    rig.transport.then_json(
        400,
        serde_json::json!({"error": {"code": 400, "status": "FAILED_PRECONDITION", "message": "Precondition check failed."}}),
    );
    // Act
    let failed = rig.cloud.apply(&request, &plan).unwrap_err();
    // Assert
    assert_eq!(failed.error.exit_code(), 20);
    assert!(!failed.error.fix().unwrap().contains("--github"));
    assert!(failed.error.cause().contains("FAILED_PRECONDITION"));
}

#[test]
fn delete_key_refuses_and_sends_nothing_when_the_key_id_would_change_the_path() {
    // Arrange
    let rig = rig();
    // Act
    let traversal = rig
        .cloud
        .delete_key(PROJECT, EMAIL, "../../other@p.iam.gserviceaccount.com");
    let empty = rig.cloud.delete_key(PROJECT, EMAIL, "");
    let query = rig.cloud.delete_key(PROJECT, EMAIL, "ab?x=1");
    let email = rig.cloud.delete_key(PROJECT, "x@y.com/../z", "ab12");
    let project = rig.cloud.delete_key("p/../q", EMAIL, "ab12");
    let foreign = rig
        .cloud
        .delete_key(PROJECT, "droidless@other.iam.gserviceaccount.com", "ab12");
    // Assert
    for refused in [traversal, empty, query, email, project, foreign] {
        assert_eq!(refused.unwrap_err().stage(), Stage::Usage);
    }
    assert!(rig.transport.sent().is_empty());
}

#[test]
fn apply_refuses_and_sends_nothing_when_the_plan_was_tampered_with() {
    // Arrange
    let rig = rig();
    let (request, mut plan) = new_project_plan(&rig, Wanted::Key);
    plan.service_account = String::from("x@evil.com/../../y");
    let mut other = plan.clone();
    other.service_account = String::from(EMAIL);
    other.project = String::from("p?x");
    // Act
    let account = rig.cloud.apply(&request, &plan).unwrap_err();
    let project = rig.cloud.apply(&request, &other).unwrap_err();
    // Assert
    assert_eq!(account.error.stage(), Stage::Usage);
    assert_eq!(project.error.stage(), Stage::Usage);
    assert_eq!(rig.transport.sent().len(), 1);
    assert!(account.done.is_empty());
}

#[test]
fn apply_says_the_project_id_is_taken_when_google_answers_409_to_the_create() {
    // Arrange
    let rig = rig();
    let (request, plan) = new_project_plan(&rig, Wanted::Key);
    rig.transport.then_json(
        409,
        serde_json::json!({"error": {"status": "ALREADY_EXISTS"}}),
    );
    // Act
    let failed = rig.cloud.apply(&request, &plan).unwrap_err();
    // Assert
    assert_eq!(failed.error.exit_code(), 20);
    assert_eq!(
        failed.error.cause(),
        format!("the project ID {PROJECT} is taken, or you cannot see it")
    );
    assert_eq!(failed.error.fix(), Some("choose another with --project-id"));
}

#[test]
fn apply_counts_the_service_account_as_done_when_google_says_it_exists() {
    // Arrange
    let rig = rig();
    rig.transport.then_json(200, serde_json::json!({}));
    let have: Vec<_> = APIS
        .iter()
        .copied()
        .filter(|api| *api != "iam.googleapis.com")
        .collect();
    let services: Vec<_> = have
        .iter()
        .map(|api| serde_json::json!({"name": format!("projects/1/services/{api}"), "state": "ENABLED"}))
        .collect();
    rig.transport
        .then_json(200, serde_json::json!({ "services": services }));
    let request = bootstrap(Wanted::Nothing);
    let plan = rig.cloud.plan(&request).unwrap();
    rig.transport
        .then_json(200, serde_json::json!({"done": true}));
    rig.transport.then_json(
        409,
        serde_json::json!({"error": {"status": "ALREADY_EXISTS"}}),
    );
    // Act
    let applied = rig.cloud.apply(&request, &plan).unwrap();
    // Assert
    assert_eq!(applied.done.len(), 2);
}

#[test]
fn apply_refuses_an_operation_name_when_it_leaves_the_operations_path() {
    // Arrange
    let names = [
        "projects/x",
        "operations/../../x",
        "operations/a?b=1",
        "operations/a#b",
        "operations/a%2f..%2fb",
    ];
    let rigs: Vec<_> = names
        .iter()
        .map(|name| {
            let rig = rig();
            let (request, plan) = new_project_plan(&rig, Wanted::Nothing);
            rig.transport
                .then_json(200, serde_json::json!({"name": name, "done": false}));
            (rig, request, plan)
        })
        .collect();
    // Act
    let failures: Vec<_> = rigs
        .iter()
        .map(|(rig, request, plan)| rig.cloud.apply(request, plan).unwrap_err())
        .collect();
    // Assert
    for (failed, (rig, _, _)) in failures.iter().zip(&rigs) {
        assert_eq!(
            failed.error.cause(),
            "Google answered an operation droidless cannot follow"
        );
        assert_eq!(failed.error.fix(), Some("run the command again"));
        assert_eq!(rig.transport.sent().len(), 2);
    }
}

#[test]
fn apply_is_a_run_error_when_the_plan_has_a_step_it_does_not_know() {
    // Arrange
    let rig = rig();
    let (request, mut plan) = new_project_plan(&rig, Wanted::Nothing);
    plan.steps.insert(
        0,
        Step {
            area: "cloud",
            action: "create",
            subject: String::from("mystery"),
            details: String::new(),
            web: false,
            checked: false,
        },
    );
    let sent = rig.transport.sent().len();
    // Act
    let failed = rig.cloud.apply(&request, &plan).unwrap_err();
    // Assert
    assert_eq!(failed.error.exit_code(), 2);
    assert_eq!(
        failed.error.to_string(),
        "[run] the plan has a step droidless does not know: mystery — report this as a bug"
    );
    assert_eq!(rig.transport.sent().len(), sent);
    assert!(failed.done.is_empty());
}
