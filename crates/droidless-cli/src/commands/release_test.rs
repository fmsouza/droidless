use std::path::Path;

use droidless_http::Body;
use serde_json::{Value, json};

use crate::home::{Home, Ran};

const APP: &str = "com.example.app";
const EDITS: &str = "/androidpublisher/v3/applications/com.example.app/edits";
const COMMIT: &str = "e1:commit?changesInReviewBehavior=ERROR_IF_IN_REVIEW";

fn run(home: &Home, args: &[&str]) -> Ran {
    home.run(args, false)
}

fn path(file: &Path) -> String {
    file.display().to_string()
}

/// The body of the one `PUT` the run sent.
fn put(home: &Home) -> Value {
    let sent = home.transport.sent();
    let request = sent
        .iter()
        .find(|request| request.method.as_str() == "PUT")
        .unwrap();
    match &request.body {
        Body::Json(value) => value.clone(),
        other => panic!("not a JSON body: {other:?}"),
    }
}

/// Scripts the three reads of `codes_on_play`: the bundles, the APKs and the tracks.
fn script_codes(home: &Home, bundles: &[u32]) {
    let listed: Vec<Value> = bundles
        .iter()
        .map(|code| json!({"versionCode": code}))
        .collect();
    home.answer(200, json!({"bundles": listed}));
    home.answer(200, json!({}));
    home.answer(200, json!({}));
}

/// Scripts the read-back and the deletion that follow a failed change.
fn script_failure(home: &Home) {
    home.answer(200, json!({"id": "e1"}));
    home.empty(200);
}

fn release(status: &str, codes: &[&str], text: &str) -> Value {
    json!({
        "name": "Spring", "status": status, "versionCodes": codes,
        "releaseNotes": [{"language": "en-US", "text": text}],
    })
}

#[test]
fn release_create_writes_one_release_with_the_notes_when_codes_are_on_play() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[("play/release-notes/en-US.txt", b"Fixes\n")]);
    home.edit("e1");
    script_codes(&home, &[41, 42]);
    home.answer(200, json!({"track": "alpha"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(
        &home,
        &[
            "release",
            "create",
            "--version-code",
            "41",
            "--version-code",
            "42",
            "--track",
            "alpha",
            "--name",
            "Spring",
            "--app",
            APP,
            "--project",
            &path(&project),
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/bundles"),
            format!("GET {EDITS}/e1/apks"),
            format!("GET {EDITS}/e1/tracks"),
            format!("PUT {EDITS}/e1/tracks/alpha"),
            format!("POST {EDITS}/{COMMIT}"),
        ]
    );
    let sent = json!({
        "name": "Spring", "status": "completed", "versionCodes": ["41", "42"],
        "releaseNotes": [{"language": "en-US", "text": "Fixes"}],
    });
    assert_eq!(put(&home), json!({"track": "alpha", "releases": [sent]}));
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP, "track": "alpha", "release": sent,
            "changed": true, "committed": true, "dryRun": false,
        })
    );
}

#[test]
fn release_create_says_what_it_released_when_it_commits() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.edit("e1");
    script_codes(&home, &[42]);
    home.answer(200, json!({"track": "internal"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(
        &home,
        &["release", "create", "--version-code", "42", "--app", APP],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "Released 42 on internal (completed).\n");
}

#[test]
fn release_create_is_exit_20_when_a_code_is_not_on_play() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.edit("e1");
    script_codes(&home, &[41]);
    script_failure(&home);
    // Act
    let ran = run(
        &home,
        &["release", "create", "--version-code", "43", "--app", APP],
    );
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[account] version code 43 is not on Play for com.example.app \
             — upload it first with droidless upload <file>"
        ),
        "{}",
        ran.messages
    );
    assert!(home.calls().iter().all(|call| !call.starts_with("PUT")));
}

#[test]
fn release_create_is_exit_64_before_any_token_when_fraction_comes_without_in_progress() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(
        &home,
        &[
            "release",
            "create",
            "--version-code",
            "42",
            "--fraction",
            "0.5",
            "--app",
            APP,
        ],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("a fraction of 0.5 comes with the status completed"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn release_create_is_exit_64_when_the_track_is_production() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(
        &home,
        &[
            "release",
            "create",
            "--version-code",
            "42",
            "--track",
            "production",
            "--app",
            APP,
        ],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("a production release goes through the pre-flight"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn release_create_sends_nothing_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.edit("e1");
    script_codes(&home, &[42]);
    home.empty(200);
    // Act
    let ran = run(
        &home,
        &[
            "release",
            "create",
            "--version-code",
            "42",
            "--app",
            APP,
            "--dry-run",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.calls().iter().all(|call| !call.starts_with("PUT")));
    assert_eq!(home.calls().last().unwrap(), &format!("DELETE {EDITS}/e1"));
    let document = ran.json();
    assert_eq!(document["dryRun"], true);
    assert_eq!(document["committed"], false);
}

#[test]
fn release_promote_copies_codes_name_and_notes_when_promoting_to_alpha() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.edit("e1");
    home.answer(
        200,
        json!({"track": "internal", "releases": [release("completed", &["42"], "Fixes")]}),
    );
    home.answer(200, json!({"track": "alpha"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(
        &home,
        &[
            "release",
            "promote",
            "--from",
            "internal",
            "--to",
            "alpha",
            "--status",
            "inProgress",
            "--fraction",
            "0.2",
            "--app",
            APP,
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/tracks/internal"),
            format!("PUT {EDITS}/e1/tracks/alpha"),
            format!("POST {EDITS}/{COMMIT}"),
        ]
    );
    let sent = json!({
        "name": "Spring", "status": "inProgress", "userFraction": 0.2, "versionCodes": ["42"],
        "releaseNotes": [{"language": "en-US", "text": "Fixes"}],
    });
    assert_eq!(put(&home), json!({"track": "alpha", "releases": [sent]}));
    let document = ran.json();
    assert_eq!(document["from"], "internal");
    assert_eq!(document["track"], "alpha");
    assert_eq!(document["release"], sent);
    assert_eq!(document["changed"], true);
}

#[test]
fn release_promote_says_what_it_promoted_when_it_commits() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.edit("e1");
    home.answer(
        200,
        json!({"track": "internal", "releases": [release("inProgress", &["42"], "Fixes")]}),
    );
    home.answer(200, json!({"track": "alpha"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(
        &home,
        &[
            "release", "promote", "--from", "internal", "--to", "alpha", "--app", APP,
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "Promoted 42 from internal to alpha (completed).\n");
}

#[test]
fn release_promote_is_exit_64_when_the_target_is_production() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(
        &home,
        &[
            "release",
            "promote",
            "--from",
            "beta",
            "--to",
            "production",
            "--app",
            APP,
        ],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("a production release goes through the pre-flight"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn release_promote_asks_for_a_version_code_when_the_source_has_two_releases() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.edit("e1");
    home.answer(
        200,
        json!({"track": "internal", "releases": [
            release("completed", &["41"], "Old"),
            release("inProgress", &["42"], "New"),
        ]}),
    );
    script_failure(&home);
    // Act
    let ran = run(
        &home,
        &[
            "release", "promote", "--from", "internal", "--to", "alpha", "--app", APP,
        ],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains("holds 2 releases that")
            && ran.messages.contains("pass --version-code"),
        "{}",
        ran.messages
    );
    assert!(home.calls().iter().all(|call| !call.starts_with("PUT")));
}

#[test]
fn release_notes_replaces_the_notes_when_the_track_holds_a_draft() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[("play/release-notes/en-US.txt", b"New notes\n")]);
    home.edit("e1");
    home.answer(
        200,
        json!({"track": "alpha", "releases": [
            release("completed", &["41"], "Old"),
            release("draft", &["42"], "Older"),
        ]}),
    );
    home.answer(200, json!({"track": "alpha"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(
        &home,
        &[
            "release",
            "notes",
            "--track",
            "alpha",
            "--app",
            APP,
            "--project",
            &path(&project),
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let sent = json!({
        "name": "Spring", "status": "draft", "versionCodes": ["42"],
        "releaseNotes": [{"language": "en-US", "text": "New notes"}],
    });
    assert_eq!(put(&home), json!({"track": "alpha", "releases": [sent]}));
    let document = ran.json();
    assert_eq!(document["changed"], true);
    assert_eq!(document["committed"], true);
    assert_eq!(document["release"], sent);
}

#[test]
fn release_notes_says_what_it_set_when_it_commits() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[
        ("play/release-notes/en-US.txt", b"New\n"),
        ("play/release-notes/de-DE.txt", b"Neu\n"),
    ]);
    home.edit("e1");
    home.answer(
        200,
        json!({"track": "alpha", "releases": [release("draft", &["42"], "Old")]}),
    );
    home.answer(200, json!({"track": "alpha"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(
        &home,
        &[
            "release",
            "notes",
            "--track",
            "alpha",
            "--app",
            APP,
            "--project",
            &path(&project),
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "Set the notes of 42 on alpha in 2 language(s).\n");
}

#[test]
fn release_notes_sends_nothing_when_the_notes_are_already_so() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[("play/release-notes/en-US.txt", b"Same\n")]);
    home.edit("e1");
    home.answer(
        200,
        json!({"track": "alpha", "releases": [release("draft", &["42"], "Same")]}),
    );
    home.empty(200);
    // Act
    let ran = run(
        &home,
        &[
            "release",
            "notes",
            "--track",
            "alpha",
            "--app",
            APP,
            "--project",
            &path(&project),
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/tracks/alpha"),
            format!("DELETE {EDITS}/e1"),
        ]
    );
    let document = ran.json();
    assert_eq!(document["changed"], false);
    assert_eq!(document["committed"], false);
}

#[test]
fn release_notes_is_exit_20_before_any_token_when_there_are_no_notes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[]);
    // Act
    let ran = run(
        &home,
        &[
            "release",
            "notes",
            "--track",
            "alpha",
            "--app",
            APP,
            "--project",
            &path(&project),
        ],
    );
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[listing] play/release-notes/ has no notes \
             — write play/release-notes/<language>.txt"
        ),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn release_promote_is_exit_64_before_any_token_when_from_and_to_are_the_same_track() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(
        &home,
        &[
            "release", "promote", "--from", "alpha", "--to", "alpha", "--app", APP,
        ],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[usage] --from and --to are both alpha \
             — promote to another track, or run droidless release rollout to change this one"
        ),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn release_notes_is_exit_64_when_a_config_overlay_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[("play/release-notes/en-US.txt", b"Fixes\n")]);
    // Act
    let ran = run(
        &home,
        &[
            "release",
            "notes",
            "--track",
            "alpha",
            "--app",
            APP,
            "--project",
            &path(&project),
            "--config",
            "x.yml",
        ],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains("[usage] overlays are not read yet"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}
