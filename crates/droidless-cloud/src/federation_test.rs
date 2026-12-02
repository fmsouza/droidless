use droidless_core::Stage;
use droidless_http::{Body, Method, Request};

use crate::fixture::{EMAIL, PROJECT, Rig, bootstrap, line, rig};
use crate::{APIS, Bootstrap, Plan, Wanted};

const POOL: &str = "https://iam.googleapis.com/v1/projects/my-proj-1/locations/global/workloadIdentityPools/droidless";
const ROLE: &str = "roles/iam.workloadIdentityUser";

/// The condition droidless gives the provider for `acme/app`, whose ID is 123456.
const PINNED: &str =
    "assertion.repository == \"acme/app\" && assertion.repository_id == \"123456\"";
/// The fix of a provider that trusts `acme/app` with another condition: set droidless's.
const UPDATE_FIX: &str = "run gcloud iam workload-identity-pools providers update-oidc github \
     --workload-identity-pool=droidless --location=global --project=my-proj-1 \
     --attribute-condition='assertion.repository == \"acme/app\" && assertion.repository_id == \"123456\"', \
     then run this again";
/// The start of every `update-oidc` that puts droidless's provider back as droidless made it.
const UPDATE_OIDC: &str = "run gcloud iam workload-identity-pools providers update-oidc github \
     --workload-identity-pool=droidless --location=global --project=my-proj-1";

fn github() -> Wanted {
    Wanted::Github {
        repository: String::from("acme/app"),
        repository_id: 123_456,
    }
}

fn principal(number: &str) -> String {
    format!(
        "principalSet://iam.googleapis.com/projects/{number}/locations/global/workloadIdentityPools/droidless/attribute.repository/acme/app"
    )
}

fn enabled() -> serde_json::Value {
    let services: Vec<_> = APIS
        .iter()
        .map(|api| serde_json::json!({"name": format!("projects/1/services/{api}"), "state": "ENABLED"}))
        .collect();
    serde_json::json!({ "services": services })
}

fn missing() -> serde_json::Value {
    serde_json::json!({"error": {"code": 404, "status": "NOT_FOUND", "message": "no"}})
}

fn json_body(request: &Request) -> serde_json::Value {
    match &request.body {
        Body::Json(value) => value.clone(),
        other => panic!("not a JSON body: {other:?}"),
    }
}

fn actions(plan: &Plan) -> Vec<&'static str> {
    plan.steps.iter().map(|step| step.action).collect()
}

/// The reads of a project that exists with its APIs and its service account.
fn project_reads(rig: &Rig) {
    rig.transport
        .then_json(200, serde_json::json!({"name": "projects/123"}));
    rig.transport.then_json(200, enabled());
    rig.transport
        .then_json(200, serde_json::json!({"email": EMAIL}));
}

fn provider(condition: &str) -> serde_json::Value {
    serde_json::json!({
        "name": "x",
        "state": "ACTIVE",
        "oidc": {"issuerUri": "https://token.actions.githubusercontent.com"},
        "attributeMapping": {"google.subject": "assertion.sub", "attribute.repository": "assertion.repository"},
        "attributeCondition": condition,
    })
}

fn plan_with(rig: &Rig, request: &Bootstrap) -> Plan {
    rig.cloud.plan(request).unwrap()
}

#[test]
fn plan_has_the_pool_the_provider_and_the_grant_and_no_key_when_federation_is_wanted() {
    // Arrange
    let rig = rig();
    project_reads(&rig);
    rig.transport.then_json(404, missing());
    rig.transport
        .then_json(200, serde_json::json!({"etag": "BwX"}));
    // Act
    let plan = plan_with(&rig, &bootstrap(github()));
    // Assert
    assert_eq!(
        actions(&plan),
        [
            "none", "none", "none", "create", "create", "grant", "manual"
        ]
    );
    let subjects: Vec<&str> = plan
        .steps
        .iter()
        .map(|step| step.subject.as_str())
        .collect();
    assert_eq!(subjects[3], "identity pool droidless");
    assert_eq!(subjects[4], "provider github");
    assert_eq!(subjects[5], "grant acme/app");
    assert!(!subjects.contains(&"key"));
    let sent = rig.transport.sent();
    assert_eq!(line(&sent[3]), format!("GET {POOL}"));
    assert_eq!(
        line(&sent[4]),
        format!(
            "POST https://iam.googleapis.com/v1/projects/{PROJECT}/serviceAccounts/{EMAIL}:getIamPolicy"
        )
    );
    assert_eq!(sent.len(), 5);
}

#[test]
fn provider_body_pins_the_repository_id_when_bootstrapping_github() {
    // Arrange
    let rig = rig();
    project_reads(&rig);
    rig.transport.then_json(404, missing());
    rig.transport
        .then_json(200, serde_json::json!({"etag": "BwX"}));
    let request = bootstrap(github());
    let plan = plan_with(&rig, &request);
    for body in [
        serde_json::json!({"done": true}),
        serde_json::json!({"done": true}),
        serde_json::json!({"etag": "BwX"}),
        serde_json::json!({}),
    ] {
        rig.transport.then_json(200, body);
    }
    // Act
    let applied = rig.cloud.apply(&request, &plan).unwrap();
    // Assert
    let sent: Vec<_> = rig.transport.sent().iter().skip(5).cloned().collect();
    assert_eq!(
        line(&sent[0]),
        "POST https://iam.googleapis.com/v1/projects/my-proj-1/locations/global/workloadIdentityPools?workloadIdentityPoolId=droidless"
    );
    assert_eq!(
        json_body(&sent[0]),
        serde_json::json!({"displayName": "droidless"})
    );
    assert_eq!(
        line(&sent[1]),
        format!("POST {POOL}/providers?workloadIdentityPoolProviderId=github")
    );
    let body = json_body(&sent[1]);
    assert_eq!(
        body["attributeCondition"],
        "assertion.repository == \"acme/app\" && assertion.repository_id == \"123456\""
    );
    assert_eq!(
        body["oidc"]["issuerUri"],
        "https://token.actions.githubusercontent.com"
    );
    assert_eq!(
        body["attributeMapping"],
        serde_json::json!({"google.subject": "assertion.sub", "attribute.repository": "assertion.repository"})
    );
    let federation = applied.federation.unwrap();
    assert_eq!(
        federation.provider,
        "projects/123/locations/global/workloadIdentityPools/droidless/providers/github"
    );
    assert_eq!(federation.service_account, EMAIL);
    assert!(applied.key.is_none());
}

#[test]
fn grant_keeps_the_existing_bindings_and_the_etag_when_the_policy_is_set() {
    // Arrange
    let rig = rig();
    project_reads(&rig);
    rig.transport.then_json(200, serde_json::json!({}));
    rig.transport.then_json(200, provider(PINNED));
    let policy = serde_json::json!({
        "etag": "abc",
        "version": 1,
        "bindings": [
            {"role": "roles/other", "members": ["user:a@example.com"]},
            {"role": ROLE, "members": ["user:b@example.com"]},
        ],
    });
    rig.transport.then_json(200, policy.clone());
    let request = bootstrap(github());
    let plan = plan_with(&rig, &request);
    rig.transport.then_json(200, policy);
    rig.transport.then_json(200, serde_json::json!({}));
    // Act
    rig.cloud.apply(&request, &plan).unwrap();
    // Assert
    let sent = rig.transport.sent();
    let set = sent.last().unwrap();
    assert_eq!(
        line(set),
        format!(
            "POST https://iam.googleapis.com/v1/projects/{PROJECT}/serviceAccounts/{EMAIL}:setIamPolicy"
        )
    );
    let body = json_body(set);
    assert_eq!(body["policy"]["etag"], "abc");
    assert_eq!(body["policy"]["version"], 1);
    let get = sent.iter().rev().nth(1).unwrap();
    assert_eq!(
        json_body(get),
        serde_json::json!({"options": {"requestedPolicyVersion": 3}})
    );
    assert_eq!(
        body["policy"]["bindings"],
        serde_json::json!([
            {"role": "roles/other", "members": ["user:a@example.com"]},
            {"role": ROLE, "members": ["user:b@example.com", principal("123")]},
        ])
    );
    assert_eq!(sent.len(), 8);
}

#[test]
fn grant_is_none_when_the_binding_is_already_there() {
    // Arrange
    let rig = rig();
    project_reads(&rig);
    rig.transport.then_json(200, serde_json::json!({}));
    rig.transport.then_json(200, provider(PINNED));
    rig.transport.then_json(
        200,
        serde_json::json!({"etag": "e", "bindings": [{"role": ROLE, "members": [principal("123")]}]}),
    );
    let request = bootstrap(github());
    // Act
    let plan = plan_with(&rig, &request);
    // Assert
    assert_eq!(
        actions(&plan),
        ["none", "none", "none", "none", "none", "none", "manual"]
    );
    let before = rig.transport.sent().len();
    let applied = rig.cloud.apply(&request, &plan).unwrap();
    assert_eq!(rig.transport.sent().len(), before);
    assert!(applied.done.is_empty());
    assert_eq!(
        applied.federation.unwrap().provider,
        "projects/123/locations/global/workloadIdentityPools/droidless/providers/github"
    );
}

#[test]
fn apply_takes_the_project_number_from_the_create_when_project_is_new_and_github_is_wanted() {
    // Arrange
    let rig = rig();
    rig.transport.then_json(404, missing());
    let request = bootstrap(github());
    let plan = plan_with(&rig, &request);
    assert_eq!(
        actions(&plan),
        [
            "create", "enable", "create", "create", "create", "grant", "manual"
        ]
    );
    rig.transport.then_json(
        200,
        serde_json::json!({"name": "operations/op1", "done": false}),
    );
    rig.transport.then_json(
        200,
        serde_json::json!({"name": "operations/op1", "done": true, "response": {"name": "projects/42"}}),
    );
    for body in [
        serde_json::json!({"done": true}),
        serde_json::json!({}),
        serde_json::json!({"name": "projects/42/locations/global/workloadIdentityPools/droidless/operations/o2", "done": false}),
        serde_json::json!({"done": true}),
        serde_json::json!({"done": true}),
        serde_json::json!({"etag": "e"}),
        serde_json::json!({}),
    ] {
        rig.transport.then_json(200, body);
    }
    // Act
    let applied = rig.cloud.apply(&request, &plan).unwrap();
    // Assert
    let sent: Vec<_> = rig.transport.sent().iter().skip(1).cloned().collect();
    assert!(sent.iter().all(|request| !(request.method == Method::Get
        && line(request).ends_with(&format!("/projects/{PROJECT}")))));
    assert_eq!(
        line(&sent[sent.len() - 4]),
        "GET https://iam.googleapis.com/v1/projects/42/locations/global/workloadIdentityPools/droidless/operations/o2"
    );
    assert_eq!(
        applied.federation.unwrap().provider,
        "projects/42/locations/global/workloadIdentityPools/droidless/providers/github"
    );
    let set = json_body(sent.last().unwrap());
    assert_eq!(
        set["policy"]["bindings"],
        serde_json::json!([{"role": ROLE, "members": [principal("42")]}])
    );
}

#[test]
fn plan_is_an_account_error_when_the_provider_serves_another_repository() {
    // Arrange
    let rig = rig();
    project_reads(&rig);
    rig.transport.then_json(200, serde_json::json!({}));
    rig.transport
        .then_json(200, provider("assertion.repository == \"other/thing\""));
    // Act
    let error = rig.cloud.plan(&bootstrap(github())).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Account);
    assert_eq!(
        error.cause(),
        "the provider github already serves other/thing"
    );
    assert_eq!(
        error.fix(),
        Some(
            format!(
                "use that repository, or move the trust to this one (other/thing loses it): \
                 {UPDATE_FIX}"
            )
            .as_str()
        )
    );
}

/// The plan's error when the provider exists with `condition` and is otherwise droidless's.
fn provider_error(condition: &str) -> droidless_core::Error {
    // Arrange
    let rig = rig();
    project_reads(&rig);
    rig.transport.then_json(200, serde_json::json!({}));
    rig.transport.then_json(200, provider(condition));
    // Act
    rig.cloud.plan(&bootstrap(github())).unwrap_err()
}

#[test]
fn check_provider_accepts_the_provider_when_name_and_id_match() {
    // Arrange
    let rig = rig();
    project_reads(&rig);
    rig.transport.then_json(200, serde_json::json!({}));
    rig.transport.then_json(200, provider(PINNED));
    rig.transport
        .then_json(200, serde_json::json!({"etag": "e"}));
    // Act
    let plan = rig.cloud.plan(&bootstrap(github()));
    // Assert
    let plan = plan.unwrap();
    assert_eq!(plan.steps[4].subject, "provider github");
    assert_eq!(plan.steps[4].action, "none");
}

#[test]
fn check_provider_is_drift_when_the_condition_names_the_repository_only() {
    // Arrange / Act
    let error = provider_error("assertion.repository == \"acme/app\"");
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        error.cause(),
        "the provider github trusts acme/app by name only"
    );
    assert_eq!(error.fix(), Some(UPDATE_FIX));
}

#[test]
fn check_provider_is_drift_naming_the_id_when_it_pins_another() {
    // Arrange / Act
    let error = provider_error(
        "assertion.repository == \"acme/app\" && assertion.repository_id == \"999\"",
    );
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        error.cause(),
        "the provider github trusts acme/app with repository ID 999, not 123456"
    );
    assert_eq!(error.fix(), Some(UPDATE_FIX));
}

#[test]
fn check_provider_is_drift_with_the_update_fix_when_it_names_the_repository_in_another_form() {
    // Arrange / Act
    let error = provider_error("assertion.repository == \"acme/app\" && assertion.ref == \"main\"");
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        error.cause(),
        "the provider github trusts acme/app with another condition"
    );
    assert_eq!(error.fix(), Some(UPDATE_FIX));
}

#[test]
fn check_provider_is_drift_with_the_update_fix_when_the_id_clause_is_not_a_number() {
    // Arrange / Act
    let error = provider_error(
        "assertion.repository == \"acme/app\" && assertion.repository_id == \"12\" || true == \"x\"",
    );
    // Assert
    assert_eq!(
        error.cause(),
        "the provider github trusts acme/app with another condition"
    );
    assert_eq!(error.fix(), Some(UPDATE_FIX));
}

#[test]
fn check_provider_says_to_undelete_it_when_the_provider_is_deleted() {
    // Arrange
    let mut deleted = provider(PINNED);
    deleted["state"] = "DELETED".into();
    let rig = rig();
    project_reads(&rig);
    rig.transport.then_json(200, serde_json::json!({}));
    rig.transport.then_json(200, deleted);
    // Act
    let error = rig.cloud.plan(&bootstrap(github())).unwrap_err();
    // Assert
    assert_eq!(error.cause(), "the provider github is deleted");
    assert_eq!(
        error.fix(),
        Some(
            "run gcloud iam workload-identity-pools providers undelete github \
             --workload-identity-pool=droidless --location=global --project=my-proj-1, then run \
             this again"
        )
    );
}

#[test]
fn check_pool_says_to_undelete_it_when_the_pool_is_deleted() {
    // Arrange
    let rig = rig();
    project_reads(&rig);
    rig.transport
        .then_json(200, serde_json::json!({"state": "DELETED"}));
    // Act
    let error = rig.cloud.plan(&bootstrap(github())).unwrap_err();
    // Assert
    assert_eq!(error.cause(), "the identity pool droidless is deleted");
    assert_eq!(
        error.fix(),
        Some(
            "run gcloud iam workload-identity-pools undelete droidless --location=global \
             --project=my-proj-1, then run this again"
        )
    );
}

#[test]
fn check_provider_is_drift_naming_the_other_repository_when_it_serves_another() {
    // Arrange / Act
    let error =
        provider_error("assertion.repository == \"acme/x\" && assertion.repository_id == \"5\"");
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(error.cause(), "the provider github already serves acme/x");
    assert_eq!(
        error.fix(),
        Some(
            format!(
                "use that repository, or move the trust to this one (acme/x loses it): \
                 {UPDATE_FIX}"
            )
            .as_str()
        )
    );
}

#[test]
fn bootstrap_is_a_usage_error_before_any_request_when_the_repository_is_not_owner_slash_name() {
    // Arrange
    let bad = [
        "acme",
        "acme/app\"",
        "a/b/c",
        "/app",
        "acme/",
        "a/..",
        "a b/c",
    ];
    // Act
    let refused: Vec<_> = bad
        .iter()
        .map(|repository| {
            let rig = rig();
            let request = bootstrap(Wanted::Github {
                repository: String::from(*repository),
                repository_id: 1,
            });
            let error = rig.cloud.plan(&request).unwrap_err();
            (error.stage(), rig.transport.sent().len())
        })
        .collect();
    // Assert
    assert_eq!(refused, vec![(Stage::Usage, 0); bad.len()]);
}

#[test]
fn apply_is_the_plain_account_error_without_a_retry_when_the_policy_changed_meanwhile() {
    // Arrange
    let rig = rig();
    project_reads(&rig);
    rig.transport.then_json(200, serde_json::json!({}));
    rig.transport.then_json(200, provider(PINNED));
    rig.transport
        .then_json(200, serde_json::json!({"etag": "old"}));
    let request = bootstrap(github());
    let plan = plan_with(&rig, &request);
    rig.transport
        .then_json(200, serde_json::json!({"etag": "old"}));
    rig.transport.then_json(
        409,
        serde_json::json!({"error": {"code": 409, "status": "ABORTED", "message": "changed"}}),
    );
    // Act
    let failed = rig.cloud.apply(&request, &plan).unwrap_err();
    // Assert
    assert_eq!(failed.error.stage(), Stage::Account);
    assert_eq!(rig.transport.sent().len(), 8);
    assert!(rig.sleeper.slept().is_empty());
}

fn drift(
    mut changed: serde_json::Value,
    edit: impl FnOnce(&mut serde_json::Value),
) -> droidless_core::Error {
    // Arrange
    let rig = rig();
    project_reads(&rig);
    rig.transport
        .then_json(200, serde_json::json!({"state": "ACTIVE"}));
    edit(&mut changed);
    rig.transport.then_json(200, changed);
    // Act
    rig.cloud.plan(&bootstrap(github())).unwrap_err()
}

#[test]
fn plan_is_an_account_error_when_the_provider_trusts_another_issuer() {
    // Arrange / Act
    let error = drift(provider(PINNED), |p| {
        p["oidc"]["issuerUri"] = "https://evil.example.com".into();
    });
    // Assert
    assert_eq!(error.stage(), Stage::Account);
    assert_eq!(error.cause(), "the provider github trusts another issuer");
    assert_eq!(
        error.fix(),
        Some(
            format!(
                "{UPDATE_OIDC} --issuer-uri=https://token.actions.githubusercontent.com, then run \
                 this again"
            )
            .as_str()
        )
    );
}

#[test]
fn plan_is_an_account_error_when_the_provider_maps_other_claims() {
    // Arrange / Act
    let error = drift(provider(PINNED), |p| {
        p["attributeMapping"]["attribute.actor"] = "assertion.actor".into();
    });
    // Assert
    assert_eq!(error.stage(), Stage::Account);
    assert_eq!(
        error.cause(),
        "the provider github has another mapping of claims"
    );
    assert_eq!(
        error.fix(),
        Some(
            format!(
                "{UPDATE_OIDC} --attribute-mapping=google.subject=assertion.sub,\
                 attribute.repository=assertion.repository, then run this again"
            )
            .as_str()
        )
    );
}

#[test]
fn plan_is_an_account_error_when_the_provider_is_deleted() {
    // Arrange / Act
    let error = drift(provider(PINNED), |p| {
        p["state"] = "DELETED".into();
    });
    // Assert
    assert_eq!(error.stage(), Stage::Account);
    assert!(error.cause().contains("deleted"), "{}", error.cause());
}

#[test]
fn plan_is_an_account_error_when_the_provider_is_disabled() {
    // Arrange / Act
    let error = drift(provider(PINNED), |p| {
        p["disabled"] = true.into();
    });
    // Assert
    assert_eq!(error.stage(), Stage::Account);
    assert_eq!(error.cause(), "the provider github is disabled");
    assert_eq!(
        error.fix(),
        Some(format!("{UPDATE_OIDC} --no-disabled, then run this again").as_str())
    );
}

#[test]
fn plan_says_to_enable_the_pool_when_the_pool_is_disabled() {
    // Arrange
    let rig = rig();
    project_reads(&rig);
    rig.transport.then_json(
        200,
        serde_json::json!({"state": "ACTIVE", "disabled": true}),
    );
    // Act
    let error = rig.cloud.plan(&bootstrap(github())).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Account);
    assert_eq!(error.cause(), "the identity pool droidless is disabled");
    assert_eq!(
        error.fix(),
        Some(
            "run gcloud iam workload-identity-pools update droidless --location=global \
             --project=my-proj-1 --no-disabled, then run this again"
        )
    );
}

#[test]
fn plan_says_there_is_no_repository_condition_when_the_provider_has_none() {
    // Arrange / Act
    let error = drift(provider(""), |p| {
        p.as_object_mut().unwrap().remove("attributeCondition");
    });
    // Assert
    assert_eq!(
        error.cause(),
        "the provider github has no repository condition"
    );
    assert_eq!(error.fix(), Some(UPDATE_FIX));
}

#[test]
fn plan_is_an_account_error_when_the_pool_is_deleted() {
    // Arrange
    let rig = rig();
    project_reads(&rig);
    rig.transport
        .then_json(200, serde_json::json!({"state": "DELETED"}));
    // Act
    let error = rig.cloud.plan(&bootstrap(github())).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Account);
    assert!(error.cause().contains("deleted"), "{}", error.cause());
    assert!(!error.fix().unwrap_or_default().contains(" \u{2014} "));
}

#[test]
fn apply_is_an_account_error_and_sets_nothing_when_the_bindings_are_not_a_list() {
    // Arrange
    let rig = rig();
    project_reads(&rig);
    rig.transport.then_json(200, serde_json::json!({}));
    rig.transport.then_json(200, provider(PINNED));
    rig.transport
        .then_json(200, serde_json::json!({"etag": "e"}));
    let request = bootstrap(github());
    let plan = plan_with(&rig, &request);
    rig.transport
        .then_json(200, serde_json::json!({"etag": "e", "bindings": "oops"}));
    // Act
    let failed = rig.cloud.apply(&request, &plan).unwrap_err();
    // Assert
    assert_eq!(failed.error.stage(), Stage::Account);
    assert!(
        rig.transport
            .sent()
            .iter()
            .all(|request| !line(request).ends_with(":setIamPolicy"))
    );
}
