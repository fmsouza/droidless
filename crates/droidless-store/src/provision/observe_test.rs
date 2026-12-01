use std::sync::Arc;

use droidless_http::Response;
use droidless_http::testing::ScriptedTransport;
use droidless_manifest::{ClosedTrack, ProjectFile, TesterSet, TestingSection};
use serde_json::json;

use super::*;
use crate::fixture_test::{PACKAGE, play_over, tree};
use crate::provision::DataSafetySeen;

const BASE: &str = "/androidpublisher/v3/applications/com.example.app/edits/e1";

fn project(internal: Option<TesterSet>, closed: &[&str]) -> ProjectFile {
    ProjectFile {
        package: Some(String::from(PACKAGE)),
        testing: Some(TestingSection {
            internal,
            closed: Some(
                closed
                    .iter()
                    .map(|track| ClosedTrack {
                        track: (*track).to_string(),
                        groups: Some(vec![String::from("qa@example.com")]),
                    })
                    .collect(),
            ),
        }),
        ..ProjectFile::default()
    }
}

/// Every request sent but the token's: `<METHOD> <path>`.
fn sent(transport: &ScriptedTransport) -> Vec<String> {
    transport
        .sent()
        .iter()
        .filter(|request| request.url.host() != "oauth2.googleapis.com")
        .map(|request| format!("{} {}", request.method.as_str(), request.url.path()))
        .collect()
}

fn empty(transport: &ScriptedTransport, status: u16) {
    transport.then(Response {
        status,
        headers: Vec::new(),
        body: Vec::new(),
    });
}

#[test]
fn observe_play_is_none_when_google_answers_403() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    transport.then_json(
        403,
        json!({"error": {"code": 403, "message": "The caller does not have permission", "status": "PERMISSION_DENIED"}}),
    );
    // Act
    let seen = observe_play(&play, PACKAGE, None, None, 1).unwrap();
    // Assert
    assert!(seen.is_none());
    assert_eq!(
        sent(&transport),
        vec![String::from(
            "POST /androidpublisher/v3/applications/com.example.app/edits"
        )]
    );
}

#[test]
fn observe_play_is_an_error_when_a_read_inside_the_edit_answers_404() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    transport.then_json(200, json!({"id": "e1", "expiryTimeSeconds": "1"}));
    transport.then_json(404, json!({"error": {"code": 404, "message": "not found"}}));
    empty(&transport, 204);
    // Act
    let seen = observe_play(&play, PACKAGE, None, None, 1);
    // Assert
    let error = seen.unwrap_err();
    assert_eq!(error.status(), Some(404));
}

#[test]
fn observe_play_lists_a_missing_closed_track_when_testers_get_would_answer_404() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    transport.then_json(200, json!({"id": "e1", "expiryTimeSeconds": "1"}));
    transport.then_json(200, json!({"bundles": [{"versionCode": 3}]}));
    transport.then_json(200, json!({"apks": []}));
    transport.then_json(200, json!({"tracks": [{"track": "internal"}]}));
    transport.then_json(200, json!({"googleGroups": ["dev@example.com"]}));
    empty(&transport, 204);
    let file = project(
        Some(TesterSet {
            testers: None,
            groups: Some(vec![String::from("dev@example.com")]),
        }),
        &["alpha"],
    );
    // Act
    let seen = observe_play(&play, PACKAGE, None, Some(&file), 1)
        .unwrap()
        .unwrap();
    // Assert
    assert!(!seen.tracks.contains("alpha"));
    assert!(seen.tracks.contains("internal"));
    assert_eq!(seen.bundles, 1);
    assert_eq!(
        seen.groups["internal"],
        vec![String::from("dev@example.com")]
    );
    assert_eq!(
        sent(&transport),
        vec![
            String::from("POST /androidpublisher/v3/applications/com.example.app/edits"),
            format!("GET {BASE}/bundles"),
            format!("GET {BASE}/apks"),
            format!("GET {BASE}/tracks"),
            format!("GET {BASE}/testers/internal"),
            format!("DELETE {BASE}"),
        ]
    );
}

#[test]
fn observe_play_reads_the_listing_and_the_data_safety_lock_when_play_is_given() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    transport.then_json(200, json!({"id": "e1", "expiryTimeSeconds": "1"}));
    transport.then_json(200, json!({}));
    transport.then_json(200, json!({}));
    transport.then_json(200, json!({"tracks": []}));
    transport.then_json(200, json!({"defaultLanguage": "en-US"}));
    transport.then_json(200, json!({"listings": []}));
    empty(&transport, 204);
    let (_dir, local) = tree(&[("data-safety.csv", b"a,b\n1,2\n")]);
    // Act
    let seen = observe_play(&play, PACKAGE, Some(&local), None, 1)
        .unwrap()
        .unwrap();
    // Assert
    assert!(seen.store_plan.is_some());
    assert_eq!(seen.data_safety, DataSafetySeen::NotSent);
    assert!(
        sent(&transport)
            .iter()
            .any(|call| call == &format!("GET {BASE}/details"))
    );
    assert!(sent(&transport).iter().all(|call| !call.starts_with("PUT")));
}
