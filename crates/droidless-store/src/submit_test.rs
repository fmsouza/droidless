use std::path::PathBuf;
use std::sync::Arc;

use droidless_artifact::{
    Attr, BundleInfo, LibraryAlignment, Manifest, PageSize, Sdk, Signer, ZipAlignment,
};
use droidless_core::{Stage, parse_date};
use droidless_http::testing::ScriptedTransport;
use droidless_http::{Method, Response};
use droidless_manifest::ReleaseStatus;
use droidless_play::Play;
use droidless_testkit::sha256_hex;
use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::fixture_test::{PACKAGE, play_over};

const CONTENTS: &[u8] = b"an app bundle";
const EDIT: &str = "/androidpublisher/v3/applications/com.example.app/edits/e1";

fn bundle() -> (TempDir, BundleInfo) {
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join("app.aab");
    std::fs::write(&path, CONTENTS).unwrap();
    let info = BundleInfo {
        path,
        sha256: sha256_hex(CONTENTS),
        modules: vec![String::from("base")],
        manifest: Manifest {
            package: String::from(PACKAGE),
            version_code: Attr::Value(42),
            version_name: Attr::Absent,
            min_sdk: Attr::Value(Sdk::Level(24)),
            target_sdk: Attr::Value(Sdk::Level(36)),
            debuggable: false,
            permissions: Vec::new(),
        },
        abis: vec![String::from("arm64-v8a")],
        page_size: PageSize {
            libraries: vec![LibraryAlignment {
                path: String::from("base/lib/arm64-v8a/libx.so"),
                smallest_align: 16384,
                ok: true,
            }],
            zip: ZipAlignment::Aligned16K,
        },
        signer: Some(Signer {
            certificate_sha256: String::from("AA:BB"),
            files: vec![String::from("META-INF/UPLOAD.SF")],
        }),
    };
    (dir, info)
}

fn options(bundle: &BundleInfo) -> SubmitOptions<'_> {
    SubmitOptions {
        track: "production",
        bundle: Some(bundle),
        version_code: 42,
        wanted: Wanted::new(ReleaseStatus::Completed, None).unwrap(),
        name: None,
        commit: CommitOptions::default(),
        dry_run: false,
        developer: None,
        now: parse_date("2026-12-01").unwrap(),
        workers: 1,
        strict: false,
    }
}

/// Scripts a run up to the release: `releases.list`, the edit, Play's listing, the codes, the
/// production track and the bundles, then the upload.
fn script_until_release(transport: &ScriptedTransport) {
    transport.then_json(200, json!({"releases": []}));
    transport.then_json(200, json!({"id": "e1", "expiryTimeSeconds": "1"}));
    transport.then_json(200, json!({"defaultLanguage": "en-US"}));
    transport.then_json(
        200,
        json!({"listings": [{
            "language": "en-US", "title": "T", "shortDescription": "S", "fullDescription": "F",
        }]}),
    );
    let image = json!({"images": [{"id": "1", "sha256": "ab"}]});
    for answer in [
        json!({"images": [{"id": "1"}, {"id": "2"}]}),
        json!({}),
        json!({}),
        json!({}),
        json!({}),
        image.clone(),
        image,
        json!({}),
    ] {
        transport.then_json(200, answer);
    }
    transport.then_json(
        200,
        json!({"bundles": [{"versionCode": 41, "sha256": "aa"}]}),
    );
    // The APKs, the tracks, the production track, the bundles and, for the upload, the bundles
    // again.
    for _ in 0..5 {
        transport.then_json(200, json!({}));
    }
    transport.then_json(
        200,
        json!({"versionCode": 42, "sha256": sha256_hex(CONTENTS)}),
    );
}

fn refused(transport: &ScriptedTransport, message: &str) {
    transport.then_json(
        400,
        json!({"error": {"code": 400, "message": message, "status": "FAILED_PRECONDITION"}}),
    );
}

fn read_back(transport: &ScriptedTransport) {
    transport.then_json(200, json!({"id": "e1"}));
    transport.then(Response {
        status: 200,
        headers: Vec::new(),
        body: Vec::new(),
    });
}

fn run(play: &Play, options: &SubmitOptions<'_>) -> droidless_core::Result<Submitted> {
    submit(play, PACKAGE, None, None, options, &mut |_: &[Check]| {
        Ok(true)
    })
}

fn deleted(transport: &ScriptedTransport) -> bool {
    transport
        .sent()
        .last()
        .is_some_and(|last| last.method == Method::Delete && last.url.path() == EDIT)
}

#[test]
fn submit_restages_the_commit_to_in_review_when_google_refuses_it_for_the_review() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_until_release(&transport);
    transport.then_json(200, json!({"track": "production"}));
    refused(&transport, "Some changes are in review.");
    read_back(&transport);
    let (_dir, bundle) = bundle();
    // Act
    let error = run(&play, &options(&bundle)).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::InReview, "{error}");
    assert_eq!(error.exit_code(), 22);
    assert!(error.fix().unwrap().contains("--if-in-review cancel"));
    assert!(deleted(&transport));
}

#[test]
fn submit_keeps_the_account_stage_when_another_call_of_the_edit_is_refused() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_until_release(&transport);
    // The release's update is refused, with a text that names the review.
    refused(&transport, "Some changes are in review.");
    read_back(&transport);
    let (_dir, bundle) = bundle();
    // Act
    let error = run(&play, &options(&bundle)).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Account);
    assert_eq!(error.exit_code(), 20);
    assert!(deleted(&transport));
}

#[test]
fn submit_stops_before_the_edit_when_a_release_is_in_review() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    transport.then_json(
        200,
        json!({"releases": [{
            "releaseLifecycleState": "RELEASE_LIFECYCLE_STATE_IN_REVIEW",
            "activeArtifacts": [{"versionCode": 41}],
        }]}),
    );
    let (_dir, bundle) = bundle();
    // Act
    let submitted = run(&play, &options(&bundle)).unwrap();
    // Assert
    assert_eq!(submitted.outcome, Outcome::AlreadyInReview);
    assert!(submitted.checks.is_empty());
    assert!(submitted.sent.is_empty());
    assert_eq!(transport.sent().len(), 2);
}
