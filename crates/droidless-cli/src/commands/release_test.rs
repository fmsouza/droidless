use std::path::{Path, PathBuf};

use droidless_console::{ConsoleAction, ScriptedConsole, answers};
use droidless_http::Body;
use droidless_testkit::{
    BundleFixture, ManifestFixture, elf_with_alignments, fake_certificate, sha256_hex,
};
use serde_json::{Value, json};

use crate::home::{Home, PASS, Ran};

const APP: &str = "com.example.app";
const CONSOLE_DEV: &str = "1111111111111111111";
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
fn release_notes_reads_the_notes_beside_the_overlay_when_config_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.project(&[]);
    let overlay = home.overlay(
        "app",
        "type: gradle\npackage: com.example.app\nsource: ../project\n",
        &[("play/release-notes/en-US.txt", b"New notes\n")],
    );
    home.edit("e1");
    home.answer(
        200,
        json!({"track": "alpha", "releases": [release("draft", &["42"], "Older")]}),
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
            "--config",
            &path(&overlay),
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
}

const TRACKS: &str = "/androidpublisher/v3/applications/com.example.app/tracks";

/// A track release, with a fraction when it is a staged rollout.
fn staged(status: &str, codes: &[&str], fraction: Option<f64>) -> Value {
    let mut found = json!({"name": "Spring", "status": status, "versionCodes": codes});
    if let Some(fraction) = fraction {
        found["userFraction"] = json!(fraction);
    }
    found
}

/// What `releases.list` answers for a release of `codes` in `state`.
fn summary(codes: &[u32], state: &str) -> Value {
    let artifacts: Vec<Value> = codes
        .iter()
        .map(|code| json!({"versionCode": code}))
        .collect();
    json!({
        "releaseName": "Spring",
        "releaseLifecycleState": format!("RELEASE_LIFECYCLE_STATE_{state}"),
        "activeArtifacts": artifacts,
    })
}

/// Scripts Google's answer to `releases.list` for a production release.
fn listed(home: &Home, codes: &[u32], state: &str) {
    home.answer(200, json!({"releases": [summary(codes, state)]}));
}

/// A home with the edit opened and one track read; the test scripts what follows.
fn rollout_home(track: &str, releases: &[Value]) -> Home {
    let home = Home::new(&[]).with_play();
    home.edit("e1");
    home.answer(200, json!({"track": track, "releases": releases}));
    home
}

/// Runs a rollout command with `--yes`, as JSON.
fn rollout(home: &Home, args: &[&str]) -> Ran {
    let mut all = vec!["--yes", "--json", "--app", APP, "release", "rollout"];
    all.extend_from_slice(args);
    home.run(&all, false)
}

#[test]
fn release_status_shows_the_lifecycle_state_when_play_lists_it() {
    // Arrange
    let home = rollout_home("beta", &[staged("inProgress", &["42"], Some(0.1))]);
    home.empty(200);
    home.answer(200, json!({"releases": [summary(&[42], "IN_REVIEW")]}));
    // Act
    let ran = home.run(
        &["release", "status", "--track", "beta", "--app", APP],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "beta\n  Spring  inProgress  42  0.1  in review\n");
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/tracks/beta"),
            format!("DELETE {EDITS}/e1"),
            format!("GET {TRACKS}/beta/releases"),
        ]
    );
}

#[test]
fn release_status_lists_every_track_with_releases_when_no_track_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.edit("e1");
    home.answer(
        200,
        json!({"tracks": [
            {"track": "internal", "releases": [staged("completed", &["41"], None)]},
            {"track": "alpha"},
            {"track": "beta", "releases": [staged("halted", &["42"], Some(0.2))]},
        ]}),
    );
    home.empty(200);
    home.answer(200, json!({"releases": [summary(&[41], "PUBLISHED")]}));
    home.answer(200, json!({"releases": [summary(&[42], "PUBLISHED")]}));
    // Act
    let ran = home.run(&["--json", "--app", APP, "release", "status"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/tracks"),
            format!("DELETE {EDITS}/e1"),
            format!("GET {TRACKS}/internal/releases"),
            format!("GET {TRACKS}/beta/releases"),
        ]
    );
    assert_eq!(
        ran.json(),
        json!({"packageName": APP, "tracks": [
            {"track": "internal", "releases": [{
                "name": "Spring", "status": "completed", "versionCodes": ["41"],
                "userFraction": null,
                "releaseLifecycleState": "RELEASE_LIFECYCLE_STATE_PUBLISHED",
            }]},
            {"track": "alpha", "releases": []},
            {"track": "beta", "releases": [{
                "name": "Spring", "status": "halted", "versionCodes": ["42"],
                "userFraction": 0.2,
                "releaseLifecycleState": "RELEASE_LIFECYCLE_STATE_PUBLISHED",
            }]},
        ]})
    );
}

#[test]
fn rollout_set_writes_in_progress_and_the_fraction_when_given_one() {
    // Arrange
    let home = rollout_home("beta", &[staged("halted", &["42"], Some(0.1))]);
    home.answer(200, json!({"track": "beta"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = rollout(&home, &["set", "0.5", "--track", "beta"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let sent = staged("inProgress", &["42"], Some(0.5));
    assert_eq!(put(&home), json!({"track": "beta", "releases": [sent]}));
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP, "track": "beta", "release": sent,
            "changed": true, "committed": true, "declined": false, "dryRun": false,
        })
    );
}

#[test]
fn rollout_set_is_exit_64_before_any_token_when_the_fraction_is_1() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = rollout(&home, &["set", "1", "--track", "beta"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("the fraction 1 is not above 0 and below 1"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn rollout_halt_is_exit_23_and_writes_nothing_when_no_input_is_set() {
    // Arrange
    let home = rollout_home("beta", &[staged("inProgress", &["42"], Some(0.1))]);
    script_failure(&home);
    // Act
    let ran = home.run(
        &[
            "--no-input",
            "--app",
            APP,
            "release",
            "rollout",
            "halt",
            "--track",
            "beta",
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(
        ran.messages.contains("Halt 42 on beta?"),
        "{}",
        ran.messages
    );
    assert!(
        !home.calls().iter().any(|call| call.starts_with("PUT")),
        "{:?}",
        home.calls()
    );
    assert!(home.calls().contains(&format!("DELETE {EDITS}/e1")));
}

#[test]
fn rollout_halt_keeps_the_fraction_when_confirmed() {
    // Arrange
    let home = rollout_home("beta", &[staged("inProgress", &["42"], Some(0.1))]);
    home.answer(200, json!({"track": "beta"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = rollout(&home, &["halt", "--track", "beta"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let sent = staged("halted", &["42"], Some(0.1));
    assert_eq!(put(&home), json!({"track": "beta", "releases": [sent]}));
    assert_eq!(ran.json()["release"], sent);
    assert_eq!(ran.json()["committed"], true);
}

#[test]
fn rollout_resume_sends_nothing_when_the_release_is_already_in_progress() {
    // Arrange
    let home = rollout_home("beta", &[staged("inProgress", &["42"], Some(0.1))]);
    home.empty(200);
    // Act
    let ran = rollout(&home, &["resume", "--track", "beta"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/tracks/beta"),
            format!("DELETE {EDITS}/e1"),
        ]
    );
    assert_eq!(ran.json()["changed"], false);
    assert_eq!(ran.json()["committed"], false);
}

#[test]
fn rollout_resume_is_exit_64_when_the_halted_release_has_no_fraction() {
    // Arrange
    let home = rollout_home("beta", &[staged("halted", &["42"], None)]);
    script_failure(&home);
    // Act
    let ran = rollout(&home, &["resume", "--track", "beta"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "42 on beta has no fraction to resume to — run droidless release rollout complete"
        ),
        "{}",
        ran.messages
    );
    assert!(!home.calls().iter().any(|call| call.starts_with("PUT")));
    assert!(home.calls().contains(&format!("DELETE {EDITS}/e1")));
}

#[test]
fn rollout_complete_drops_the_fraction_when_confirmed() {
    // Arrange
    let home = rollout_home("production", &[staged("inProgress", &["42"], Some(0.1))]);
    listed(&home, &[42], "PUBLISHED");
    home.answer(200, json!({"track": "production"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = rollout(&home, &["complete", "--track", "production"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let sent = staged("completed", &["42"], None);
    assert_eq!(
        put(&home),
        json!({"track": "production", "releases": [sent]})
    );
    assert_eq!(ran.json()["release"], sent);
}

/// A production rollout or notes change the run refused: nothing was written, the edit deleted.
fn assert_unreviewed_refusal(home: &Home, ran: &Ran) {
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[usage] 42 on production has not been through Google's review — send it with \
             droidless release submit --track production --version-code 42"
        ),
        "{}",
        ran.messages
    );
    assert!(!home.calls().iter().any(|call| call.starts_with("PUT")));
    assert!(home.calls().contains(&format!("DELETE {EDITS}/e1")));
}

#[test]
fn rollout_complete_is_exit_64_when_the_production_release_was_never_sent_for_review() {
    // Arrange
    let home = rollout_home("production", &[staged("inProgress", &["42"], Some(0.1))]);
    listed(&home, &[42], "NOT_SENT_FOR_REVIEW");
    script_failure(&home);
    // Act
    let ran = rollout(&home, &["complete", "--track", "production"]);
    // Assert
    assert_unreviewed_refusal(&home, &ran);
}

#[test]
fn rollout_complete_is_exit_64_when_google_did_not_approve_the_production_release() {
    // Arrange
    let home = rollout_home("production", &[staged("inProgress", &["42"], Some(0.1))]);
    listed(&home, &[42], "NOT_APPROVED");
    script_failure(&home);
    // Act
    let ran = rollout(&home, &["complete", "--track", "production"]);
    // Assert
    assert_unreviewed_refusal(&home, &ran);
}

#[test]
fn rollout_set_does_not_read_the_release_list_when_the_track_is_not_production() {
    // Arrange
    let home = rollout_home("beta", &[staged("inProgress", &["42"], Some(0.1))]);
    home.answer(200, json!({"track": "beta"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = rollout(&home, &["set", "0.3", "--track", "beta"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        !home.calls().iter().any(|call| call.contains("/releases")),
        "{:?}",
        home.calls()
    );
}

/// Runs `release notes` on a production track whose only release has `state`.
fn production_notes(state: &str) -> (Home, Ran) {
    let home = Home::new(&[]).with_play();
    let project = home.project(&[("play/release-notes/en-US.txt", b"New notes\n")]);
    home.edit("e1");
    home.answer(
        200,
        json!({"track": "production", "releases": [release("inProgress", &["42"], "Old")]}),
    );
    listed(&home, &[42], state);
    script_failure(&home);
    let ran = run(
        &home,
        &[
            "release",
            "notes",
            "--track",
            "production",
            "--app",
            APP,
            "--project",
            &path(&project),
            "--json",
        ],
    );
    (home, ran)
}

#[test]
fn release_notes_is_exit_64_when_the_production_release_was_never_sent_for_review() {
    // Arrange / Act
    let (home, ran) = production_notes("NOT_SENT_FOR_REVIEW");
    // Assert
    assert_unreviewed_refusal(&home, &ran);
}

#[test]
fn release_notes_is_exit_64_when_google_did_not_approve_the_production_release() {
    // Arrange / Act
    let (home, ran) = production_notes("NOT_APPROVED");
    // Assert
    assert_unreviewed_refusal(&home, &ran);
}

#[test]
fn release_notes_replaces_the_notes_when_the_production_release_was_reviewed() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[("play/release-notes/en-US.txt", b"New notes\n")]);
    home.edit("e1");
    home.answer(
        200,
        json!({"track": "production", "releases": [release("inProgress", &["42"], "Old")]}),
    );
    listed(&home, &[42], "PUBLISHED");
    home.answer(200, json!({"track": "production"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(
        &home,
        &[
            "release",
            "notes",
            "--track",
            "production",
            "--app",
            APP,
            "--project",
            &path(&project),
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["committed"], true);
}

#[test]
fn rollout_set_acts_on_the_in_progress_release_when_a_completed_one_is_beside_it() {
    // Arrange
    let home = rollout_home(
        "beta",
        &[
            staged("completed", &["41"], None),
            staged("inProgress", &["42"], Some(0.1)),
        ],
    );
    home.answer(200, json!({"track": "beta"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = rollout(&home, &["set", "0.3", "--track", "beta"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let sent = staged("inProgress", &["42"], Some(0.3));
    assert_eq!(put(&home), json!({"track": "beta", "releases": [sent]}));
}

#[test]
fn rollout_complete_is_exit_64_and_sends_nothing_when_the_release_is_a_draft() {
    // Arrange
    let home = rollout_home("production", &[staged("draft", &["42"], None)]);
    script_failure(&home);
    // Act
    let ran = rollout(
        &home,
        &["complete", "--track", "production", "--version-code", "42"],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("rollout complete changes only a release that is"),
        "{}",
        ran.messages
    );
    assert!(!home.calls().iter().any(|call| call.starts_with("PUT")));
}

#[test]
fn rollout_halt_sends_nothing_when_dry_run() {
    // Arrange
    let home = rollout_home("beta", &[staged("inProgress", &["42"], Some(0.1))]);
    home.empty(200);
    // Act
    let ran = home.run(
        &[
            "--no-input",
            "--json",
            "--app",
            APP,
            "release",
            "rollout",
            "halt",
            "--track",
            "beta",
            "--dry-run",
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["dryRun"], true);
    assert_eq!(ran.json()["committed"], false);
    assert_eq!(ran.json()["changed"], true);
    assert!(!home.calls().iter().any(|call| call.starts_with("PUT")));
}

#[test]
fn release_status_takes_the_app_from_the_overlay_when_config_is_given() {
    // Arrange
    let home = rollout_home("beta", &[staged("inProgress", &["42"], Some(0.1))]);
    home.empty(200);
    home.answer(200, json!({"releases": [summary(&[42], "IN_REVIEW")]}));
    home.project(&[]);
    let overlay = home.overlay(
        "app",
        "type: gradle\npackage: com.example.app\nsource: ../project\n",
        &[],
    );
    // Act
    let ran = home.run(
        &[
            "--config",
            &path(&overlay),
            "release",
            "status",
            "--track",
            "beta",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "beta\n  Spring  inProgress  42  0.1  in review\n");
    assert_eq!(home.calls()[1], format!("GET {EDITS}/e1/tracks/beta"));
}

/// A halt or complete the user answers "n" to; the edit is deleted after the read-back.
fn declined(subcommand: &str, track: &str, release: Value) -> (Home, Ran) {
    let home = rollout_home(track, &[release]);
    if track == "production" {
        listed(&home, &[42], "PUBLISHED");
    }
    script_failure(&home);
    let ran = home.run_typing(
        &[
            "--json", "--app", APP, "release", "rollout", subcommand, "--track", track,
        ],
        true,
        "n\n",
    );
    (home, ran)
}

#[test]
fn rollout_halt_reports_the_release_as_read_when_the_user_answers_no() {
    // Arrange
    let read = staged("inProgress", &["42"], Some(0.1));
    // Act
    let (home, ran) = declined("halt", "beta", read.clone());
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let document = ran.json();
    assert_eq!(document["release"], read);
    assert_eq!(document["declined"], true);
    assert_eq!(document["changed"], false);
    assert_eq!(document["committed"], false);
    assert!(!home.calls().iter().any(|call| call.starts_with("PUT")));
    assert!(home.calls().contains(&format!("DELETE {EDITS}/e1")));
}

#[test]
fn rollout_complete_reports_the_release_as_read_when_the_user_answers_no() {
    // Arrange
    let read = staged("inProgress", &["42"], Some(0.1));
    // Act
    let (home, ran) = declined("complete", "production", read.clone());
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let document = ran.json();
    assert_eq!(document["release"], read);
    assert_eq!(document["declined"], true);
    assert_eq!(document["changed"], false);
    assert!(!home.calls().iter().any(|call| call.starts_with("PUT")));
}

#[test]
fn rollout_halt_picks_the_in_progress_release_when_a_completed_one_is_beside_it() {
    // Arrange
    let home = rollout_home(
        "production",
        &[
            staged("completed", &["41"], None),
            staged("inProgress", &["42"], Some(0.1)),
        ],
    );
    listed(&home, &[41, 42], "PUBLISHED");
    home.answer(200, json!({"track": "production"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = rollout(&home, &["halt", "--track", "production"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let sent = staged("halted", &["42"], Some(0.1));
    assert_eq!(
        put(&home),
        json!({"track": "production", "releases": [sent]})
    );
}

#[test]
fn rollout_halt_picks_the_completed_release_when_none_is_in_progress() {
    // Arrange
    let home = rollout_home(
        "production",
        &[
            staged("completed", &["41"], None),
            staged("halted", &["40"], Some(0.1)),
        ],
    );
    listed(&home, &[41, 42], "PUBLISHED");
    home.answer(200, json!({"track": "production"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = rollout(&home, &["halt", "--track", "production"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let sent = staged("halted", &["41"], None);
    assert_eq!(
        put(&home),
        json!({"track": "production", "releases": [sent]})
    );
}

#[test]
fn rollout_halt_is_exit_64_when_two_releases_are_in_progress() {
    // Arrange
    let home = rollout_home(
        "beta",
        &[
            staged("inProgress", &["41"], Some(0.1)),
            staged("inProgress", &["42"], Some(0.2)),
        ],
    );
    script_failure(&home);
    // Act
    let ran = rollout(&home, &["halt", "--track", "beta"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("beta holds 2 releases that can be halted — pass --version-code"),
        "{}",
        ran.messages
    );
}

#[test]
fn rollout_halt_sends_nothing_when_the_only_release_is_already_halted() {
    // Arrange
    let home = rollout_home("beta", &[staged("halted", &["42"], Some(0.1))]);
    home.empty(200);
    // Act
    let ran = rollout(&home, &["halt", "--track", "beta"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["changed"], false);
    assert_eq!(ran.json()["committed"], false);
    assert_eq!(ran.json()["declined"], false);
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/tracks/beta"),
            format!("DELETE {EDITS}/e1"),
        ]
    );
}

#[test]
fn rollout_complete_sends_nothing_when_the_only_release_is_already_completed() {
    // Arrange
    let home = rollout_home("production", &[staged("completed", &["42"], None)]);
    home.empty(200);
    // Act
    let ran = rollout(&home, &["complete", "--track", "production"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["changed"], false);
    assert_eq!(home.calls().len(), 3, "{:?}", home.calls());
}

#[test]
fn rollout_complete_is_exit_64_when_the_only_release_is_a_draft() {
    // Arrange
    let home = rollout_home("production", &[staged("draft", &["42"], None)]);
    script_failure(&home);
    // Act
    let ran = rollout(&home, &["complete", "--track", "production"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("production has no release that can be completed"),
        "{}",
        ran.messages
    );
    assert!(!home.calls().iter().any(|call| call.starts_with("PUT")));
}

// ---- release submit ----

const REVIEWS: &str =
    "/androidpublisher/v3/applications/com.example.app/tracks/production/releases";
const BUNDLES_UPLOAD: &str =
    "/upload/androidpublisher/v3/applications/com.example.app/edits/e1/bundles";
const CSV: &[u8] = b"question,answer\n";

/// A signed bundle of version 42 of the app in the home, and its SHA-256.
fn aab(home: &Home) -> (PathBuf, String) {
    let fixture = BundleFixture::new()
        .manifest("base", &ManifestFixture::default())
        .signed(&fake_certificate(b"upload key"));
    let file = home.dir.path().join("app.aab");
    std::fs::write(&file, fixture.bytes()).unwrap();
    let sha = sha256_hex(&std::fs::read(&file).unwrap());
    (file, sha)
}

/// A `play/` that passes the pre-flight, with no listing of its own: the data safety form it
/// sent, and the notes of the default language.
fn passing_project(home: &Home) -> PathBuf {
    let lock = format!("{}\n", sha256_hex(CSV));
    home.project(&[
        ("play/data-safety.csv", CSV),
        ("play/data-safety.lock", lock.as_bytes()),
        ("play/release-notes/en-US.txt", b"Fixes\n"),
    ])
}

/// What Play holds, for a submit to read.
struct Held {
    /// `releases.list` of the production track.
    summaries: Vec<Value>,
    /// The bundles Play holds.
    bundles: Vec<Value>,
    /// The releases of the production track.
    releases: Vec<Value>,
    /// The screenshots of the default language.
    screenshots: usize,
    /// Whether a run reads the bundles a second time, as a run with a bundle file does.
    with_bundle: bool,
}

impl Held {
    fn new() -> Self {
        Self {
            summaries: vec![summary(&[41], "PUBLISHED")],
            bundles: vec![json!({"versionCode": 41, "sha256": "aa"})],
            releases: vec![staged("completed", &["41"], None)],
            screenshots: 2,
            with_bundle: true,
        }
    }

    /// Scripts the answers of a run up to the pre-flight's verdict: `releases.list`, the edit,
    /// Play's listing and images, the codes, the production track and the bundles.
    fn script(&self, home: &Home) {
        home.answer(200, json!({"releases": self.summaries}));
        home.edit("e1");
        home.answer(200, json!({"defaultLanguage": "en-US"}));
        home.answer(
            200,
            json!({"listings": [{
                "language": "en-US", "title": "T",
                "shortDescription": "S", "fullDescription": "F",
            }]}),
        );
        let image = json!({"images": [{"id": "1", "sha256": "ab"}]});
        let shots: Vec<Value> = (0..self.screenshots)
            .map(|id| json!({"id": id.to_string(), "sha256": "ab"}))
            .collect();
        // The kinds in the order of `ImageKind::ALL`.
        for answer in [
            json!({"images": shots}),
            json!({}),
            json!({}),
            json!({}),
            json!({}),
            image.clone(),
            image,
            json!({}),
        ] {
            home.answer(200, answer);
        }
        home.answer(200, json!({"bundles": self.bundles}));
        home.answer(200, json!({}));
        home.answer(
            200,
            json!({"tracks": [{"track": "production", "releases": self.releases}]}),
        );
        home.answer(
            200,
            json!({"track": "production", "releases": self.releases}),
        );
        if self.with_bundle {
            home.answer(200, json!({"bundles": self.bundles}));
        }
    }
}

/// Scripts what follows the verdict of a run that uploads: the upload, the release and the
/// commit.
fn script_send(home: &Home, sha: &str) {
    // The upload lists the bundles once more.
    home.answer(200, json!({"bundles": []}));
    home.answer(200, json!({"versionCode": 42, "sha256": sha}));
    home.answer(200, json!({"track": "production"}));
    home.answer(200, json!({"id": "e1"}));
}

/// `release submit` as JSON: the `globals` before the command, the `rest` after it.
fn submit(home: &Home, project: &Path, globals: &[&str], rest: &[&str]) -> Ran {
    let project = path(project);
    let mut all = vec!["--json", "--app", APP, "--project", &project];
    all.extend_from_slice(globals);
    all.extend(["release", "submit"]);
    all.extend_from_slice(rest);
    run(home, &all)
}

/// `release submit --bundle <file>` with `--yes`.
fn submit_bundle(home: &Home, project: &Path, file: &Path, extra: &[&str]) -> Ran {
    let file = path(file);
    let mut rest = vec!["--bundle", &file];
    rest.extend_from_slice(extra);
    submit(home, project, &["--yes"], &rest)
}

fn checks(ran: &Ran) -> Vec<Value> {
    ran.json()["checks"].as_array().unwrap().clone()
}

fn check<'a>(found: &'a [Value], id: &str) -> &'a Value {
    found.iter().find(|check| check["id"] == id).unwrap()
}

#[test]
fn submit_lists_every_failing_check_and_sends_nothing_when_three_fail() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home);
    // No data safety form and no notes, and one screenshot on Play.
    let project = home.project(&[("play/app.yml", b"defaultLanguage: en-US\n")]);
    Held {
        screenshots: 1,
        ..Held::new()
    }
    .script(&home);
    home.empty(200);
    // Act
    let ran = submit_bundle(&home, &project, &file, &[]);
    // Assert
    assert_eq!(ran.code, 21, "{}", ran.messages);
    let failing: Vec<String> = checks(&ran)
        .iter()
        .filter(|check| check["ok"] == false)
        .map(|check| check["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        failing,
        ["listing-complete", "data-safety", "release-notes"]
    );
    assert_eq!(ran.json()["outcome"], "preflightFailed");
    assert!(
        ran.messages
            .contains("[release] 3 checks failed — fix them and run it again"),
        "{}",
        ran.messages
    );
    let calls = home.calls();
    assert!(
        !calls.iter().any(|call| call.starts_with("PUT")),
        "{calls:?}"
    );
    assert!(
        !calls.iter().any(|call| call.contains("commit")),
        "{calls:?}"
    );
    assert!(
        !calls.iter().any(|call| call.contains("upload")),
        "{calls:?}"
    );
    assert_eq!(calls.last(), Some(&format!("DELETE {EDITS}/e1")));
}

#[test]
fn submit_fails_the_preflight_on_the_16_kb_rule_before_the_date_when_strict() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let fixture = BundleFixture::new()
        .manifest("base", &ManifestFixture::default())
        .native_lib(
            "base",
            "arm64-v8a",
            "libx.so",
            &elf_with_alignments(&[4096]),
        )
        .signed(&fake_certificate(b"upload key"));
    let file = home.dir.path().join("app.aab");
    std::fs::write(&file, fixture.bytes()).unwrap();
    let project = passing_project(&home);
    Held::new().script(&home);
    home.empty(200);
    // Act
    let ran = submit_bundle(&home, &project, &file, &["--strict"]);
    // Assert
    assert_eq!(ran.code, 21, "{}", ran.messages);
    let found = checks(&ran);
    let sixteen = check(&found, "bundle-16kb");
    assert_eq!(sixteen["ok"], false);
    assert_eq!(sixteen["severity"], "error");
    assert_eq!(ran.json()["outcome"], "preflightFailed");
}

#[test]
fn submit_lists_a_taken_version_code_with_the_other_failures_when_play_holds_it() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home);
    let project = passing_project(&home);
    // Play holds version code 42, with other contents than the file's.
    Held {
        bundles: vec![json!({"versionCode": 42, "sha256": sha256_hex(b"other")})],
        ..Held::new()
    }
    .script(&home);
    home.empty(200);
    // Act
    let ran = submit_bundle(&home, &project, &file, &[]);
    // Assert
    assert_eq!(ran.code, 21, "{}", ran.messages);
    let found = checks(&ran);
    let taken = check(&found, "bundle-version-code");
    assert_eq!(taken["ok"], false);
    assert_eq!(
        taken["message"],
        "version code 42 is on Play with other contents"
    );
    assert!(found.len() > 1, "{found:?}");
    assert!(found.iter().any(|check| check["id"] == "bundle-package"));
    assert_eq!(ran.json()["outcome"], "preflightFailed");
    let calls = home.calls();
    assert!(
        !calls.iter().any(|call| call.contains("upload")),
        "{calls:?}"
    );
}

#[test]
fn submit_dry_run_reads_and_sends_nothing_when_every_check_passes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home);
    let project = passing_project(&home);
    Held::new().script(&home);
    home.empty(200);
    // Act
    let ran = submit_bundle(&home, &project, &file, &["--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["outcome"], "dryRun");
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["declined"], false);
    assert_eq!(json["sent"], json!([]));
    assert_eq!(json["committed"], false);
    let calls = home.calls();
    assert_eq!(calls.first(), Some(&format!("GET {REVIEWS}")));
    assert_eq!(calls.last(), Some(&format!("DELETE {EDITS}/e1")));
    let writes: Vec<&String> = calls
        .iter()
        .filter(|call| !call.starts_with("GET"))
        .collect();
    assert_eq!(
        writes,
        [&format!("POST {EDITS}"), &format!("DELETE {EDITS}/e1")]
    );
}

#[test]
fn submit_uploads_writes_the_production_release_and_commits_when_confirmed() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, sha) = aab(&home);
    let project = passing_project(&home);
    Held::new().script(&home);
    script_send(&home, &sha);
    // Act
    let ran = submit_bundle(&home, &project, &file, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let calls = home.calls();
    let tail = &calls[calls.len() - 3..];
    assert_eq!(
        tail,
        [
            format!("POST {BUNDLES_UPLOAD}?uploadType=media"),
            format!("PUT {EDITS}/e1/tracks/production"),
            format!("POST {EDITS}/{COMMIT}"),
        ]
    );
    let body = put(&home);
    assert_eq!(body["track"], "production");
    assert_eq!(body["releases"][0]["versionCodes"], json!(["42"]));
    assert_eq!(body["releases"][0]["status"], "completed");
    assert_eq!(
        body["releases"][0]["releaseNotes"],
        json!([{"language": "en-US", "text": "Fixes"}])
    );
    let json = ran.json();
    assert_eq!(json["outcome"], "submitted");
    assert_eq!(json["sent"], json!(["bundle", "release"]));
    assert_eq!(json["committed"], true);
    assert_eq!(json["sentForReview"], true);
    assert_eq!(json["versionCode"], 42);
    assert_eq!(json["track"], "production");
    assert_eq!(json["packageName"], APP);
    assert_eq!(json["declined"], false);
}

#[test]
fn submit_is_exit_22_and_reads_nothing_else_when_a_release_is_in_review() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home);
    let project = passing_project(&home);
    home.answer(200, json!({"releases": [summary(&[41], "IN_REVIEW")]}));
    // Act
    let ran = submit_bundle(&home, &project, &file, &[]);
    // Assert
    assert_eq!(ran.code, 22, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("GET {REVIEWS}")]);
    let json = ran.json();
    assert_eq!(json["outcome"], "alreadyInReview");
    assert_eq!(json["checks"], json!([]));
    assert_eq!(json["sent"], json!([]));
    assert_eq!(json["committed"], false);
    assert_eq!(json["declined"], false);
    assert!(
        ran.messages.contains(
            "[release] a release of com.example.app is in review — wait for it to end, or run \
             it again with --if-in-review cancel"
        ),
        "{}",
        ran.messages
    );
}

#[test]
fn submit_cancels_the_review_when_asked_with_if_in_review_cancel() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, sha) = aab(&home);
    let project = passing_project(&home);
    Held {
        summaries: vec![summary(&[41], "IN_REVIEW")],
        ..Held::new()
    }
    .script(&home);
    script_send(&home, &sha);
    // Act
    let ran = submit_bundle(&home, &project, &file, &["--if-in-review", "cancel"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls().last(),
        Some(&format!(
            "POST {EDITS}/e1:commit?changesInReviewBehavior=CANCEL_IN_REVIEW_AND_SUBMIT"
        ))
    );
    assert_eq!(ran.json()["outcome"], "submitted");
}

#[test]
fn submit_resumes_without_uploading_when_the_bundle_is_on_play() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, sha) = aab(&home);
    let project = passing_project(&home);
    Held {
        bundles: vec![json!({"versionCode": 42, "sha256": sha})],
        ..Held::new()
    }
    .script(&home);
    home.answer(
        200,
        json!({"bundles": [{"versionCode": 42, "sha256": sha}]}),
    );
    home.answer(200, json!({"track": "production"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = submit_bundle(&home, &project, &file, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["sent"], json!(["release"]));
    assert_eq!(json["outcome"], "submitted");
    assert!(!home.calls().iter().any(|call| call.contains("upload")));
}

#[test]
fn submit_marks_bundle_checks_not_checked_when_given_a_version_code() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = passing_project(&home);
    Held {
        bundles: vec![json!({"versionCode": 42, "sha256": "cc"})],
        with_bundle: false,
        ..Held::new()
    }
    .script(&home);
    home.answer(200, json!({"track": "production"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = submit(&home, &project, &["--yes"], &["--version-code", "42"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let found = checks(&ran);
    let bundle_checks: Vec<&Value> = found
        .iter()
        .filter(|check| {
            let id = check["id"].as_str().unwrap();
            id.starts_with("bundle-") && id != "bundle-version-code"
        })
        .collect();
    assert_eq!(bundle_checks.len(), 5);
    assert!(bundle_checks.iter().all(|check| check["ok"].is_null()));
    assert_eq!(check(&found, "bundle-version-code")["ok"], true);
    assert_eq!(ran.json()["sent"], json!(["release"]));
    assert_eq!(ran.json()["versionCode"], 42);
}

#[test]
fn submit_is_exit_20_when_the_version_code_is_not_on_play() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = passing_project(&home);
    Held {
        with_bundle: false,
        ..Held::new()
    }
    .script(&home);
    script_failure(&home);
    // Act
    let ran = submit(&home, &project, &["--yes"], &["--version-code", "42"]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[account] version code 42 is not on Play for com.example.app"),
        "{}",
        ran.messages
    );
    assert!(!home.calls().iter().any(|call| call.starts_with("PUT")));
}

#[test]
fn submit_is_exit_24_with_the_checklist_when_the_release_waits_unsent() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, sha) = aab(&home);
    let project = passing_project(&home);
    Held {
        summaries: vec![summary(&[42], "NOT_SENT_FOR_REVIEW")],
        bundles: vec![json!({"versionCode": 42, "sha256": sha})],
        releases: vec![staged("completed", &["42"], None)],
        ..Held::new()
    }
    .script(&home);
    script_failure(&home);
    // Act
    let ran = submit_bundle(&home, &project, &file, &[]);
    // Assert
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[web] version 42 of com.example.app waits on production")
            && ran.messages.contains("Publishing overview")
            && ran.messages.contains("https://play.google.com/console"),
        "{}",
        ran.messages
    );
    let calls = home.calls();
    assert!(
        !calls.iter().any(|call| call.starts_with("PUT")),
        "{calls:?}"
    );
    assert!(
        !calls.iter().any(|call| call.contains("commit")),
        "{calls:?}"
    );
}

#[test]
fn submit_is_exit_23_and_commits_nothing_when_no_input_without_yes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home);
    let project = passing_project(&home);
    Held::new().script(&home);
    script_failure(&home);
    let file = path(&file);
    // Act
    let ran = submit(&home, &project, &["--no-input"], &["--bundle", &file]);
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    let calls = home.calls();
    assert!(
        !calls.iter().any(|call| call.contains("commit")),
        "{calls:?}"
    );
    assert!(
        !calls.iter().any(|call| call.contains("upload")),
        "{calls:?}"
    );
    assert!(
        !calls.iter().any(|call| call.starts_with("PUT")),
        "{calls:?}"
    );
    assert!(
        calls
            .iter()
            .any(|call| call == &format!("GET {EDITS}/e1/bundles"))
    );
}

#[test]
fn submit_sends_nothing_and_says_so_when_the_user_declines() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home);
    let project = passing_project(&home);
    Held::new().script(&home);
    home.empty(200);
    let (project, file) = (path(&project), path(&file));
    // Act
    let ran = home.run_typing(
        &[
            "--json",
            "--app",
            APP,
            "--project",
            &project,
            "release",
            "submit",
            "--bundle",
            &file,
        ],
        true,
        "n\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["outcome"], "dryRun");
    assert_eq!(json["declined"], true);
    assert_eq!(json["sent"], json!([]));
    assert_eq!(json["committed"], false);
    assert!(
        ran.messages
            .contains("Send version 42 of com.example.app to review on production?")
    );
    assert!(!home.calls().iter().any(|call| call.starts_with("PUT")));
}

#[test]
fn submit_is_exit_64_when_the_track_is_not_production() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home);
    let project = passing_project(&home);
    // Act
    let ran = submit_bundle(&home, &project, &file, &["--track", "beta"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[usage] release submit sends to production, not beta"),
        "{}",
        ran.messages
    );
    assert!(home.calls().is_empty());
}

#[test]
fn submit_is_exit_64_before_any_token_when_hold_review_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home);
    let project = passing_project(&home);
    // Act
    let ran = submit_bundle(&home, &project, &file, &["--hold-review"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[usage] release submit sends the release to review — run it without --hold-review"
        ),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn submit_is_exit_64_before_any_token_when_the_bundle_is_of_another_app() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home);
    let project = passing_project(&home);
    let file = path(&file);
    // Act
    let ran = run(
        &home,
        &[
            "--yes",
            "--app",
            "com.other.app",
            "--project",
            &path(&project),
            "release",
            "submit",
            "--bundle",
            &file,
        ],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("is a bundle of com.example.app, not com.other.app")
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn submit_marks_every_web_check_not_checked_when_all_others_pass() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home);
    let project = passing_project(&home);
    Held::new().script(&home);
    home.empty(200);
    // Act
    let ran = submit_bundle(&home, &project, &file, &["--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let found = checks(&ran);
    let web: Vec<&str> = found
        .iter()
        .filter(|check| check["web"] == true)
        .map(|check| check["id"].as_str().unwrap())
        .collect();
    assert_eq!(web, ["declarations", "upload-key", "production-access"]);
    for id in web {
        assert!(check(&found, id)["ok"].is_null(), "{id}");
        assert_eq!(
            check(&found, id)["checklist"]["console"],
            "https://play.google.com/console"
        );
    }
    assert!(found.iter().all(|check| check["ok"] != false), "{found:?}");
}

#[test]
fn submit_reads_the_default_languages_images_when_play_dir_lacks_it() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home);
    let project = passing_project(&home);
    Held::new().script(&home);
    home.empty(200);
    // Act
    let ran = submit_bundle(&home, &project, &file, &["--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        home.calls()
            .contains(&format!("GET {EDITS}/e1/listings/en-US/icon"))
    );
    assert_eq!(check(&checks(&ran), "listing-complete")["ok"], true);
}

#[test]
fn submit_says_what_it_checked_when_it_sends_for_review() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, sha) = aab(&home);
    let project = passing_project(&home);
    Held::new().script(&home);
    script_send(&home, &sha);
    let (project, file) = (path(&project), path(&file));
    // Act
    let ran = home.run(
        &[
            "--yes",
            "--app",
            APP,
            "--project",
            &project,
            "release",
            "submit",
            "--bundle",
            &file,
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages.contains("\u{2713} manifest-valid"),
        "{}",
        ran.messages
    );
    assert!(ran.messages.contains("? declarations"), "{}", ran.messages);
    assert_eq!(
        ran.out,
        "Sent version 42 of com.example.app to review on production.\n"
    );
}

#[test]
fn submit_fails_the_preflight_and_commits_nothing_when_the_code_is_already_published() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, sha) = aab(&home);
    let project = passing_project(&home);
    Held {
        summaries: vec![summary(&[42], "PUBLISHED")],
        bundles: vec![json!({"versionCode": 42, "sha256": sha})],
        releases: vec![staged("completed", &["42"], None)],
        ..Held::new()
    }
    .script(&home);
    home.empty(200);
    // Act
    let ran = submit_bundle(&home, &project, &file, &[]);
    // Assert
    assert_eq!(ran.code, 21, "{}", ran.messages);
    let found = checks(&ran);
    assert_eq!(check(&found, "bundle-version-code")["ok"], false);
    assert_eq!(ran.json()["outcome"], "preflightFailed");
    let calls = home.calls();
    assert!(
        !calls.iter().any(|call| call.contains("commit")),
        "{calls:?}"
    );
    assert!(
        !calls.iter().any(|call| call.starts_with("PUT")),
        "{calls:?}"
    );
    assert_eq!(calls.last(), Some(&format!("DELETE {EDITS}/e1")));
}

#[test]
fn submit_writes_the_release_again_when_a_console_draft_holds_the_code() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, sha) = aab(&home);
    let project = passing_project(&home);
    Held {
        summaries: vec![summary(&[42], "DRAFT")],
        bundles: vec![json!({"versionCode": 42, "sha256": sha})],
        releases: vec![staged("draft", &["42"], None)],
        ..Held::new()
    }
    .script(&home);
    home.answer(
        200,
        json!({"bundles": [{"versionCode": 42, "sha256": sha}]}),
    );
    home.answer(200, json!({"track": "production"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = submit_bundle(&home, &project, &file, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["sent"], json!(["release"]));
    assert_eq!(put(&home)["releases"][0]["status"], "completed");
}

#[test]
fn submit_is_exit_64_before_any_token_when_the_status_is_draft_or_halted() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home);
    let project = passing_project(&home);
    // Act
    let draft = submit_bundle(&home, &project, &file, &["--status", "draft"]);
    let halted = submit_bundle(
        &home,
        &project,
        &file,
        &["--status", "halted", "--fraction", "0.1"],
    );
    // Assert
    assert_eq!(draft.code, 64, "{}", draft.messages);
    assert!(
        draft.messages.contains(
            "[usage] release submit sends a release to review, and a draft release is not \
             reviewed — pass --status completed, or --status inProgress with --fraction"
        ),
        "{}",
        draft.messages
    );
    assert_eq!(halted.code, 64, "{}", halted.messages);
    assert!(halted.messages.contains("a halted release is not reviewed"));
    assert!(home.transport.sent().is_empty());
}

#[test]
fn submit_is_exit_64_before_any_token_when_droidless_yml_says_draft() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let (file, _) = aab(&home);
    let lock = format!("{}\n", sha256_hex(CSV));
    let project = home.project(&[
        ("droidless.yml", b"release:\n  status: draft\n"),
        ("play/data-safety.csv", CSV),
        ("play/data-safety.lock", lock.as_bytes()),
        ("play/release-notes/en-US.txt", b"Fixes\n"),
    ]);
    // Act
    let ran = submit_bundle(&home, &project, &file, &[]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("release.status in droidless.yml is draft"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

/// A run with `--version-code 42` against a production track holding 42 in `state`, with the
/// bundle on Play; `extra` goes after the command.
fn resubmit_code(state: &str, status: &str, extra: &[&str]) -> (Home, Ran) {
    let home = Home::new(&[]).with_play();
    let project = passing_project(&home);
    Held {
        summaries: vec![summary(&[42], state)],
        bundles: vec![json!({"versionCode": 42, "sha256": "cc"})],
        releases: vec![staged(status, &["42"], None)],
        with_bundle: false,
        ..Held::new()
    }
    .script(&home);
    home.empty(200);
    let mut rest = vec!["--version-code", "42"];
    rest.extend_from_slice(extra);
    let ran = submit(&home, &project, &["--yes"], &rest);
    (home, ran)
}

#[test]
fn submit_fails_the_preflight_when_a_version_code_is_live_on_production() {
    // Arrange
    let cases = [
        ("PUBLISHED", "completed", vec![]),
        ("APPROVED_NOT_PUBLISHED", "completed", vec![]),
        ("IN_REVIEW", "completed", vec!["--if-in-review", "cancel"]),
    ];
    // Act
    let runs: Vec<_> = cases
        .iter()
        .map(|(state, status, extra)| (*state, resubmit_code(state, status, extra)))
        .collect();
    // Assert
    for (state, (home, ran)) in runs {
        assert_eq!(ran.code, 21, "{state}: {}", ran.messages);
        assert_eq!(ran.json()["outcome"], "preflightFailed", "{state}");
        let calls = home.calls();
        assert!(
            !calls.iter().any(|call| call.contains("commit")),
            "{state}: {calls:?}"
        );
        assert!(
            !calls.iter().any(|call| call.starts_with("PUT")),
            "{state}: {calls:?}"
        );
        assert_eq!(calls.last(), Some(&format!("DELETE {EDITS}/e1")), "{state}");
    }
}

#[test]
fn submit_proceeds_with_a_version_code_when_the_release_was_rejected() {
    // Arrange
    let (home, ran) = {
        let home = Home::new(&[]).with_play();
        let project = passing_project(&home);
        Held {
            summaries: vec![summary(&[42], "NOT_APPROVED")],
            bundles: vec![json!({"versionCode": 42, "sha256": "cc"})],
            releases: vec![staged("completed", &["42"], None)],
            with_bundle: false,
            ..Held::new()
        }
        .script(&home);
        home.answer(200, json!({"track": "production"}));
        home.answer(200, json!({"id": "e1"}));
        // Act
        let ran = submit(&home, &project, &["--yes"], &["--version-code", "42"]);
        (home, ran)
    };
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["sent"], json!(["release"]));
    assert_eq!(put(&home)["releases"][0]["versionCodes"], json!(["42"]));
}

#[test]
fn submit_exits_24_with_a_version_code_when_the_release_waits_unsent() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = passing_project(&home);
    Held {
        summaries: vec![summary(&[42], "NOT_SENT_FOR_REVIEW")],
        bundles: vec![json!({"versionCode": 42, "sha256": "cc"})],
        releases: vec![staged("completed", &["42"], None)],
        with_bundle: false,
        ..Held::new()
    }
    .script(&home);
    script_failure(&home);
    // Act
    let ran = submit(&home, &project, &["--yes"], &["--version-code", "42"]);
    // Assert
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert!(!home.calls().iter().any(|call| call.contains("commit")));
}

#[test]
fn release_commands_are_exit_23_and_send_nothing_when_the_vault_is_locked_under_no_input() {
    // Arrange
    let home = Home::new(&[PASS]).with_locked_play();
    let project = home.project(&[("play/release-notes/en-US.txt", b"Fixes\n")]);
    let path = project.display().to_string();
    let commands: [&[&str]; 6] = [
        &["release", "create", "--version-code", "1"],
        &["release", "promote", "--from", "internal", "--to", "beta"],
        &["release", "notes", "--track", "internal"],
        &["release", "status"],
        &["release", "rollout", "set", "0.5", "--track", "beta"],
        &["release", "rollout", "resume", "--track", "beta"],
    ];
    let commands = commands.map(|args| [args, &["--app", APP, "--project", &path]].concat());
    let commands: Vec<&[&str]> = commands.iter().map(Vec::as_slice).collect();
    // Act
    let wrong = home.not_refused_to_ask(&commands);
    // Assert
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(home.asker.asked().is_empty());
    assert!(home.transport.sent().is_empty());
}

#[test]
fn release_create_ignores_a_broken_catalog_file_when_it_runs() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[
        ("play/release-notes/en-US.txt", b"Fixes\n"),
        ("play/subscriptions/pro.yml", b"basePlans: [unclosed\n"),
    ]);
    home.edit("e1");
    script_codes(&home, &[41]);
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
        put(&home)["releases"][0]["releaseNotes"][0]["text"],
        "Fixes"
    );
}

/// A Console holding the app, whose Publishing overview has changes waiting when `pending`.
fn publishing_console(pending: bool) -> ScriptedConsole {
    publishing_console_managed(1, pending)
}

/// As [`publishing_console`], with managed publishing's value `managed` (1 is off).
fn publishing_console_managed(managed: u64, pending: bool) -> ScriptedConsole {
    let console = ScriptedConsole::new(CONSOLE_DEV);
    console.answer(
        "appSummaries",
        answers::apps(CONSOLE_DEV, &[("2222222222222222222", APP)]),
    );
    console.answer(
        "publishing:startupData",
        answers::publishing_managed(managed, pending),
    );
    console
}

#[test]
fn submit_runs_review_send_when_a_session_is_held() {
    // Arrange
    let console = publishing_console(true);
    let home = Home::new(&[]).with_play().with_console(console.clone());
    let project = passing_project(&home);
    Held {
        summaries: vec![summary(&[42], "NOT_SENT_FOR_REVIEW")],
        bundles: vec![json!({"versionCode": 42, "sha256": "cc"})],
        releases: vec![staged("completed", &["42"], None)],
        with_bundle: false,
        ..Held::new()
    }
    .script(&home);
    script_failure(&home);
    // Act
    let ran = submit(
        &home,
        &project,
        &["--yes", "--developer", CONSOLE_DEV],
        &["--version-code", "42"],
    );
    // Assert
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[web] changes wait in the Publishing overview")
            && ran
                .messages
                .contains("Send the changes for review: Open the app, then Publishing overview"),
        "{}",
        ran.messages
    );
    let actions = console.actions();
    assert!(
        actions.contains(&ConsoleAction::Read(
            "v1/developers/apps/publishing:startupData".to_owned()
        )),
        "{actions:?}"
    );
    assert!(
        !actions
            .iter()
            .any(|action| matches!(action, ConsoleAction::Open(_) | ConsoleAction::Press(_))),
        "{actions:?}"
    );
    assert!(!home.calls().iter().any(|call| call.contains("commit")));
}

#[test]
fn submit_keeps_the_release_s_checklist_when_the_overview_shows_nothing_waiting() {
    // Arrange
    let console = publishing_console(false);
    let home = Home::new(&[]).with_play().with_console(console.clone());
    let project = passing_project(&home);
    Held {
        summaries: vec![summary(&[42], "NOT_SENT_FOR_REVIEW")],
        bundles: vec![json!({"versionCode": 42, "sha256": "cc"})],
        releases: vec![staged("completed", &["42"], None)],
        with_bundle: false,
        ..Held::new()
    }
    .script(&home);
    script_failure(&home);
    // Act
    let ran = submit(
        &home,
        &project,
        &["--yes", "--developer", CONSOLE_DEV],
        &["--version-code", "42"],
    );
    // Assert
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[web] version 42 of com.example.app waits on production"),
        "{}",
        ran.messages
    );
    assert!(
        console.actions().contains(&ConsoleAction::Read(
            "v1/developers/apps/publishing:startupData".to_owned()
        )),
        "{:?}",
        console.actions()
    );
}

#[test]
fn submit_ends_24_with_the_checklist_when_managed_publishing_is_on_and_changes_wait() {
    // Arrange
    let console = publishing_console_managed(2, true);
    let home = Home::new(&[]).with_play().with_console(console);
    let project = passing_project(&home);
    Held {
        summaries: vec![summary(&[42], "NOT_SENT_FOR_REVIEW")],
        bundles: vec![json!({"versionCode": 42, "sha256": "cc"})],
        releases: vec![staged("completed", &["42"], None)],
        with_bundle: false,
        ..Held::new()
    }
    .script(&home);
    script_failure(&home);
    // Act
    let ran = submit(
        &home,
        &project,
        &["--yes", "--developer", CONSOLE_DEV],
        &["--version-code", "42"],
    );
    // Assert
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("Send the changes for review: Open the app, then Publishing overview"),
        "{}",
        ran.messages
    );
}
