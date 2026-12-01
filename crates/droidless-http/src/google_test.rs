use droidless_core::Stage;

use super::*;
use crate::{Method, Url};

fn request(method: Method, url: &str) -> Request {
    Request::new(method, Url::parse(url).unwrap())
}

fn publisher(method: Method) -> Request {
    request(
        method,
        "https://androidpublisher.googleapis.com/androidpublisher/v3/applications/a/edits/1?x=1",
    )
}

fn answer(status: u16, body: &str) -> Response {
    Response {
        status,
        headers: Vec::new(),
        body: body.as_bytes().to_vec(),
    }
}

fn google(status: u16, name: &str, message: &str, reason: &str) -> Response {
    let body = serde_json::json!({"error": {
        "code": status, "message": message, "status": name,
        "errors": [{"reason": reason}],
    }});
    answer(status, &body.to_string())
}

#[test]
fn api_error_names_the_request_the_status_and_a_fix_when_google_refuses() {
    // Arrange
    let response = google(
        403,
        "PERMISSION_DENIED",
        "The caller does not have permission",
        "forbidden",
    );
    // Act
    let error = api_error(&publisher(Method::Get), &response);
    // Assert
    assert_eq!(
        error.to_string(),
        "[account] GET /androidpublisher/v3/applications/a/edits/1 answered 403 PERMISSION_DENIED (forbidden): The caller does not have permission — the account lacks a permission for this; grant it in Play Console under Users and permissions"
    );
    assert_eq!(error.stage(), Stage::Account);
    assert_eq!(error.exit_code(), 20);
}

#[test]
fn api_error_carries_the_status_when_google_answers_403() {
    // Arrange
    let response = google(403, "PERMISSION_DENIED", "no", "forbidden");
    // Act
    let error = api_error(&publisher(Method::Get), &response);
    // Assert
    assert_eq!(error.status(), Some(403));
}

#[test]
fn api_error_has_a_fix_for_each_documented_status_when_asked() {
    // Arrange
    let cases = [
        (
            401,
            "the credential was refused; check it with droidless auth status",
        ),
        (
            404,
            "check the name, and that the account was given access to it",
        ),
        (409, "it changed meanwhile; run the command again"),
        (429, "Google's quota is used up; wait, then run it again"),
        (503, "Google failed; run it again later"),
    ];
    // Act
    let errors: Vec<_> = cases
        .iter()
        .map(|(status, _)| api_error(&publisher(Method::Get), &google(*status, "X", "m", "r")))
        .collect();
    // Assert
    for ((status, fix), error) in cases.iter().zip(&errors) {
        assert!(
            error.to_string().ends_with(&format!(" — {fix}")),
            "{status}: {error}"
        );
        assert_eq!(error.to_string().matches(" — ").count(), 1);
    }
}

#[test]
fn api_error_points_at_bootstrap_when_the_api_is_disabled() {
    // Arrange
    let response = google(403, "PERMISSION_DENIED", "API off", "accessNotConfigured");
    // Act
    let error = api_error(&publisher(Method::Get), &response);
    // Assert
    assert!(
        error.to_string().ends_with(
            " — the API is not enabled in the Cloud project; run droidless cloud bootstrap"
        ),
        "{error}"
    );
}

#[test]
fn api_error_names_the_cloud_login_when_a_cloud_host_refuses() {
    // Arrange
    let request = request(
        Method::Post,
        "https://cloudresourcemanager.googleapis.com/v3/projects",
    );
    let body = serde_json::json!({"error": {"code": 403, "message": "no", "status": "PERMISSION_DENIED",
        "details": [{"reason": "IAM_PERMISSION_DENIED", "metadata": {"permission": "resourcemanager.projects.create"}}]}});
    // Act
    let error = api_error(&request, &answer(403, &body.to_string()));
    // Assert
    assert!(
        error.to_string().ends_with(
            " — your Google Cloud login lacks a permission for this (resourcemanager.projects.create); ask an owner of the project"
        ),
        "{error}"
    );
    assert!(
        error.to_string().contains("(IAM_PERMISSION_DENIED)"),
        "{error}"
    );
}

#[test]
fn api_error_says_to_log_in_to_cloud_again_when_a_cloud_host_answers_401() {
    // Arrange
    let request = request(
        Method::Delete,
        "https://iam.googleapis.com/v1/projects/p1/serviceAccounts/a@p1.iam.gserviceaccount.com/keys/ab12",
    );
    // Act
    let error = api_error(&request, &google(401, "UNAUTHENTICATED", "m", "r"));
    // Assert
    assert!(
        error.to_string().ends_with(
            " — your Google Cloud login was refused; run gcloud auth application-default login \
             again, or give a fresh DROIDLESS_GCLOUD_ACCESS_TOKEN"
        ),
        "{error}"
    );
    assert_eq!(error.to_string().matches(" — ").count(), 1, "{error}");
}

#[test]
fn api_error_names_the_access_token_variable_when_the_quota_project_is_missing() {
    // Arrange
    let by_reason = google(403, "PERMISSION_DENIED", "denied", "USER_PROJECT_DENIED");
    let by_message = google(
        403,
        "PERMISSION_DENIED",
        "Your application is missing a quota project",
        "forbidden",
    );
    // Act
    let errors: Vec<_> = [by_reason, by_message]
        .iter()
        .map(|response| api_error(&publisher(Method::Get), response))
        .collect();
    // Assert
    for error in &errors {
        assert!(
            error.to_string().ends_with(
                " — your Cloud login has no quota project; set DROIDLESS_GCLOUD_ACCESS_TOKEN to the output of gcloud auth print-access-token"
            ),
            "{error}"
        );
    }
}

#[test]
fn api_error_quotes_nothing_when_the_body_is_not_googles_error() {
    // Arrange
    let response = answer(502, "<html>secret=abc</html>");
    // Act
    let error = api_error(&publisher(Method::Get), &response);
    // Assert
    assert_eq!(
        error.to_string(),
        "[account] GET /androidpublisher/v3/applications/a/edits/1 answered 502 — Google failed; run it again later"
    );
}

#[test]
fn api_error_cuts_the_message_at_300_characters_when_it_is_longer() {
    // Arrange
    let long = "é".repeat(400);
    // Act
    let error = api_error(
        &publisher(Method::Get),
        &google(400, "INVALID_ARGUMENT", &long, "invalid"),
    );
    // Assert
    assert!(error.cause().ends_with(&"é".repeat(300)), "{error}");
    assert!(!error.cause().contains(&"é".repeat(301)), "{error}");
}

#[test]
fn api_error_hides_the_purchase_token_when_the_path_holds_one() {
    // Arrange
    let request = request(
        Method::Get,
        "https://androidpublisher.googleapis.com/androidpublisher/v3/applications/a/purchases/products/p/tokens/SECRET",
    );
    // Act
    let error = api_error(&request, &google(404, "NOT_FOUND", "gone", "notFound"));
    // Assert
    assert!(error.to_string().contains("/tokens/"), "{error}");
    assert!(!error.to_string().contains("SECRET"), "{error}");
}

#[test]
fn api_error_hides_the_purchase_token_when_googles_message_echoes_it() {
    // Arrange
    let request = request(
        Method::Get,
        "https://androidpublisher.googleapis.com/androidpublisher/v3/applications/a/purchases/products/p/tokens/SECRET",
    );
    let message = "Purchase token SECRET not found at /androidpublisher/v3/applications/a/purchases/products/p/tokens/SECRET";
    // Act
    let error = api_error(&request, &google(404, "NOT_FOUND", message, "notFound"));
    // Assert
    assert!(!error.to_string().contains("SECRET"), "{error}");
    assert!(error.cause().contains("<redacted>"), "{error}");
}

#[test]
fn api_error_hides_the_token_when_the_path_ends_in_a_verb() {
    // Arrange
    let request = request(
        Method::Post,
        "https://androidpublisher.googleapis.com/androidpublisher/v3/applications/a/purchases/products/p/tokens/SECRET:acknowledge",
    );
    // Act
    let error = api_error(
        &request,
        &google(
            400,
            "INVALID_ARGUMENT",
            "token SECRET is invalid",
            "invalid",
        ),
    );
    // Assert
    assert!(!error.to_string().contains("SECRET"), "{error}");
    assert!(error.cause().contains("<redacted>:acknowledge"), "{error}");
}

#[test]
fn api_error_puts_googles_message_on_one_line_with_one_dash_when_it_has_both() {
    // Arrange
    let response = google(
        400,
        "INVALID_ARGUMENT",
        "Bad value.\nSee the docs — field x",
        "badRequest",
    );
    // Act
    let error = api_error(&publisher(Method::Get), &response);
    // Assert
    assert_eq!(
        error.cause(),
        "GET /androidpublisher/v3/applications/a/edits/1 answered 400 INVALID_ARGUMENT \
         (badRequest): Bad value. See the docs; field x"
    );
    assert_eq!(error.to_string().matches(" — ").count(), 1);
}
