use std::sync::Arc;

use droidless_http::testing::ScriptedTransport;
use droidless_http::{Body, Method, Response};
use droidless_play::types::TrackReleaseStatus;
use serde_json::{Value, json};

use super::*;
use crate::fixture_test::{PACKAGE, play_over};

const BASE: &str = "/androidpublisher/v3/applications/com.example.app/edits/e1";

fn release(value: Value) -> TrackRelease {
    serde_json::from_value(value).unwrap()
}

fn track(releases: Vec<Value>) -> Track {
    serde_json::from_value(json!({"track": "beta", "releases": releases})).unwrap()
}

fn in_progress(_: &TrackRelease) -> bool {
    true
}

fn codes(release: &TrackRelease) -> Vec<String> {
    release.version_codes.clone().unwrap_or_default()
}

#[test]
fn wanted_is_refused_when_a_fraction_comes_with_completed() {
    // Arrange
    let fractions = [0.5, 0.0, 1.0, f64::NAN, f64::INFINITY, -0.1];
    // Act
    let errors: Vec<_> = fractions
        .iter()
        .map(|fraction| Wanted::new(ReleaseStatus::Completed, Some(*fraction)))
        .collect();
    // Assert
    assert!(errors.iter().all(Result::is_err));
    assert_eq!(
        errors[0].as_ref().unwrap_err().to_string(),
        "[usage] a fraction of 0.5 comes with the status completed — give a fraction only with \
         --status inProgress or halted"
    );
}

#[test]
fn wanted_is_refused_when_the_fraction_is_not_between_0_and_1() {
    // Arrange
    let fractions = [0.0, 1.0, f64::NAN, 1.5];
    // Act
    let errors: Vec<_> = fractions
        .iter()
        .map(|fraction| Wanted::new(ReleaseStatus::InProgress, Some(*fraction)).unwrap_err())
        .collect();
    // Assert
    assert_eq!(
        errors[0].to_string(),
        "[usage] the fraction 0 is not above 0 and below 1 — pass a fraction such as 0.1"
    );
    assert!(errors.iter().all(|error| error.exit_code() == 64));
}

#[test]
fn wanted_is_refused_when_in_progress_has_no_fraction() {
    // Arrange
    let status = ReleaseStatus::InProgress;
    // Act
    let error = Wanted::new(status, None).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[usage] the status inProgress needs a fraction of users — pass --fraction, such as 0.1"
    );
}

#[test]
fn wanted_is_kept_when_the_status_and_fraction_agree() {
    // Arrange
    let cases = [
        (ReleaseStatus::InProgress, Some(0.2)),
        (ReleaseStatus::Halted, Some(0.2)),
        (ReleaseStatus::Halted, None),
        (ReleaseStatus::Draft, None),
        (ReleaseStatus::Completed, None),
    ];
    // Act
    let wanted: Vec<_> = cases
        .iter()
        .map(|(status, fraction)| Wanted::new(*status, *fraction).unwrap())
        .collect();
    // Assert
    assert_eq!(wanted[0].user_fraction, Some(0.2));
    assert_eq!(wanted[3].status, ReleaseStatus::Draft);
    assert_eq!(wanted.len(), 5);
}

#[test]
fn parse_status_reads_each_status_when_the_word_is_one_of_four() {
    // Arrange
    let words = ["draft", "inProgress", "halted", "completed"];
    // Act
    let parsed: Vec<_> = words
        .iter()
        .map(|word| parse_status(word).unwrap())
        .collect();
    // Assert
    assert_eq!(
        parsed,
        [
            ReleaseStatus::Draft,
            ReleaseStatus::InProgress,
            ReleaseStatus::Halted,
            ReleaseStatus::Completed
        ]
    );
}

#[test]
fn parse_status_is_exit_64_when_the_word_is_not_a_status() {
    // Arrange
    let word = "inprogress";
    // Act
    let error = parse_status(word).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 64);
    assert_eq!(
        error.to_string(),
        "[usage] --status takes draft, inProgress, halted or completed — pass one of them"
    );
}

#[test]
fn is_production_is_true_when_the_track_is_production_of_any_form_factor() {
    // Arrange
    let names = [
        "production",
        "wear:production",
        "automotive:production",
        "android_xr:production",
    ];
    let others = [
        "internal",
        "beta",
        "wear:beta",
        "production2",
        "myproduction",
        "",
    ];
    // Act
    let production: Vec<_> = names.iter().map(|name| is_production(name)).collect();
    let not: Vec<_> = others.iter().map(|name| is_production(name)).collect();
    // Assert
    assert!(production.iter().all(|yes| *yes));
    assert!(not.iter().all(|yes| !*yes));
}

#[test]
fn refuse_production_refuses_when_the_track_is_a_form_factor_production() {
    // Arrange
    let track = "wear:production";
    // Act
    let error = refuse_production(track, "upload").unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 64);
    assert_eq!(
        error.to_string(),
        "[usage] a production release goes through the pre-flight — run droidless release submit \
         --track wear:production, not droidless upload"
    );
}

#[test]
fn refuse_production_passes_when_the_track_is_a_testing_track() {
    // Arrange
    let track = "internal";
    // Act
    let result = refuse_production(track, "upload");
    // Assert
    assert!(result.is_ok());
}

#[test]
fn form_factor_reads_each_prefix_when_the_track_has_one_or_none() {
    // Arrange
    let names = ["beta", "wear:beta", "automotive:x", "tv:x", "android_xr:x"];
    // Act
    let factors: Vec<_> = names
        .iter()
        .map(|name| form_factor(name).unwrap())
        .collect();
    // Assert
    assert_eq!(
        factors,
        [
            FormFactor::Phone,
            FormFactor::Wear,
            FormFactor::Automotive,
            FormFactor::Tv,
            FormFactor::Xr
        ]
    );
}

#[test]
fn form_factor_is_exit_64_when_the_prefix_is_not_a_form_factor() {
    // Arrange
    let name = "phone:beta";
    // Act
    let error = form_factor(name).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 64);
    assert_eq!(
        error.to_string(),
        "[usage] the track name starts with \"phone\", which is not a form factor prefix — use \
         the prefix wear:, automotive:, tv: or android_xr:, or no prefix"
    );
}

#[test]
fn choose_release_takes_the_only_one_that_can_when_no_version_code_is_given() {
    // Arrange
    let track = track(vec![
        json!({"status": "completed", "versionCodes": ["1"]}),
        json!({"status": "inProgress", "versionCodes": ["2"], "userFraction": 0.1}),
    ]);
    let can = |release: &TrackRelease| release.status == Some(TrackReleaseStatus::InProgress);
    // Act
    let chosen = choose_release(&track, None, &can, "can be rolled out").unwrap();
    // Assert
    assert_eq!(codes(&chosen), ["2"]);
}

#[test]
fn choose_release_asks_for_a_version_code_when_two_releases_qualify() {
    // Arrange
    let track = track(vec![
        json!({"status": "inProgress", "versionCodes": ["2"]}),
        json!({"status": "halted", "versionCodes": ["3"]}),
    ]);
    // Act
    let error = choose_release(&track, None, &in_progress, "can be halted").unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 64);
    assert_eq!(
        error.to_string(),
        "[usage] beta holds 2 releases that can be halted — pass --version-code"
    );
}

#[test]
fn choose_release_is_a_usage_error_when_no_release_qualifies() {
    // Arrange
    let track = track(vec![json!({"status": "completed", "versionCodes": ["1"]})]);
    let never = |_: &TrackRelease| false;
    // Act
    let error = choose_release(&track, None, &never, "can be halted").unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[usage] beta has no release that can be halted — pass --version-code, or run droidless \
         release status --track beta"
    );
}

#[test]
fn choose_release_takes_the_one_holding_the_version_code_when_given() {
    // Arrange
    let track = track(vec![
        json!({"status": "inProgress", "versionCodes": ["2"]}),
        json!({"status": "halted", "versionCodes": ["4", "3"]}),
    ]);
    // Act
    let chosen = choose_release(&track, Some(3), &in_progress, "can be halted").unwrap();
    // Assert
    assert_eq!(codes(&chosen), ["4", "3"]);
}

#[test]
fn choose_release_is_a_usage_error_when_no_release_holds_the_version_code() {
    // Arrange
    let track = track(vec![json!({"status": "inProgress", "versionCodes": ["2"]})]);
    // Act
    let error = choose_release(&track, Some(9), &in_progress, "can be halted").unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[usage] beta has no release holding version code 9 — run droidless release status \
         --track beta"
    );
}

#[test]
fn rolled_out_is_none_when_the_release_is_already_halted_and_halt_is_asked() {
    // Arrange
    let halted = release(json!({"status": "halted", "versionCodes": ["2"], "userFraction": 0.2}));
    // Act
    let changed = rolled_out(&halted, Rollout::Halt, "beta").unwrap();
    // Assert
    assert!(changed.is_none());
}

#[test]
fn rolled_out_keeps_the_fraction_and_unknown_fields_when_halting() {
    // Arrange
    let running = release(json!({
        "status": "inProgress", "versionCodes": ["2"], "userFraction": 0.2, "newField": 7
    }));
    // Act
    let changed = rolled_out(&running, Rollout::Halt, "beta")
        .unwrap()
        .unwrap();
    // Assert
    assert_eq!(changed.status, Some(TrackReleaseStatus::Halted));
    assert_eq!(changed.user_fraction, Some(0.2));
    assert_eq!(changed.unknown_fields.get("newField"), Some(&json!(7)));
}

#[test]
fn rolled_out_drops_the_fraction_when_completing() {
    // Arrange
    let running =
        release(json!({"status": "inProgress", "versionCodes": ["2"], "userFraction": 0.2}));
    // Act
    let changed = rolled_out(&running, Rollout::Complete, "beta")
        .unwrap()
        .unwrap();
    // Assert
    assert_eq!(changed.status, Some(TrackReleaseStatus::Completed));
    assert_eq!(changed.user_fraction, None);
    assert_eq!(codes(&changed), ["2"]);
}

#[test]
fn rolled_out_is_none_when_the_release_is_already_completed_and_complete_is_asked() {
    // Arrange
    let done = release(json!({"status": "completed", "versionCodes": ["2"]}));
    // Act
    let changed = rolled_out(&done, Rollout::Complete, "beta").unwrap();
    // Assert
    assert!(changed.is_none());
}

#[test]
fn rolled_out_sets_the_fraction_when_the_release_is_in_progress() {
    // Arrange
    let running =
        release(json!({"status": "inProgress", "versionCodes": ["2"], "userFraction": 0.2}));
    // Act
    let changed = rolled_out(&running, Rollout::Set(0.5), "beta")
        .unwrap()
        .unwrap();
    let same = rolled_out(&running, Rollout::Set(0.2), "beta").unwrap();
    // Assert
    assert_eq!(changed.user_fraction, Some(0.5));
    assert_eq!(changed.status, Some(TrackReleaseStatus::InProgress));
    assert!(same.is_none());
}

#[test]
fn rolled_out_is_a_usage_error_when_the_fraction_is_out_of_range() {
    // Arrange
    let running =
        release(json!({"status": "inProgress", "versionCodes": ["2"], "userFraction": 0.2}));
    // Act
    let errors: Vec<_> = [0.0, 1.0, f64::NAN]
        .iter()
        .map(|fraction| rolled_out(&running, Rollout::Set(*fraction), "beta").unwrap_err())
        .collect();
    // Assert
    assert!(errors.iter().all(|error| error.exit_code() == 64));
}

#[test]
fn rolled_out_resumes_with_the_kept_fraction_when_the_release_is_halted() {
    // Arrange
    let halted = release(json!({"status": "halted", "versionCodes": ["2"], "userFraction": 0.2}));
    // Act
    let changed = rolled_out(&halted, Rollout::Resume, "beta")
        .unwrap()
        .unwrap();
    // Assert
    assert_eq!(changed.status, Some(TrackReleaseStatus::InProgress));
    assert_eq!(changed.user_fraction, Some(0.2));
}

#[test]
fn rolled_out_is_none_when_the_release_is_already_in_progress_and_resume_is_asked() {
    // Arrange
    let running =
        release(json!({"status": "inProgress", "versionCodes": ["2"], "userFraction": 0.2}));
    // Act
    let changed = rolled_out(&running, Rollout::Resume, "beta").unwrap();
    // Assert
    assert!(changed.is_none());
}

#[test]
fn rolled_out_is_an_error_when_resuming_a_release_without_a_fraction() {
    // Arrange
    let halted = release(json!({"status": "halted", "versionCodes": ["2", "3"]}));
    // Act
    let error = rolled_out(&halted, Rollout::Resume, "beta").unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 64);
    assert_eq!(
        error.to_string(),
        "[usage] 2,3 on beta has no fraction to resume to — run droidless release rollout \
         complete --track beta"
    );
}

#[test]
fn new_release_holds_the_codes_status_fraction_name_and_notes_when_given() {
    // Arrange
    let wanted = Wanted::new(ReleaseStatus::InProgress, Some(0.1)).unwrap();
    let note = LocalizedText {
        language: Some("en-US".to_string()),
        text: Some("Fixes".to_string()),
        ..LocalizedText::default()
    };
    // Act
    let made = new_release(&[7, 8], &wanted, Some("1.2"), vec![note]);
    // Assert
    assert_eq!(
        serde_json::to_value(&made).unwrap(),
        json!({
            "name": "1.2",
            "status": "inProgress",
            "userFraction": 0.1,
            "versionCodes": ["7", "8"],
            "releaseNotes": [{"language": "en-US", "text": "Fixes"}],
        })
    );
}

#[test]
fn new_release_leaves_out_the_name_and_notes_when_there_are_none() {
    // Arrange
    let wanted = Wanted::new(ReleaseStatus::Completed, None).unwrap();
    // Act
    let made = new_release(&[7], &wanted, None, Vec::new());
    // Assert
    assert_eq!(
        serde_json::to_value(&made).unwrap(),
        json!({"status": "completed", "versionCodes": ["7"]})
    );
}

#[test]
fn write_release_sends_one_release_and_unknown_fields_when_writing_a_track() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    transport.then_json(200, json!({"id": "e1", "expiryTimeSeconds": "1"}));
    transport.then_json(
        200,
        json!({"track": "alpha", "releases": [{"status": "halted", "versionCodes": ["2"]}]}),
    );
    transport.then(Response {
        status: 200,
        headers: Vec::new(),
        body: Vec::new(),
    });
    let halted = release(json!({
        "status": "halted", "versionCodes": ["2"], "userFraction": 0.2, "futureField": {"a": 1}
    }));
    // Act
    let written = play
        .read(PACKAGE, |edit| write_release(edit, "alpha", halted))
        .unwrap();
    // Assert
    assert_eq!(written.track.as_deref(), Some("alpha"));
    let put: Vec<_> = transport
        .sent()
        .into_iter()
        .filter(|request| request.method == Method::Put)
        .collect();
    assert_eq!(put.len(), 1);
    assert_eq!(put[0].url.path(), format!("{BASE}/tracks/alpha"));
    let Body::Json(body) = &put[0].body else {
        panic!("not a JSON body: {:?}", put[0].body);
    };
    assert_eq!(
        *body,
        json!({"track": "alpha", "releases": [{
            "status": "halted", "versionCodes": ["2"], "userFraction": 0.2,
            "futureField": {"a": 1}
        }]})
    );
}

#[test]
fn write_release_is_refused_before_sending_when_the_release_has_no_version_codes() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    transport.then_json(200, json!({"id": "e1", "expiryTimeSeconds": "1"}));
    transport.then(Response {
        status: 200,
        headers: Vec::new(),
        body: Vec::new(),
    });
    let empty = release(json!({"status": "draft", "versionCodes": []}));
    // Act
    let error = play
        .read(PACKAGE, |edit| write_release(edit, "alpha", empty))
        .unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 64);
    assert_eq!(
        error.to_string(),
        "[usage] the release for alpha holds no version codes — run droidless release status \
         --track alpha"
    );
    assert!(
        transport
            .sent()
            .iter()
            .all(|request| request.method != Method::Put)
    );
}

#[test]
fn rolled_out_is_refused_when_complete_is_asked_of_a_draft() {
    // Arrange
    let draft = release(json!({"status": "draft", "versionCodes": ["2"]}));
    // Act
    let error = rolled_out(&draft, Rollout::Complete, "production").unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 64);
    assert_eq!(
        error.to_string(),
        "[usage] 2 on production is draft, and rollout complete changes only a release that is \
         inProgress or halted — run droidless release status --track production"
    );
}

#[test]
fn rolled_out_is_refused_when_set_is_asked_of_a_completed_release() {
    // Arrange
    let done = release(json!({"status": "completed", "versionCodes": ["2"]}));
    // Act
    let error = rolled_out(&done, Rollout::Set(0.5), "beta").unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[usage] 2 on beta is completed, and rollout set changes only a release that is \
         inProgress or halted — run droidless release status --track beta"
    );
}

#[test]
fn rolled_out_is_refused_when_the_status_is_one_the_change_does_not_list() {
    // Arrange
    let of = |status: &str| {
        release(json!({"status": status, "versionCodes": ["2"], "userFraction": 0.2}))
    };
    // Act
    let refused = [
        rolled_out(&of("draft"), Rollout::Halt, "beta"),
        rolled_out(&of("draft"), Rollout::Resume, "beta"),
        rolled_out(&of("completed"), Rollout::Resume, "beta"),
        rolled_out(
            &release(json!({"versionCodes": ["2"]})),
            Rollout::Complete,
            "beta",
        ),
    ];
    let allowed = [
        rolled_out(&of("completed"), Rollout::Halt, "beta"),
        rolled_out(&of("halted"), Rollout::Complete, "beta"),
        rolled_out(&of("halted"), Rollout::Set(0.4), "beta"),
    ];
    // Assert
    assert!(refused.iter().all(Result::is_err));
    assert!(allowed.iter().all(|result| matches!(result, Ok(Some(_)))));
}
