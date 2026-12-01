use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{OsRandom, Secret, Stage};
use droidless_google_auth::{ApiClient, ServiceAccountKey, ServiceAccountSource};
use droidless_http::testing::ScriptedTransport;
use droidless_http::{Failure, Method, Response};
use droidless_testkit::{FakeClock, RecordingSleeper, service_account_json};
use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::generated::edits;

const APP: &str = "com.example.app";
const EDITS: &str = "/androidpublisher/v3/applications/com.example.app/edits";
const EDIT: &str = "/androidpublisher/v3/applications/com.example.app/edits/e1";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const IN_REVIEW_FIX: &str = "changes are in review; run it again with --if-in-review cancel to \
                             cancel that review, or wait for it to end";
const HOLD_REVIEW_FIX: &str =
    "this app sends changes for review on its own; run it again without --hold-review";

/// A `Play` whose service account trades its assertion at `transport`, which answers the token
/// first.
fn play(transport: &Arc<ScriptedTransport>) -> Play {
    let clock = Arc::new(FakeClock::at(
        UNIX_EPOCH + Duration::from_secs(1_796_040_000),
    ));
    let key = ServiceAccountKey::parse(&Secret::from(service_account_json(
        "bot@p1.iam.gserviceaccount.com",
    )))
    .unwrap();
    let source =
        ServiceAccountSource::new(key, transport.clone(), clock.clone(), Arc::new(OsRandom));
    transport.then_json(200, json!({"access_token": "ya29.abc", "expires_in": 3599}));
    Play::new(
        ApiClient::new(transport.clone(), Box::new(source), clock),
        Arc::new(RecordingSleeper::new()),
    )
}

/// Scripts `edits.insert` answering the edit `id`.
fn opened(transport: &ScriptedTransport, id: &str) {
    transport.then_json(200, json!({"id": id, "expiryTimeSeconds": "1700003600"}));
}

/// Scripts an answer with no body, as `edits.delete` answers.
fn empty(transport: &ScriptedTransport, status: u16) {
    transport.then(Response {
        status,
        headers: Vec::new(),
        body: Vec::new(),
    });
}

/// Scripts Google's error body.
fn refused(transport: &ScriptedTransport, status: u16, name: &str, message: &str) {
    transport.then_json(
        status,
        json!({"error": {"code": status, "status": name, "message": message}}),
    );
}

/// `<METHOD> <path>[?<query>]` of every request sent, but the token requests.
fn calls(transport: &ScriptedTransport) -> Vec<String> {
    transport
        .sent()
        .iter()
        .filter(|request| !(request.method == Method::Post && request.url.as_str() == TOKEN_URL))
        .map(|request| {
            let path = request.url.path();
            let method = request.method.as_str();
            match request.url.query() {
                Some(query) => format!("{method} {path}?{query}"),
                None => format!("{method} {path}"),
            }
        })
        .collect()
}

fn bundles(edit: &Edit<'_>) -> Result<serde_json::Value> {
    let listed = edit.call(edits::bundles::list(edit.package(), edit.id())?)?;
    Ok(serde_json::to_value(listed.bundles.unwrap_or_default().len()).unwrap_or_default())
}

#[test]
fn call_value_is_the_answer_as_google_sent_it_when_it_has_fields_the_pin_does_not_list() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    opened(&transport, "e1");
    transport.then_json(200, json!({"bundles": [], "newThing": 1}));
    empty(&transport, 204);
    // Act
    let value = play
        .read(APP, |edit| {
            edit.call_value(edits::bundles::list(edit.package(), edit.id())?)
        })
        .unwrap();
    // Assert
    assert_eq!(value, json!({"bundles": [], "newThing": 1}));
}

#[test]
fn read_deletes_the_edit_when_the_work_succeeds() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    opened(&transport, "e1");
    transport.then_json(200, json!({"bundles": [{"versionCode": 7}]}));
    empty(&transport, 204);
    // Act
    let count = play.read(APP, bundles).unwrap();
    // Assert
    assert_eq!(count, json!(1));
    assert_eq!(
        calls(&transport),
        [
            format!("POST {EDITS}"),
            format!("GET {EDIT}/bundles"),
            format!("DELETE {EDIT}"),
        ]
    );
}

#[test]
fn read_deletes_the_edit_and_returns_the_works_error_when_it_fails() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    opened(&transport, "e1");
    empty(&transport, 204);
    // Act
    let error = play
        .read(APP, |_| -> Result<()> {
            Err(Error::new(Stage::Usage, "no such track").with_fix("pass a track"))
        })
        .unwrap_err();
    // Assert
    assert_eq!(error.to_string(), "[usage] no such track — pass a track");
    assert_eq!(
        calls(&transport),
        [format!("POST {EDITS}"), format!("DELETE {EDIT}")]
    );
}

#[test]
fn read_sends_nothing_more_when_the_edit_cannot_be_opened() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    refused(&transport, 404, "NOT_FOUND", "Package not found");
    // Act
    let error = play.read(APP, |_| Ok(())).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert!(
        error
            .to_string()
            .starts_with(&format!("[account] POST {EDITS} answered 404")),
        "{error}"
    );
    assert_eq!(calls(&transport), [format!("POST {EDITS}")]);
}

#[test]
fn change_commits_with_error_if_in_review_by_default_when_the_work_asks_to_commit() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    opened(&transport, "e1");
    transport.then_json(200, json!({"id": "e1"}));
    // Act
    let changed = play
        .change(APP, CommitOptions::default(), |edit| {
            Ok(Change::Commit(edit.id().to_string()))
        })
        .unwrap();
    // Assert
    assert_eq!(changed.value, "e1");
    assert_eq!(
        changed.committed.and_then(|edit| edit.id).as_deref(),
        Some("e1")
    );
    assert_eq!(
        calls(&transport),
        [
            format!("POST {EDITS}"),
            format!("POST {EDIT}:commit?changesInReviewBehavior=ERROR_IF_IN_REVIEW"),
        ]
    );
}

#[test]
fn change_sends_changes_not_sent_for_review_when_holding_review() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    opened(&transport, "e1");
    transport.then_json(200, json!({"id": "e1"}));
    let options = CommitOptions {
        hold_review: true,
        if_in_review: IfInReview::Cancel,
    };
    // Act
    let changed = play.change(APP, options, |_| Ok(Change::Commit(())));
    // Assert
    assert!(changed.is_ok(), "{changed:?}");
    assert_eq!(
        calls(&transport),
        [
            format!("POST {EDITS}"),
            format!(
                "POST {EDIT}:commit?changesInReviewBehavior=CANCEL_IN_REVIEW_AND_SUBMIT&\
                 changesNotSentForReview=true"
            ),
        ]
    );
}

#[test]
fn change_deletes_the_edit_and_commits_nothing_when_the_work_discards() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    opened(&transport, "e1");
    empty(&transport, 204);
    // Act
    let changed = play
        .change(APP, CommitOptions::default(), |_| Ok(Change::Discard(3)))
        .unwrap();
    // Assert
    assert_eq!(changed.value, 3);
    assert!(changed.committed.is_none());
    assert_eq!(
        calls(&transport),
        [format!("POST {EDITS}"), format!("DELETE {EDIT}")]
    );
}

#[test]
fn change_discards_quietly_when_the_delete_fails() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    opened(&transport, "e1");
    refused(&transport, 500, "INTERNAL", "backend error");
    // Act
    let changed = play.change(APP, CommitOptions::default(), |_| Ok(Change::Discard(())));
    // Assert
    assert!(changed.is_ok(), "{changed:?}");
    assert_eq!(
        calls(&transport),
        [format!("POST {EDITS}"), format!("DELETE {EDIT}")]
    );
}

/// The error of a change whose work fails with a 400 on `bundles.list`, when `read_back` scripts
/// the answer to `edits.get`; asserts the calls end with that `GET`, then the `DELETE`.
fn failed_change(read_back: impl FnOnce(&ScriptedTransport)) -> Error {
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    opened(&transport, "e1");
    refused(
        &transport,
        400,
        "INVALID_ARGUMENT",
        "Track name is invalid.",
    );
    read_back(&transport);
    refused(&transport, 404, "NOT_FOUND", "This Edit has been deleted.");
    let error = play
        .change(APP, CommitOptions::default(), |edit| {
            bundles(edit).map(Change::Commit)
        })
        .unwrap_err();
    assert_eq!(
        calls(&transport),
        [
            format!("POST {EDITS}"),
            format!("GET {EDIT}/bundles"),
            format!("GET {EDIT}"),
            format!("DELETE {EDIT}"),
        ]
    );
    error
}

const ORIGINAL: &str = "[account] GET /androidpublisher/v3/applications/com.example.app/edits/e1/\
                        bundles answered 400 INVALID_ARGUMENT: Track name is invalid. — check \
                        the request's name, parameters and body";

#[test]
fn change_names_another_change_when_the_edit_is_gone_after_a_failure() {
    // Arrange
    let statuses = [400, 404, 410];
    // Act
    let errors = statuses.map(|status| {
        failed_change(|transport| {
            refused(
                transport,
                status,
                "NOT_FOUND",
                "This Edit has been deleted.",
            );
        })
    });
    // Assert
    for (status, error) in statuses.iter().zip(errors) {
        assert_eq!(error.exit_code(), 20, "{status}");
        assert_eq!(
            error.to_string(),
            "[account] the edit of com.example.app was closed by another change (Play Console, \
             another tool or another droidless run) before it was committed — run the command \
             again",
            "{status}"
        );
    }
}

#[test]
fn change_keeps_the_original_error_when_the_read_back_fails_for_another_reason() {
    // Arrange
    let statuses = [503, 429, 500, 403];
    // Act
    let errors = statuses.map(|status| {
        failed_change(|transport| {
            refused(transport, status, "UNAVAILABLE", "Try again later.");
        })
    });
    // Assert
    for (status, error) in statuses.iter().zip(errors) {
        assert_eq!(error.to_string(), ORIGINAL, "{status}");
    }
}

#[test]
fn change_keeps_the_original_error_when_the_read_back_fails_on_the_network() {
    // Arrange
    let unreachable = |transport: &ScriptedTransport| {
        transport.then_failure(Failure::Network(
            Error::new(Stage::Account, "the connection was reset").with_fix("run it again"),
        ));
    };
    // Act
    let error = failed_change(unreachable);
    // Assert
    assert_eq!(error.to_string(), ORIGINAL);
}

/// The error of a commit whose answer `commit` scripts; asserts the commit is followed by the
/// `DELETE` and no `edits.get`.
fn unknown_commit(commit: impl FnOnce(&ScriptedTransport)) -> Error {
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    opened(&transport, "e1");
    commit(&transport);
    refused(&transport, 404, "NOT_FOUND", "This Edit has been deleted.");
    let error = play
        .change(APP, CommitOptions::default(), |_| Ok(Change::Commit(())))
        .unwrap_err();
    assert_eq!(
        calls(&transport),
        [
            format!("POST {EDITS}"),
            format!("POST {EDIT}:commit?changesInReviewBehavior=ERROR_IF_IN_REVIEW"),
            format!("DELETE {EDIT}"),
        ]
    );
    error
}

const UNKNOWN: &str = "[account] POST /androidpublisher/v3/applications/com.example.app/edits/\
                       e1:commit got no answer droidless could read, so the commit's outcome is \
                       unknown — check the app in Play Console before running the command again";

#[test]
fn commit_says_its_outcome_is_unknown_when_the_network_fails_after_sending() {
    // Arrange
    let reset = |transport: &ScriptedTransport| {
        transport.then_failure(Failure::Network(
            Error::new(Stage::Account, "the connection was reset").with_fix("run it again"),
        ));
    };
    // Act
    let error = unknown_commit(reset);
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(error.to_string(), UNKNOWN);
    assert_eq!(error.to_string().matches(" — ").count(), 1);
}

#[test]
fn commit_says_its_outcome_is_unknown_when_the_answer_does_not_decode() {
    // Arrange
    let misfit = |transport: &ScriptedTransport| transport.then_json(200, json!({"id": 5}));
    // Act
    let error = unknown_commit(misfit);
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(error.to_string(), UNKNOWN);
}

#[test]
fn commit_says_its_outcome_is_unknown_when_google_fails_on_its_own_side() {
    // Arrange
    let statuses = [500, 502, 504];
    // Act
    let errors = statuses.map(|status| {
        unknown_commit(|transport| refused(transport, status, "INTERNAL", "backend error"))
    });
    // Assert
    for (status, error) in statuses.iter().zip(errors) {
        assert_eq!(error.exit_code(), 20, "{status}");
        assert_eq!(
            error.to_string(),
            format!(
                "[account] POST {EDIT}:commit answered {status}, so the commit's outcome is \
                 unknown — check the app in Play Console before running the command again"
            ),
            "{status}"
        );
    }
}

#[test]
fn commit_keeps_its_fix_and_reads_nothing_back_when_google_refuses_it_for_a_known_reason() {
    // Arrange
    let holding = CommitOptions {
        hold_review: true,
        if_in_review: IfInReview::Error,
    };
    let cases = [
        (
            CommitOptions::default(),
            "Some changes are in review.",
            IN_REVIEW_FIX,
        ),
        (
            holding,
            "changesNotSentForReview must not be set for this app.",
            HOLD_REVIEW_FIX,
        ),
    ];
    // Act
    let results = cases.map(|(options, message, _)| {
        let transport = Arc::new(ScriptedTransport::new());
        let play = play(&transport);
        opened(&transport, "e1");
        refused(&transport, 400, "FAILED_PRECONDITION", message);
        refused(&transport, 404, "NOT_FOUND", "This Edit has been deleted.");
        empty(&transport, 204);
        let error = play
            .change(APP, options, |_| Ok(Change::Commit(())))
            .unwrap_err();
        (error, calls(&transport))
    });
    // Assert
    for ((error, sent), (_, message, fix)) in results.iter().zip(cases) {
        assert_eq!(error.exit_code(), 20, "{message}");
        assert_eq!(error.fix(), Some(fix), "{message}");
        assert_eq!(sent.len(), 3, "{sent:?}");
        assert_eq!(sent[2], format!("DELETE {EDIT}"), "{sent:?}");
    }
}

#[test]
fn change_keeps_googles_error_when_the_edit_still_exists_after_a_failure() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    opened(&transport, "e1");
    refused(
        &transport,
        400,
        "INVALID_ARGUMENT",
        "Track name is invalid.",
    );
    transport.then_json(200, json!({"id": "e1"}));
    empty(&transport, 204);
    // Act
    let error = play
        .change(APP, CommitOptions::default(), |edit| {
            bundles(edit).map(Change::Commit)
        })
        .unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        format!(
            "[account] GET {EDIT}/bundles answered 400 INVALID_ARGUMENT: Track name is invalid. \
             — check the request's name, parameters and body"
        )
    );
    assert_eq!(
        calls(&transport),
        [
            format!("POST {EDITS}"),
            format!("GET {EDIT}/bundles"),
            format!("GET {EDIT}"),
            format!("DELETE {EDIT}"),
        ]
    );
}

#[test]
fn change_reads_the_edit_back_when_the_work_fails_without_calling_google() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    opened(&transport, "e1");
    transport.then_json(200, json!({"id": "e1"}));
    empty(&transport, 204);
    // Act
    let error = play
        .change(APP, CommitOptions::default(), |_| -> Result<Change<()>> {
            Err(Error::new(Stage::Usage, "nothing was confirmed").with_fix("pass --yes"))
        })
        .unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[usage] nothing was confirmed — pass --yes"
    );
    assert_eq!(
        calls(&transport),
        [
            format!("POST {EDITS}"),
            format!("GET {EDIT}"),
            format!("DELETE {EDIT}"),
        ]
    );
}

/// The error of a commit Google refuses with `status` and `message`, for `package`, when the edit
/// still exists if it is read back; asserts the edit is deleted last.
fn refused_commit(package: &str, options: CommitOptions, status: u16, message: &str) -> Error {
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    opened(&transport, "e1");
    refused(&transport, status, "FAILED_PRECONDITION", message);
    transport.then_json(200, json!({"id": "e1"}));
    empty(&transport, 204);
    let error = play
        .change(package, options, |_| Ok(Change::Commit(())))
        .unwrap_err();
    let path = format!("/androidpublisher/v3/applications/{package}/edits/e1");
    assert_eq!(calls(&transport).last(), Some(&format!("DELETE {path}")));
    error
}

#[test]
fn commit_names_cancel_when_google_refuses_because_changes_are_in_review() {
    // Arrange
    let package = "com.example.reviews";
    let options = CommitOptions::default();
    // Act
    let in_review = refused_commit(
        package,
        options,
        400,
        "Changes cannot be sent for review automatically because some changes are in review.",
    );
    let behavior = refused_commit(
        package,
        options,
        409,
        "changesInReviewBehavior is ERROR_IF_IN_REVIEW.",
    );
    let other = refused_commit(package, options, 400, "The bundle is not signed.");
    let cancelling = refused_commit(
        package,
        CommitOptions {
            hold_review: false,
            if_in_review: IfInReview::Cancel,
        },
        400,
        "Some changes are in review.",
    );
    let not_refused = refused_commit(package, options, 500, "Some changes are in review.");
    // Assert
    assert_eq!(in_review.exit_code(), 20);
    assert_eq!(in_review.stage(), Stage::Account);
    assert_eq!(in_review.fix(), Some(IN_REVIEW_FIX));
    assert!(
        in_review.cause().ends_with("some changes are in review."),
        "{in_review}"
    );
    assert_eq!(behavior.fix(), Some(IN_REVIEW_FIX));
    assert_eq!(
        other.fix(),
        Some("check the request's name, parameters and body")
    );
    assert_ne!(cancelling.fix(), Some(IN_REVIEW_FIX));
    assert_eq!(
        not_refused.fix(),
        Some("check the app in Play Console before running the command again")
    );
}

#[test]
fn is_in_review_refusal_is_true_when_the_commit_says_changes_are_in_review() {
    // Arrange
    let commit = format!("POST {EDIT}:commit answered");
    let refusal = |status: u16, rest: &str| {
        Error::new(Stage::Account, format!("{commit} {status} {rest}")).with_status(status)
    };
    let review = "FAILED_PRECONDITION: Some changes are in review.";
    let behavior = "FAILED_PRECONDITION: changesInReviewBehavior is ERROR_IF_IN_REVIEW.";
    let signed = "FAILED_PRECONDITION: The bundle is not signed.";
    let elsewhere = Error::new(
        Stage::Account,
        format!("PUT {EDIT}/tracks/production answered 400 Some changes are in review."),
    )
    .with_status(400);
    // Act
    let found = [
        is_in_review_refusal(&refusal(400, review)),
        is_in_review_refusal(&refusal(409, behavior)),
    ];
    let not_found = [
        is_in_review_refusal(&refusal(403, review)),
        is_in_review_refusal(&refusal(400, signed)),
        is_in_review_refusal(&elsewhere),
        is_in_review_refusal(&Error::new(
            Stage::Account,
            format!("{commit} 400 in review"),
        )),
    ];
    // Assert
    assert_eq!(found, [true, true]);
    assert_eq!(not_found, [false, false, false, false]);
}

#[test]
fn commit_names_hold_review_when_google_refuses_changes_not_sent_for_review() {
    // Arrange
    let message = "changesNotSentForReview must not be set for this app.";
    let holding = CommitOptions {
        hold_review: true,
        if_in_review: IfInReview::Error,
    };
    // Act
    let held = refused_commit(APP, holding, 400, message);
    let not_held = refused_commit(APP, CommitOptions::default(), 400, message);
    // Assert
    assert_eq!(held.exit_code(), 20);
    assert_eq!(held.fix(), Some(HOLD_REVIEW_FIX));
    assert_ne!(not_held.fix(), Some(HOLD_REVIEW_FIX));
}

#[test]
fn validate_posts_validate_to_the_edit_when_the_work_asks_for_it() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    opened(&transport, "e1");
    transport.then_json(200, json!({"id": "e1"}));
    empty(&transport, 204);
    // Act
    let validated = play.read(APP, |edit| edit.validate()).unwrap();
    // Assert
    assert_eq!(validated.id.as_deref(), Some("e1"));
    assert_eq!(
        calls(&transport),
        [
            format!("POST {EDITS}"),
            format!("POST {EDIT}:validate"),
            format!("DELETE {EDIT}"),
        ]
    );
}

#[test]
fn upload_sends_the_file_into_the_edit_when_the_work_uploads_a_bundle() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("app.aab");
    std::fs::write(&file, b"AAB").unwrap();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    opened(&transport, "e1");
    transport.then_json(200, json!({"versionCode": 7}));
    empty(&transport, 204);
    // Act
    let bundle = play
        .read(APP, |edit| {
            let call = edits::bundles::upload(
                edit.package(),
                edit.id(),
                &edits::bundles::UploadParams::default(),
            )?;
            edit.upload(call, &file, "application/octet-stream")
        })
        .unwrap();
    // Assert
    assert_eq!(bundle.version_code, Some(7));
    assert_eq!(
        calls(&transport)[1],
        "POST /upload/androidpublisher/v3/applications/com.example.app/edits/e1/bundles?\
         uploadType=media"
    );
}

#[test]
fn read_is_an_account_error_and_runs_no_work_when_google_opens_an_edit_without_an_id() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    transport.then_json(200, json!({"expiryTimeSeconds": "1700003600"}));
    let mut ran = false;
    // Act
    let error = play
        .read(APP, |_| {
            ran = true;
            Ok(())
        })
        .unwrap_err();
    // Assert
    assert!(!ran);
    assert_eq!(
        error.to_string(),
        format!(
            "[account] POST {EDITS} answered without an edit ID — run droidless live-check, and \
             report it"
        )
    );
    assert_eq!(calls(&transport), [format!("POST {EDITS}")]);
}

#[test]
fn refused_status_is_the_status_google_answered_when_the_error_is_that_calls_refusal() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play(&transport);
    refused(
        &transport,
        404,
        "NOT_FOUND",
        "Requested entity was not found.",
    );
    let call = crate::generated::generatedapks::list(APP, 7).unwrap();
    let shown = call.request.clone();
    let other = crate::generated::generatedapks::list(APP, 8)
        .unwrap()
        .request;
    // Act
    let error = play.call(call).unwrap_err();
    // Assert
    assert_eq!(refused_status(&error, &shown), Some(404));
    assert_eq!(refused_status(&error, &other), None);
}

#[test]
fn refused_status_is_none_when_the_cause_has_the_prefix_but_no_status() {
    // Arrange
    let shown = crate::generated::generatedapks::list(APP, 7)
        .unwrap()
        .request;
    let cause = format!("GET {} answered 404", shown_path(shown.url.path()));
    let bare = Error::new(Stage::Account, cause.clone());
    let with_status = Error::new(Stage::Account, cause).with_status(404);
    // Act
    let (without, with) = (
        refused_status(&bare, &shown),
        refused_status(&with_status, &shown),
    );
    // Assert
    assert_eq!(without, None);
    assert_eq!(with, Some(404));
}

#[test]
fn refused_status_is_none_when_the_error_is_not_a_refusal() {
    // Arrange
    let error = Error::new(Stage::Usage, "no such track").with_fix("pass a track");
    let shown = crate::generated::generatedapks::list(APP, 7)
        .unwrap()
        .request;
    // Act
    let status = refused_status(&error, &shown);
    // Assert
    assert_eq!(status, None);
}
