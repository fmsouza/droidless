use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::home::{Home, PASS, Ran};

const EDITS: &str = "POST /androidpublisher/v3/applications/com.example.app/edits";
const EDIT: &str = "DELETE /androidpublisher/v3/applications/com.example.app/edits/e1";
const PROJECT_FILE: &[u8] =
    b"package: com.example.app\ntesting:\n  internal:\n    groups: [dev@example.com]\n";

fn run(home: &Home, project: &std::path::Path, extra: &[&str]) -> Ran {
    let path = project.display().to_string();
    let mut args = vec!["provision", "plan", "--project", &path];
    args.extend_from_slice(extra);
    home.run(&args, false)
}

/// Scripts an edit `e1` that holds one bundle, the internal track and `groups` on it, and a
/// `play/` that holds only the data safety CSV, then deletes the edit.
fn holding_a_bundle(home: &Home, groups: Value) {
    home.edit("e1");
    home.answer(200, json!({"bundles": [{"versionCode": 3}]}));
    home.answer(200, json!({}));
    home.answer(200, json!({"tracks": [{"track": "internal"}]}));
    home.answer(200, json!({ "googleGroups": groups }));
    home.answer(200, json!({"defaultLanguage": "en-US"}));
    home.answer(200, json!({"listings": []}));
    home.empty(204);
}

#[test]
fn provision_plan_sends_no_change_when_every_area_is_read() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    holding_a_bundle(&home, json!(["dev@example.com"]));
    let project = home.project(&[
        ("droidless.yml", PROJECT_FILE),
        ("play/data-safety.csv", b"a,b\n1,2\n"),
    ]);
    // Act
    let ran = run(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let calls = home.calls();
    assert!(
        calls
            .iter()
            .all(|call| call.starts_with("GET ") || call == EDITS || call == EDIT),
        "{calls:?}"
    );
    let document = ran.json();
    let areas: BTreeSet<&str> = document["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["area"].as_str().unwrap())
        .collect();
    assert_eq!(areas.len(), 11, "{areas:?}");
    assert_eq!(document["blockers"], json!([]));
}

#[test]
fn provision_plan_lists_the_credential_blocker_when_none_is_held() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[("droidless.yml", PROJECT_FILE)]);
    // Act
    let ran = run(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let document = ran.json();
    assert_eq!(document["blockers"][0]["area"], "cloud");
    assert_eq!(document["steps"].as_array().unwrap().len(), 1);
    assert_eq!(home.calls(), Vec::<String>::new());
}

#[test]
fn provision_plan_lists_the_credential_blocker_when_google_refuses_the_stored_key() {
    // Arrange
    let home = Home::new(&[]).with_env(
        "DROIDLESS_SERVICE_ACCOUNT",
        &droidless_testkit::service_account_json("bot@p1.iam.gserviceaccount.com"),
    );
    home.answer(400, json!({"error": "invalid_grant"}));
    let project = home.project(&[("droidless.yml", PROJECT_FILE)]);
    // Act
    let ran = run(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let document = ran.json();
    assert_eq!(document["blockers"][0]["area"], "cloud");
    assert!(
        document["blockers"][0]["cause"]
            .as_str()
            .unwrap()
            .contains("refused"),
        "{document}"
    );
}

#[test]
fn provision_plan_lists_access_and_app_as_manual_when_the_edit_does_not_open() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(404, json!({"error": {"code": 404, "message": "not found"}}));
    let project = home.project(&[("droidless.yml", PROJECT_FILE)]);
    // Act
    let ran = run(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(ran.out.contains("access  manual"), "{}", ran.out);
    assert!(
        ran.out.contains("app  manual  com.example.app [web]"),
        "{}",
        ran.out
    );
    assert!(ran.out.contains("Blockers"), "{}", ran.out);
    assert!(!ran.out.contains("Nothing to do."), "{}", ran.out);
}

#[test]
fn provision_plan_shows_drift_when_play_has_an_extra_group() {
    // Arrange
    let home = Home::new(&[]).with_play();
    holding_a_bundle(&home, json!(["dev@example.com", "extra@example.com"]));
    let project = home.project(&[("droidless.yml", PROJECT_FILE)]);
    // Act
    let ran = run(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let document = ran.json();
    assert_eq!(document["drift"][0]["area"], "testing");
    assert_eq!(document["drift"][0]["subject"], "extra@example.com");
}

#[test]
fn provision_plan_says_nothing_to_do_when_every_area_is_in_place() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    holding_a_bundle(&home, json!(["dev@example.com"]));
    let project = home.project(&[("droidless.yml", PROJECT_FILE)]);
    // Act
    let ran = run(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out.contains("cloud  none  API credential (checked)"),
        "{}",
        ran.out
    );
    assert!(ran.out.ends_with("Nothing to do.\n"), "{}", ran.out);
}

const APPLY_EDIT: &str = "/androidpublisher/v3/applications/com.example.app/edits/e2";
const APPLY_COMMIT: &str = "POST /androidpublisher/v3/applications/com.example.app/edits/e2:commit?changesInReviewBehavior=ERROR_IF_IN_REVIEW";
const CLOSED_PROJECT: &[u8] =
    b"package: com.example.app\ntesting:\n  closed:\n    - track: alpha\n      groups: [qa@example.com]\n";
const BETA_PROJECT: &[u8] =
    b"package: com.example.app\ntesting:\n  closed:\n    - track: beta\n      groups: [qa@example.com]\n";
const PHONE: &str = "play/listings/en-US/screenshots/phoneScreenshots";

fn apply(home: &Home, project: &std::path::Path, extra: &[&str]) -> Ran {
    let path = project.display().to_string();
    let mut args: Vec<&str> = extra.to_vec();
    args.extend(["provision", "apply", "--project", &path]);
    home.run(&args, false)
}

fn put_bodies(home: &Home) -> Vec<Value> {
    home.transport
        .sent()
        .iter()
        .filter(|request| request.method == droidless_http::Method::Put)
        .filter_map(|request| match &request.body {
            droidless_http::Body::Json(value) => Some(value.clone()),
            _ => None,
        })
        .collect()
}

/// The plan's read: an edit `e1` holding a bundle and `tracks`, each with its groups, and no
/// `play/`, then the edit's deletion.
fn reading(home: &Home, tracks: &[(&str, &[&str])]) {
    home.edit("e1");
    home.answer(200, json!({"bundles": [{"versionCode": 3}]}));
    home.answer(200, json!({}));
    let names: Vec<Value> = tracks
        .iter()
        .map(|(name, _)| json!({"track": name}))
        .collect();
    home.answer(200, json!({ "tracks": names }));
    for (_, groups) in tracks {
        home.answer(200, json!({ "googleGroups": groups }));
    }
    home.empty(204);
}

#[test]
fn provision_apply_creates_the_closed_track_and_adds_its_group_when_confirmed() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    reading(&home, &[]);
    home.edit("e2");
    home.answer(200, json!({"tracks": []}));
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    home.answer(200, json!({"id": "e2"}));
    let project = home.project(&[("droidless.yml", CLOSED_PROJECT)]);
    // Act
    let ran = apply(&home, &project, &["--yes", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let calls = home.calls();
    assert_eq!(
        calls[calls.len() - 5..],
        [
            format!("POST {}", APPLY_EDIT.trim_end_matches("/e2")),
            format!("GET {APPLY_EDIT}/tracks"),
            format!("POST {APPLY_EDIT}/tracks"),
            format!("PUT {APPLY_EDIT}/testers/alpha"),
            APPLY_COMMIT.to_string(),
        ]
    );
    assert_eq!(
        put_bodies(&home),
        [json!({"googleGroups": ["qa@example.com"]})]
    );
    let document = ran.json();
    assert_eq!(document["done"].as_array().unwrap().len(), 2);
    assert_eq!(document["committed"], true);
    assert_eq!(document["dryRun"], false);
    assert_eq!(document["failed"], Value::Null);
}

#[test]
fn provision_apply_is_exit_23_and_changes_nothing_when_no_input_is_set() {
    // Arrange
    let home = Home::new(&[]).with_play();
    reading(&home, &[]);
    let project = home.project(&[("droidless.yml", CLOSED_PROJECT)]);
    // Act
    let path = project.display().to_string();
    let ran = home.run(
        &["--no-input", "provision", "apply", "--project", &path],
        true,
    );
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(
        ran.messages.contains("Apply 2 step(s) to com.example.app?"),
        "{}",
        ran.messages
    );
    assert!(
        home.calls()
            .iter()
            .all(|call| call.starts_with("GET ") || call == EDITS || call == EDIT),
        "{:?}",
        home.calls()
    );
}

#[test]
fn provision_apply_lists_the_rest_as_left_when_a_step_fails() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    home.edit("e1");
    home.answer(200, json!({"bundles": [{"versionCode": 3}]}));
    home.answer(200, json!({}));
    home.answer(200, json!({"tracks": []}));
    home.answer(200, json!({"defaultLanguage": "en-US"}));
    home.answer(200, json!({"listings": []}));
    home.empty(204);
    home.answer(
        403,
        json!({"error": {"code": 403, "message": "no", "status": "PERMISSION_DENIED"}}),
    );
    let project = home.project(&[
        ("droidless.yml", CLOSED_PROJECT),
        ("play/data-safety.csv", b"a,b\n1,2\n"),
    ]);
    // Act
    let ran = apply(&home, &project, &["--yes", "--json"]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    let document = ran.json();
    assert_eq!(document["failed"]["step"]["area"], "data-safety");
    assert!(
        document["failed"]["error"]
            .as_str()
            .unwrap()
            .starts_with("[account]"),
        "{document}"
    );
    assert_eq!(document["done"], json!([]));
    let left: Vec<&str> = document["left"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["action"].as_str().unwrap())
        .collect();
    assert!(
        left.contains(&"create") && left.contains(&"add"),
        "{left:?}"
    );
    assert!(
        home.calls()
            .iter()
            .all(|call| !call.contains("/tracks") || call.starts_with("GET")),
        "{:?}",
        home.calls()
    );
}

#[test]
fn provision_apply_keeps_a_group_play_has_when_the_file_lacks_it() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    reading(&home, &[("beta", &["old@example.com"])]);
    home.edit("e2");
    home.answer(200, json!({"tracks": [{"track": "beta"}]}));
    home.answer(200, json!({"googleGroups": ["old@example.com"]}));
    home.answer(200, json!({}));
    home.answer(200, json!({"id": "e2"}));
    let project = home.project(&[("droidless.yml", BETA_PROJECT)]);
    // Act
    let ran = apply(&home, &project, &["--yes"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        put_bodies(&home),
        [json!({"googleGroups": ["old@example.com", "qa@example.com"]})]
    );
    assert!(ran.out.contains("Done: 1 step(s)."), "{}", ran.out);
}

#[test]
fn provision_apply_sends_no_listing_when_a_screenshot_group_got_shorter() {
    // Arrange
    let shot = |seed: u8| droidless_testkit::png(1080, 1920, false, seed);
    let hash = |seed: u8| droidless_testkit::sha256_hex(&shot(seed));
    let images = |hashes: &[String]| {
        let phone: Vec<Value> = hashes
            .iter()
            .enumerate()
            .map(|(at, hash)| json!({"id": format!("p{at}"), "sha256": hash}))
            .collect();
        let mut answers = vec![json!({"images": phone})];
        answers.extend((0..7).map(|_| json!({})));
        answers
    };
    let home = Home::new(&[]).with_play();
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    home.edit("e1");
    home.answer(200, json!({"bundles": [{"versionCode": 3}]}));
    home.answer(200, json!({}));
    home.answer(200, json!({"tracks": []}));
    home.answer(200, json!({"defaultLanguage": "en-US"}));
    home.answer(
        200,
        json!({"listings": [{"language": "en-US", "title": "T"}]}),
    );
    for answer in images(&[hash(1)]) {
        home.answer(200, answer);
    }
    home.empty(204);
    home.edit("e2");
    home.answer(200, json!({"defaultLanguage": "en-US"}));
    home.answer(
        200,
        json!({"listings": [{"language": "en-US", "title": "T"}]}),
    );
    for answer in images(&[hash(1), hash(2)]) {
        home.answer(200, answer);
    }
    home.empty(204);
    let one = shot(1);
    let project = home.project(&[
        ("droidless.yml", b"package: com.example.app\n"),
        ("play/listings/en-US/title.txt", b"T2\n"),
        (&format!("{PHONE}/01-s.png"), &one),
    ]);
    // Act
    let ran = apply(&home, &project, &["--yes", "--json"]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    let document = ran.json();
    assert_eq!(
        document["failed"]["error"],
        "[listing] the listing now drops images on Play \u{2014} run droidless store push, which asks first"
    );
    assert_eq!(document["committed"], false);
    let calls = home.calls();
    assert!(
        calls.iter().all(|call| call.starts_with("GET ")
            || call == EDITS
            || call == EDIT
            || call == &format!("DELETE {APPLY_EDIT}")),
        "{calls:?}"
    );
}

#[test]
fn provision_apply_is_exit_20_before_asking_when_a_blocker_stands() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[("droidless.yml", PROJECT_FILE)]);
    // Act
    let path = project.display().to_string();
    let ran = home.run(
        &["--no-input", "provision", "apply", "--project", &path],
        true,
    );
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[account] provision apply cannot start:"),
        "{}",
        ran.messages
    );
    assert!(ran.messages.contains("Blockers"), "{}", ran.messages);
    assert!(!ran.messages.contains("Apply "), "{}", ran.messages);
    assert_eq!(home.calls(), Vec::<String>::new());
}

#[test]
fn provision_apply_says_nothing_to_do_and_asks_nothing_when_all_is_in_place() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    holding_a_bundle(&home, json!(["dev@example.com"]));
    let project = home.project(&[("droidless.yml", PROJECT_FILE)]);
    // Act
    let path = project.display().to_string();
    let ran = home.run(
        &["--no-input", "provision", "apply", "--project", &path],
        true,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(ran.out.ends_with("Nothing to do.\n"), "{}", ran.out);
    assert!(home.calls().iter().all(|call| !call.starts_with("PUT ")));
}

#[test]
fn provision_apply_pushes_the_listing_when_the_plan_sends_it() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    for edit in ["e1", "e2"] {
        home.edit(edit);
        if edit == "e1" {
            home.answer(200, json!({"bundles": [{"versionCode": 3}]}));
            home.answer(200, json!({}));
            home.answer(200, json!({"tracks": []}));
        }
        home.answer(200, json!({"defaultLanguage": "en-US"}));
        home.answer(
            200,
            json!({"listings": [{"language": "en-US", "title": "T"}]}),
        );
        for _ in 0..8 {
            home.answer(200, json!({}));
        }
        if edit == "e2" {
            home.answer(200, json!({"language": "en-US", "title": "T2"}));
            home.answer(200, json!({"id": "e2"}));
        } else {
            home.empty(204);
        }
    }
    let project = home.project(&[
        ("droidless.yml", b"package: com.example.app\n"),
        ("play/listings/en-US/title.txt", b"T2\n"),
    ]);
    // Act
    let ran = apply(&home, &project, &["--yes"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let calls = home.calls();
    assert!(
        calls.contains(&format!("PUT {APPLY_EDIT}/listings/en-US")),
        "{calls:?}"
    );
    assert!(calls.contains(&APPLY_COMMIT.to_string()), "{calls:?}");
    assert!(calls.iter().all(|call| !call.contains("dataSafety")));
    assert!(ran.out.contains("Done: 1 step(s)."), "{}", ran.out);
}

#[test]
fn provision_apply_sends_nothing_and_asks_nothing_when_dry_run_is_set() {
    // Arrange
    let home = Home::new(&[]).with_play();
    reading(&home, &[]);
    let project = home.project(&[("droidless.yml", CLOSED_PROJECT)]);
    // Act
    let path = project.display().to_string();
    let ran = home.run(
        &[
            "--no-input",
            "provision",
            "apply",
            "--dry-run",
            "--project",
            &path,
            "--json",
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let document = ran.json();
    assert_eq!(document["dryRun"], true);
    assert_eq!(document["done"], json!([]));
    assert!(
        home.calls()
            .iter()
            .all(|call| call.starts_with("GET ") || call == EDITS || call == EDIT),
        "{:?}",
        home.calls()
    );
}

#[test]
fn provision_plan_is_exit_23_and_sends_nothing_when_the_vault_is_locked_under_no_input() {
    // Arrange
    let home = Home::new(&[PASS]).with_locked_play();
    let project = home.project(&[("droidless.yml", PROJECT_FILE)]);
    let path = project.display().to_string();
    let commands: [&[&str]; 1] = [&["provision", "plan", "--project", &path]];
    // Act
    let wrong = home.not_refused_to_ask(&commands);
    // Assert
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(home.asker.asked().is_empty());
    assert!(home.transport.sent().is_empty());
}
