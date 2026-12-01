//! The generated surface as the pin gives it: a few calls and types checked end to end. It sits
//! beside `generated/`, which holds only what `just gen-api` writes.

use droidless_http::Method;

use crate::generated::types::{Testers, TrackReleaseStatus, User};
use crate::generated::{edits, users};

#[test]
fn edits_get_builds_the_edit_url_when_given_a_package_and_an_edit() {
    // Arrange
    let (package, edit) = ("com.example", "e1");
    // Act
    let call = edits::get(package, edit).unwrap();
    // Assert
    assert_eq!(call.request.method, Method::Get);
    assert_eq!(
        call.request.url.as_str(),
        "https://androidpublisher.googleapis.com/androidpublisher/v3/applications/com.example/edits/e1"
    );
    assert_eq!(call.answer, Some("AppEdit"));
}

#[test]
fn edits_commit_puts_its_parameters_in_the_query_when_given_them() {
    // Arrange
    let params = edits::CommitParams {
        changes_not_sent_for_review: Some(true),
        changes_in_review_behavior: Some(edits::ChangesInReviewBehavior::ErrorIfInReview),
    };
    // Act
    let call = edits::commit("com.example", "e1", &params).unwrap();
    // Assert
    assert_eq!(call.request.method, Method::Post);
    assert_eq!(
        call.request.url.path(),
        "/androidpublisher/v3/applications/com.example/edits/e1:commit"
    );
    assert_eq!(
        call.request.url.query(),
        Some("changesInReviewBehavior=ERROR_IF_IN_REVIEW&changesNotSentForReview=true")
    );
}

#[test]
fn edits_get_is_a_usage_error_when_the_package_name_is_dot_dot() {
    // Arrange
    let package = "..";
    // Act
    let error = edits::get(package, "e1").unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 64);
}

#[test]
fn users_patch_encodes_the_address_inside_the_name_when_it_holds_an_at_sign() {
    // Arrange
    let params = users::PatchParams {
        update_mask: Some("developerAccountPermissions".to_string()),
    };
    // Act
    let call = users::patch("developers/1/users/a@b.com", &User::default(), &params).unwrap();
    // Assert
    assert_eq!(call.request.method, Method::Patch);
    assert_eq!(
        call.request.url.path(),
        "/androidpublisher/v3/developers/1/users/a%40b.com"
    );
    assert_eq!(
        call.request.url.query(),
        Some("updateMask=developerAccountPermissions")
    );
}

#[test]
fn bundles_upload_targets_the_upload_path_when_given_a_package_and_an_edit() {
    // Arrange
    let params = edits::bundles::UploadParams::default();
    // Act
    let call = edits::bundles::upload("com.example", "e1", &params).unwrap();
    // Assert
    assert_eq!(call.request.method, Method::Post);
    assert_eq!(
        call.request.url.path(),
        "/upload/androidpublisher/v3/applications/com.example/edits/e1/bundles"
    );
    let media = call.media.unwrap();
    assert_eq!(media.max_size, 53_687_091_200);
    assert_eq!(call.answer, Some("Bundle"));
}

#[test]
fn testers_keep_a_field_the_pin_does_not_know_when_round_tripped() {
    // Arrange
    let sent = serde_json::json!({ "googleGroups": ["g@x"], "emailLists": ["l"] });
    // Act
    let testers: Testers = serde_json::from_value(sent.clone()).unwrap();
    let back = serde_json::to_value(&testers).unwrap();
    // Assert
    assert_eq!(back, sent);
    assert_eq!(testers.google_groups, Some(vec!["g@x".to_string()]));
}

#[test]
fn track_release_status_parses_a_value_the_pin_does_not_list_when_google_sends_one() {
    // Arrange
    let sent = "\"paused\"";
    // Act
    let status: TrackReleaseStatus = serde_json::from_str(sent).unwrap();
    let back = serde_json::to_string(&status).unwrap();
    // Assert
    assert_eq!(status, TrackReleaseStatus::Unlisted("paused".to_string()));
    assert_eq!(back, sent);
}
