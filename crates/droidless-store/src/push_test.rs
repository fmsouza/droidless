use std::sync::Arc;

use droidless_http::testing::ScriptedTransport;
use droidless_http::{Body, Request, Response};
use droidless_manifest::{MediaLock, PlayDir};
use droidless_play::{CommitOptions, Play};
use droidless_testkit::{SequenceRandom, png, sha256_hex};
use serde_json::{Value, json};

use super::*;
#[cfg(unix)]
use crate::fixture_test::runs_as_root;
use crate::fixture_test::{PACKAGE, play_over, tree};
use crate::plan::Action;

const BASE: &str = "/androidpublisher/v3/applications/com.example.app";
const EDIT: &str = "/androidpublisher/v3/applications/com.example.app/edits/e1";
const COMMIT: &str = "POST /androidpublisher/v3/applications/com.example.app/edits/e1:commit?changesInReviewBehavior=ERROR_IF_IN_REVIEW";
const PHONE: &str = "listings/en-US/screenshots/phoneScreenshots";

fn options(only: &[&str]) -> PushOptions {
    let names: Vec<String> = only.iter().map(|name| (*name).to_string()).collect();
    PushOptions {
        parts: Parts::only(&names).unwrap(),
        prune: false,
        dry_run: false,
        commit: CommitOptions::default(),
        workers: 1,
    }
}

/// Every request that is not a read of Play's listing, as `METHOD path?query`.
fn writes(transport: &ScriptedTransport) -> Vec<String> {
    transport
        .sent()
        .iter()
        .filter(|request| {
            request.method.as_str() != "GET" && request.url.path().contains("/applications/")
        })
        .map(|request| match request.url.query() {
            Some(query) => format!("{} {}?{query}", request.method.as_str(), request.url.path()),
            None => format!("{} {}", request.method.as_str(), request.url.path()),
        })
        .collect()
}

fn reads(transport: &ScriptedTransport) -> Vec<String> {
    transport
        .sent()
        .iter()
        .filter(|request| {
            request.method.as_str() == "GET" && request.url.path().contains("/applications/")
        })
        .map(|request| request.url.path().to_string())
        .collect()
}

fn uploads(transport: &ScriptedTransport) -> Vec<Request> {
    transport
        .sent()
        .into_iter()
        .filter(|request| request.url.path().starts_with("/upload/"))
        .collect()
}

fn empty_answer(transport: &ScriptedTransport) {
    transport.then(Response {
        status: 200,
        headers: Vec::new(),
        body: Vec::new(),
    });
}

/// The answers of an edit opened and read: `edits.insert`, `details.get`, `listings.list`, and
/// `images` image lists.
fn script_read(transport: &ScriptedTransport, listings: Value, images: &[Value]) {
    transport.then_json(200, json!({"id": "e1", "expiryTimeSeconds": "1"}));
    transport.then_json(200, json!({"defaultLanguage": "en-US"}));
    transport.then_json(200, listings);
    for answer in images {
        transport.then_json(200, answer.clone());
    }
}

fn run(
    play: &Play,
    local: &PlayDir,
    options: &PushOptions,
    approve: &mut dyn FnMut(&StorePlan) -> Result<bool>,
) -> Result<Pushed> {
    push(
        play,
        PACKAGE,
        local,
        options,
        approve,
        &SequenceRandom::new(),
        None,
    )
}

fn yes(_plan: &StorePlan) -> Result<bool> {
    Ok(true)
}

fn shot(seed: u8) -> Vec<u8> {
    png(1080, 1920, false, seed)
}

fn hash(seed: u8) -> String {
    sha256_hex(&shot(seed))
}

fn phone_files(seeds: &[u8]) -> Vec<(String, Vec<u8>)> {
    seeds
        .iter()
        .enumerate()
        .map(|(index, seed)| (format!("{PHONE}/{:02}-s.png", index + 1), shot(*seed)))
        .collect()
}

fn local_with(files: &[(String, Vec<u8>)]) -> (tempfile::TempDir, PlayDir) {
    let borrowed: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    tree(&borrowed)
}

/// Eight image answers for one locale; the phone screenshots hold `phone`.
fn locale_images(phone: &[String]) -> Vec<Value> {
    let phone: Vec<Value> = phone
        .iter()
        .enumerate()
        .map(|(index, hash)| json!({"id": format!("p{index}"), "sha256": hash}))
        .collect();
    let mut answers = vec![json!({"images": phone})];
    answers.extend((0..7).map(|_| json!({})));
    answers
}

fn uploaded(seed: u8) -> Value {
    json!({"image": {"id": "n", "sha256": hash(seed)}})
}

#[test]
fn push_commits_nothing_and_deletes_the_edit_when_play_matches() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_read(
        &transport,
        json!({"listings": [{"language": "de-DE", "title": "T"}]}),
        &[],
    );
    empty_answer(&transport);
    let (_dir, local) = tree(&[("listings/de-DE/title.txt", b"T\n")]);
    let mut asked = 0;
    let mut approve = |_: &StorePlan| {
        asked += 1;
        Ok(true)
    };
    // Act
    let pushed = run(&play, &local, &options(&["text"]), &mut approve).unwrap();
    // Assert
    assert!(pushed.plan.is_empty());
    assert!(!pushed.committed);
    assert_eq!(asked, 0);
    assert_eq!(
        writes(&transport).last().map(String::as_str),
        Some(&*format!("DELETE {EDIT}"))
    );
    assert!(
        writes(&transport)
            .iter()
            .all(|call| !call.contains(":commit"))
    );
}

#[test]
fn push_puts_the_listing_then_commits_when_a_description_changed() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_read(
        &transport,
        json!({"listings": [{"language": "de-DE", "title": "T"}]}),
        &[],
    );
    transport.then_json(200, json!({"language": "de-DE"}));
    transport.then_json(200, json!({"id": "e1"}));
    let (_dir, local) = tree(&[("listings/de-DE/full_description.txt", b"Hallo\n")]);
    // Act
    let pushed = run(&play, &local, &options(&["text"]), &mut yes).unwrap();
    // Assert
    assert!(pushed.committed);
    assert_eq!(
        writes(&transport)[1..],
        [format!("PUT {EDIT}/listings/de-DE"), COMMIT.to_string()]
    );
}

#[test]
fn push_replaces_a_screenshot_group_in_file_order_when_one_changed() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_read(
        &transport,
        json!({"listings": [{"language": "en-US", "title": "T"}]}),
        &locale_images(&[hash(9)]),
    );
    transport.then_json(200, json!({}));
    transport.then_json(200, uploaded(1));
    transport.then_json(200, uploaded(2));
    transport.then_json(200, json!({"id": "e1"}));
    let (_dir, local) = local_with(&phone_files(&[1, 2]));
    // Act
    let pushed = run(&play, &local, &options(&["media"]), &mut yes).unwrap();
    // Assert
    assert_eq!(pushed.uploaded, 2);
    assert!(pushed.committed);
    assert_eq!(
        writes(&transport)[1..],
        [
            format!("DELETE {EDIT}/listings/en-US/phoneScreenshots"),
            format!("POST /upload{EDIT}/listings/en-US/phoneScreenshots?uploadType=media"),
            format!("POST /upload{EDIT}/listings/en-US/phoneScreenshots?uploadType=media"),
            COMMIT.to_string(),
        ]
    );
    let sent: Vec<(String, Vec<u8>)> = uploads(&transport)
        .into_iter()
        .map(|request| match request.body {
            Body::Bytes {
                content_type,
                bytes,
            } => (content_type, bytes),
            other => panic!("not a file: {other:?}"),
        })
        .collect();
    assert_eq!(
        sent,
        [
            ("image/png".to_string(), shot(1)),
            ("image/png".to_string(), shot(2))
        ]
    );
}

#[test]
fn push_records_plays_hash_in_the_media_lock_when_play_answers_another() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let play_hash = "ab".repeat(32);
    script_read(
        &transport,
        json!({"listings": [{"language": "en-US", "title": "T"}]}),
        &locale_images(&[]),
    );
    transport.then_json(
        200,
        json!({"image": {"id": "n", "sha256": play_hash.to_uppercase()}}),
    );
    transport.then_json(200, json!({"id": "e1"}));
    let (dir, local) = local_with(&phone_files(&[1]));
    // Act
    let pushed = run(&play, &local, &options(&["media"]), &mut yes).unwrap();
    // Assert
    assert!(pushed.committed);
    let lock = std::fs::read_to_string(dir.path().join("play/media.lock")).unwrap();
    let parsed = MediaLock::parse(&lock, "play/media.lock").unwrap();
    assert_eq!(parsed.play_hash(&hash(1)), play_hash);
    assert!(lock.contains(&format!("{} {play_hash}\n", hash(1))));
}

#[test]
fn push_writes_no_media_lock_when_plays_hash_equals_the_files() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_read(
        &transport,
        json!({"listings": [{"language": "en-US", "title": "T"}]}),
        &locale_images(&[]),
    );
    transport.then_json(200, uploaded(1));
    transport.then_json(200, json!({"id": "e1"}));
    let (dir, local) = local_with(&phone_files(&[1]));
    // Act
    let pushed = run(&play, &local, &options(&["media"]), &mut yes).unwrap();
    // Assert
    assert!(pushed.committed);
    assert_eq!(pushed.uploaded, 1);
    assert!(pushed.warnings.is_empty());
    assert!(!dir.path().join("play/media.lock").exists());
}

#[test]
fn push_warns_and_keeps_going_when_play_gives_no_hash_for_an_upload() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_read(
        &transport,
        json!({"listings": [{"language": "en-US", "title": "T"}]}),
        &locale_images(&[]),
    );
    transport.then_json(200, json!({"image": {"id": "n"}}));
    transport.then_json(200, json!({"id": "e1"}));
    let (dir, local) = local_with(&phone_files(&[1]));
    // Act
    let pushed = run(&play, &local, &options(&["media"]), &mut yes).unwrap();
    // Assert
    assert!(pushed.committed);
    assert_eq!(
        pushed.warnings,
        [
            "Play gave no SHA-256 for play/listings/en-US/screenshots/phoneScreenshots/01-s.png; the next push may send it again"
        ]
    );
    assert!(!dir.path().join("play/media.lock").exists());
}

#[test]
fn push_drops_lock_entries_of_files_play_no_longer_holds_when_it_commits() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_read(
        &transport,
        json!({"listings": [{"language": "en-US", "title": "T"}]}),
        &locale_images(&[]),
    );
    transport.then_json(200, uploaded(1));
    transport.then_json(200, json!({"id": "e1"}));
    let stale = format!("{} {}\n", "cd".repeat(32), "ef".repeat(32));
    let mut files = phone_files(&[1]);
    files.push(("media.lock".to_string(), stale.into_bytes()));
    let (dir, local) = local_with(&files);
    // Act
    let pushed = run(&play, &local, &options(&["media"]), &mut yes).unwrap();
    // Assert
    assert!(pushed.committed);
    assert!(!dir.path().join("play/media.lock").exists());
}

#[test]
fn push_asks_before_deleting_and_sends_nothing_when_declined() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_read(
        &transport,
        json!({"listings": [{"language": "en-US", "title": "T"}, {"language": "fr-FR", "title": "F"}]}),
        &[],
    );
    empty_answer(&transport);
    let (dir, local) = tree(&[
        ("listings/en-US/title.txt", b"T\n"),
        ("data-safety.csv", b"a,b\n"),
    ]);
    let mut options = options(&["text", "data-safety"]);
    options.prune = true;
    let mut deletions = None;
    let mut approve = |plan: &StorePlan| {
        deletions = Some(plan.deletions());
        Ok(false)
    };
    // Act
    let pushed = run(&play, &local, &options, &mut approve).unwrap();
    // Assert
    assert!(pushed.declined);
    assert!(!pushed.committed);
    assert_eq!(deletions, Some(1));
    assert_eq!(pushed.plan.changes.len(), 2);
    let sent = writes(&transport);
    assert!(sent.iter().all(|call| !call.contains("fr-FR")));
    assert!(sent.iter().all(|call| !call.contains("dataSafety")));
    assert!(!pushed.data_safety_sent);
    assert!(!dir.path().join("play/data-safety.lock").exists());
    assert_eq!(
        sent.last().map(String::as_str),
        Some(&*format!("DELETE {EDIT}"))
    );
}

#[test]
fn push_reads_only_when_dry_run() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_read(
        &transport,
        json!({"listings": [{"language": "de-DE", "title": "T"}]}),
        &[],
    );
    empty_answer(&transport);
    let (_dir, local) = tree(&[
        ("listings/de-DE/full_description.txt", b"Hallo\n"),
        ("data-safety.csv", b"a,b\n"),
    ]);
    let mut options = options(&["text", "data-safety"]);
    options.dry_run = true;
    let mut asked = 0;
    let mut approve = |_: &StorePlan| {
        asked += 1;
        Ok(true)
    };
    // Act
    let pushed = run(&play, &local, &options, &mut approve).unwrap();
    // Assert
    assert_eq!(pushed.plan.changes[0].fields[0].name, "fullDescription");
    assert!(!pushed.committed);
    assert!(!pushed.data_safety_sent);
    assert_eq!(asked, 0);
    assert_eq!(
        writes(&transport),
        [format!("POST {BASE}/edits"), format!("DELETE {EDIT}")]
    );
}

#[test]
fn push_sends_data_safety_after_the_commit_when_the_csv_changed() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_read(
        &transport,
        json!({"listings": [{"language": "de-DE", "title": "T"}]}),
        &[],
    );
    transport.then_json(200, json!({"language": "de-DE"}));
    transport.then_json(200, json!({"id": "e1"}));
    transport.then_json(200, json!({}));
    let csv = "\u{feff}a,b\r\n";
    let (dir, local) = tree(&[
        ("listings/de-DE/full_description.txt", b"Hallo\n"),
        ("data-safety.csv", csv.as_bytes()),
    ]);
    // Act
    let pushed = run(&play, &local, &options(&["text", "data-safety"]), &mut yes).unwrap();
    // Assert
    assert!(pushed.committed);
    assert!(pushed.data_safety_sent);
    let sent = writes(&transport);
    assert_eq!(sent[sent.len() - 2], COMMIT);
    assert_eq!(sent[sent.len() - 1], format!("POST {BASE}/dataSafety"));
    let request = transport.sent().pop().unwrap();
    let Body::Json(sent_body) = request.body else {
        panic!("not JSON");
    };
    assert_eq!(sent_body, json!({"safetyLabels": csv}));
    let lock = std::fs::read_to_string(dir.path().join("play/data-safety.lock")).unwrap();
    assert_eq!(lock, format!("{}\n", sha256_hex(csv.as_bytes())));
}

#[test]
fn push_opens_no_edit_when_only_data_safety_is_asked() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    transport.then_json(200, json!({}));
    let (_dir, local) = tree(&[("data-safety.csv", b"a,b\n")]);
    // Act
    let pushed = run(&play, &local, &options(&["data-safety"]), &mut yes).unwrap();
    // Assert
    assert!(pushed.data_safety_sent);
    assert!(!pushed.committed);
    assert_eq!(writes(&transport), [format!("POST {BASE}/dataSafety")]);
    assert!(reads(&transport).is_empty());
}

#[test]
fn push_names_the_commit_when_data_safety_fails_after_it() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_read(
        &transport,
        json!({"listings": [{"language": "de-DE", "title": "T"}]}),
        &[],
    );
    transport.then_json(200, json!({"language": "de-DE"}));
    transport.then_json(200, json!({"id": "e1"}));
    transport.then_json(
        400,
        json!({"error": {"code": 400, "message": "bad csv", "status": "INVALID_ARGUMENT"}}),
    );
    let (_dir, local) = tree(&[
        ("listings/de-DE/full_description.txt", b"Hallo\n"),
        ("data-safety.csv", b"a,b\n"),
    ]);
    // Act
    let error = run(&play, &local, &options(&["text", "data-safety"]), &mut yes).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert!(error.cause().starts_with("the listing was committed, but "));
    assert_eq!(
        error.fix(),
        Some("fix play/data-safety.csv, then run droidless store data-safety push")
    );
}

#[test]
fn push_treats_a_400_as_refused_when_the_cause_text_says_nothing_of_it() {
    // Arrange
    let refused = Error::new(Stage::Account, "Google found the form wrong").with_status(400);
    let unread = Error::new(Stage::Account, "Google found the form wrong");
    // Act
    let (with_status, without) = (
        was_refused_as_wrong(&refused),
        was_refused_as_wrong(&unread),
    );
    let fix = form_failed_after_commit(&refused, false);
    // Assert
    assert!(with_status);
    assert!(!without);
    assert_eq!(
        fix.fix(),
        Some("fix play/data-safety.csv, then run droidless store data-safety push")
    );
}

#[test]
fn push_tells_to_rerun_data_safety_when_it_fails_after_the_commit_for_another_cause() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_read(
        &transport,
        json!({"listings": [{"language": "de-DE", "title": "T"}]}),
        &[],
    );
    transport.then_json(200, json!({"language": "de-DE"}));
    transport.then_json(200, json!({"id": "e1"}));
    transport.then_json(
        403,
        json!({"error": {"code": 403, "message": "no", "status": "PERMISSION_DENIED"}}),
    );
    let (_dir, local) = tree(&[
        ("listings/de-DE/full_description.txt", b"Hallo\n"),
        ("data-safety.csv", b"a,b\n"),
    ]);
    // Act
    let error = run(&play, &local, &options(&["text", "data-safety"]), &mut yes).unwrap_err();
    // Assert
    assert!(error.cause().starts_with("the listing was committed, but "));
    let fix = error.fix().unwrap();
    assert!(fix.contains("droidless store data-safety push"), "{fix}");
    assert!(!fix.contains("fix play/data-safety.csv"), "{fix}");
    assert_eq!(error.to_string().matches(" — ").count(), 1);
}

#[cfg(unix)]
#[test]
fn push_says_plays_form_was_accepted_when_only_its_lock_cannot_be_written() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_read(
        &transport,
        json!({"listings": [{"language": "de-DE", "title": "T"}]}),
        &[],
    );
    transport.then_json(200, json!({"language": "de-DE"}));
    transport.then_json(200, json!({"id": "e1"}));
    transport.then_json(200, json!({}));
    let (dir, local) = tree(&[
        ("listings/de-DE/full_description.txt", b"Hallo\n"),
        ("data-safety.csv", b"a,b\n"),
    ]);
    if runs_as_root(dir.path()) {
        return;
    }
    let root = dir.path().join("play");
    let locked = droidless_testkit::ModeGuard::set(&root, 0o500);
    // Act
    let result = run(&play, &local, &options(&["text", "data-safety"]), &mut yes);
    // Assert
    drop(locked);
    let error = result.unwrap_err();
    assert_eq!(error.exit_code(), 10);
    assert!(
        error.cause().starts_with(
            "the listing was committed and Google accepted the data safety form, but play/data-safety.lock could not be written"
        ),
        "{error}"
    );
    assert!(error.fix().unwrap().contains("make play/ writable"));
    assert_eq!(error.to_string().matches(" — ").count(), 1);
    assert!(writes(&transport).contains(&format!("POST {BASE}/dataSafety")));
}

#[cfg(unix)]
#[test]
fn send_data_safety_says_google_took_the_form_when_only_its_lock_cannot_be_written() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    transport.then_json(200, json!({}));
    let (dir, local) = tree(&[("data-safety.csv", b"a,b\n")]);
    if runs_as_root(dir.path()) {
        return;
    }
    let root = dir.path().join("play");
    let locked = droidless_testkit::ModeGuard::set(&root, 0o500);
    // Act
    let result = send_data_safety(&play, PACKAGE, &local, &SequenceRandom::new());
    // Assert
    drop(locked);
    let error = result.unwrap_err();
    assert_eq!(error.exit_code(), 10);
    assert!(
        error.cause().starts_with(
            "Google accepted the data safety form, but play/data-safety.lock could not be written"
        ),
        "{error}"
    );
    assert!(error.fix().unwrap().contains("make play/ writable"));
    assert_eq!(error.to_string().matches(" — ").count(), 1);
}

#[cfg(unix)]
#[test]
fn push_says_the_listing_was_committed_when_the_media_lock_cannot_be_written() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_read(
        &transport,
        json!({"listings": [{"language": "en-US", "title": "T"}]}),
        &locale_images(&[]),
    );
    transport.then_json(
        200,
        json!({"image": {"id": "n", "sha256": "ab".repeat(32)}}),
    );
    transport.then_json(200, json!({"id": "e1"}));
    let mut files = phone_files(&[1]);
    files.push(("data-safety.csv".to_string(), b"a,b\n".to_vec()));
    let (dir, local) = local_with(&files);
    if runs_as_root(dir.path()) {
        return;
    }
    let root = dir.path().join("play");
    let locked = droidless_testkit::ModeGuard::set(&root, 0o500);
    // Act
    let result = run(&play, &local, &options(&["media", "data-safety"]), &mut yes);
    // Assert
    drop(locked);
    let error = result.unwrap_err();
    assert_eq!(error.exit_code(), 10);
    assert!(
        error
            .cause()
            .starts_with("the listing was committed, but play/media.lock could not be written"),
        "{error}"
    );
    assert!(error.cause().contains("the data safety form was not sent"));
    assert!(error.fix().unwrap().contains("make play/ writable"));
    assert_eq!(error.to_string().matches(" — ").count(), 1);
    let sent = writes(&transport);
    assert!(sent.contains(&COMMIT.to_string()));
    assert!(sent.iter().all(|call| !call.contains("dataSafety")));
}

#[test]
fn push_deletes_the_edit_and_writes_no_lock_when_the_second_upload_fails() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_read(
        &transport,
        json!({"listings": [{"language": "en-US", "title": "T"}]}),
        &locale_images(&[]),
    );
    // Play re-encoded the first file, so a lock entry would exist had the push gone on.
    transport.then_json(
        200,
        json!({"image": {"id": "n", "sha256": "ab".repeat(32)}}),
    );
    transport.then_json(
        400,
        json!({"error": {"code": 400, "message": "bad image", "status": "INVALID_ARGUMENT"}}),
    );
    empty_answer(&transport);
    let (dir, local) = local_with(&phone_files(&[1, 2]));
    // Act
    let error = run(&play, &local, &options(&["media"]), &mut yes).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(uploads(&transport).len(), 2);
    let sent = writes(&transport);
    assert_eq!(
        sent.last().map(String::as_str),
        Some(&*format!("DELETE {EDIT}"))
    );
    assert!(sent.iter().all(|call| !call.contains(":commit")));
    assert!(!dir.path().join("play/media.lock").exists());
}

#[test]
fn push_reads_no_images_of_a_language_only_play_has_when_not_pruning() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_read(
        &transport,
        json!({"listings": [{"language": "en-US"}, {"language": "fr-FR"}]}),
        &locale_images(&[hash(9)]),
    );
    empty_answer(&transport);
    let mut files = phone_files(&[1]);
    files.push((
        "listings/de-DE/screenshots/phoneScreenshots/01-s.png".to_string(),
        shot(3),
    ));
    let (_dir, local) = local_with(&files);
    let mut options = options(&["media"]);
    options.dry_run = true;
    // Act
    let pushed = run(&play, &local, &options, &mut yes).unwrap();
    // Assert
    let image_reads: Vec<String> = reads(&transport)
        .into_iter()
        .filter(|path| path.contains("/listings/") && path.matches('/').count() > 8)
        .collect();
    assert_eq!(image_reads.len(), 8);
    assert!(
        image_reads.iter().all(|path| !path.contains("/fr-FR/")),
        "{image_reads:?}"
    );
    assert!(image_reads[0].ends_with("/listings/en-US/phoneScreenshots"));
    let en = pushed
        .plan
        .changes
        .iter()
        .find(|change| change.subject == PHONE)
        .unwrap();
    assert_eq!(en.action, Action::Update);
}

#[test]
fn push_reads_images_of_every_local_and_remote_locale_when_media_is_asked() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let mut answers = locale_images(&[hash(9)]);
    let fr = locale_images(&[]);
    answers.extend(fr);
    script_read(
        &transport,
        json!({"listings": [{"language": "en-US"}, {"language": "fr-FR"}]}),
        &answers,
    );
    empty_answer(&transport);
    let mut files = phone_files(&[1]);
    files.push((
        "listings/de-DE/screenshots/phoneScreenshots/01-s.png".to_string(),
        shot(3),
    ));
    let (_dir, local) = local_with(&files);
    let mut options = options(&["media"]);
    options.dry_run = true;
    options.prune = true;
    // Act
    let pushed = run(&play, &local, &options, &mut yes).unwrap();
    // Assert
    let image_reads: Vec<String> = reads(&transport)
        .into_iter()
        .filter(|path| path.contains("/listings/") && path.matches('/').count() > 8)
        .collect();
    assert_eq!(image_reads.len(), 16);
    assert!(image_reads[0].ends_with("/listings/en-US/phoneScreenshots"));
    assert!(image_reads[8].ends_with("/listings/fr-FR/phoneScreenshots"));
    let en = pushed
        .plan
        .changes
        .iter()
        .find(|change| change.subject == PHONE)
        .unwrap();
    assert_eq!(en.action, Action::Update);
    assert!(matches!(
        pushed.plan.steps.as_slice(),
        [
            Step::ReplaceImages { clear: true, .. },
            Step::ReplaceImages { clear: false, .. }
        ] | [
            Step::ReplaceImages { clear: false, .. },
            Step::ReplaceImages { clear: true, .. }
        ]
    ));
    assert!(pushed.plan.remote_only.is_empty());
}

#[test]
fn push_opens_no_edit_when_a_catalog_body_does_not_fit_the_schema() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    transport.then_json(200, json!({}));
    let pro = crate::fixture_test::pro_file("ACTIVE", "4.99 USD").replacen(
        "newSubscriberAvailability: true\n        price",
        "newSubscriberAvailability: \"yes\"\n        price",
        1,
    );
    let (_dir, local) = crate::fixture_test::catalog_tree(&[
        ("listings/en-US/title.txt", "Droidless\n"),
        ("subscriptions/pro.yml", &pro),
    ]);
    // Act
    let error = run(
        &play,
        &local,
        &options(&["text", "subscriptions"]),
        &mut yes,
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.stage(), droidless_core::Stage::Listing);
    assert!(
        error
            .cause()
            .starts_with("play/subscriptions/pro.yml does not fit Google's Subscription: "),
        "{error}"
    );
    assert_eq!(
        reads(&transport),
        [format!("{BASE}/subscriptions")],
        "the catalog is read, nothing else"
    );
    assert!(writes(&transport).is_empty());
}

/// As [`local_with`], with `pro`'s subscription file and the catalog files read.
fn with_pro(files: &[(String, Vec<u8>)]) -> (tempfile::TempDir, PlayDir) {
    let mut files = files.to_vec();
    files.push((
        "subscriptions/pro.yml".to_string(),
        crate::fixture_test::pro_file("ACTIVE", "4.99 USD").into_bytes(),
    ));
    let (dir, _) = local_with(&files);
    let local = droidless_manifest::load_for(&dir.path().join("play"), &Parts::all())
        .unwrap()
        .unwrap();
    (dir, local)
}

#[cfg(unix)]
#[test]
fn push_says_the_catalog_was_not_sent_when_the_media_lock_fails_after_the_commit() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    transport.then_json(200, json!({}));
    script_read(
        &transport,
        json!({"listings": [{"language": "en-US", "title": "T"}]}),
        &locale_images(&[]),
    );
    transport.then_json(
        200,
        json!({"image": {"id": "n", "sha256": "ab".repeat(32)}}),
    );
    transport.then_json(200, json!({"id": "e1"}));
    let (dir, local) = with_pro(&phone_files(&[1]));
    if runs_as_root(dir.path()) {
        return;
    }
    let locked = droidless_testkit::ModeGuard::set(&dir.path().join("play"), 0o500);
    // Act
    let result = run(
        &play,
        &local,
        &options(&["media", "subscriptions"]),
        &mut yes,
    );
    // Assert
    drop(locked);
    let error = result.unwrap_err();
    assert_eq!(error.exit_code(), 10);
    assert!(
        error
            .cause()
            .ends_with("; products and subscriptions were not sent"),
        "{error}"
    );
    assert_eq!(
        error.fix(),
        Some("make play/ writable, then run droidless store push again")
    );
    let sent = writes(&transport);
    assert!(sent.contains(&COMMIT.to_string()));
    assert!(
        sent.iter().all(|call| !call.starts_with("PATCH")),
        "{sent:?}"
    );
}

#[cfg(unix)]
#[test]
fn push_says_the_catalog_was_not_sent_when_the_form_lock_cannot_be_written() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    transport.then_json(200, json!({}));
    transport.then_json(200, json!({}));
    let (dir, local) = with_pro(&[("data-safety.csv".to_string(), b"a,b\n".to_vec())]);
    if runs_as_root(dir.path()) {
        return;
    }
    let locked = droidless_testkit::ModeGuard::set(&dir.path().join("play"), 0o500);
    // Act
    let result = run(
        &play,
        &local,
        &options(&["data-safety", "subscriptions"]),
        &mut yes,
    );
    // Assert
    drop(locked);
    let error = result.unwrap_err();
    assert_eq!(error.exit_code(), 10);
    assert!(
        error.cause().starts_with(
            "Google accepted the data safety form, but play/data-safety.lock could not be written"
        ),
        "{error}"
    );
    assert!(
        error
            .cause()
            .ends_with("; products and subscriptions were not sent"),
        "{error}"
    );
    assert_eq!(
        error.fix(),
        Some(
            "make play/ writable, then run droidless store data-safety push, then run droidless store push --only products,subscriptions"
        )
    );
    assert_eq!(error.to_string().matches(" — ").count(), 1);
    let sent = writes(&transport);
    assert!(sent.contains(&format!("POST {BASE}/dataSafety")));
    assert!(
        sent.iter().all(|call| !call.starts_with("PATCH")),
        "{sent:?}"
    );
}

#[test]
fn push_says_the_catalog_was_not_sent_when_google_refuses_the_form_before_any_commit() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    transport.then_json(200, json!({}));
    transport.then_json(
        400,
        json!({"error": {"code": 400, "message": "bad form", "status": "INVALID_ARGUMENT"}}),
    );
    let (_dir, local) = with_pro(&[("data-safety.csv".to_string(), b"a,b\n".to_vec())]);
    // Act
    let result = run(
        &play,
        &local,
        &options(&["data-safety", "subscriptions"]),
        &mut yes,
    );
    // Assert
    let error = result.unwrap_err();
    assert_eq!(error.status(), Some(400));
    assert!(
        error
            .cause()
            .ends_with("; products and subscriptions were not sent"),
        "{error}"
    );
    assert_eq!(error.to_string().matches(" — ").count(), 1, "{error}");
    let sent = writes(&transport);
    assert!(
        sent.iter().all(|call| !call.starts_with("PATCH")),
        "{sent:?}"
    );
}
