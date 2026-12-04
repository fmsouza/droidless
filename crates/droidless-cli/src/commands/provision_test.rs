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

const APP_PROJECT: &[u8] = b"package: com.example.app\n";
const SUBSCRIPTIONS: &str = "/androidpublisher/v3/applications/com.example.app/subscriptions";
const PRO_YML: &str = r#"regionsVersion: "2022/02"
listings:
  - languageCode: en-US
    title: Pro
basePlans:
  - basePlanId: monthly
    state: ACTIVE
    autoRenewingBasePlanType:
      billingPeriodDuration: P1M
    regionalConfigs:
      - regionCode: US
        newSubscriberAvailability: true
        price: 4.99 USD
"#;

fn held_pro() -> Value {
    json!({
        "packageName": "com.example.app",
        "productId": "pro",
        "listings": [{"languageCode": "en-US", "title": "Pro"}],
        "basePlans": [{
            "basePlanId": "monthly",
            "state": "ACTIVE",
            "autoRenewingBasePlanType": {"billingPeriodDuration": "P1M"},
            "regionalConfigs": [{
                "regionCode": "US",
                "newSubscriberAvailability": true,
                "price": {"currencyCode": "USD", "units": "4", "nanos": 990_000_000}
            }]
        }]
    })
}

/// The plan's read of a project whose `play/` holds no listing: an edit `e1` holding a bundle,
/// no track, Play's empty listing, the edit's deletion, then the catalog's `answers`.
fn reading_catalog(home: &Home, answers: &[Value]) {
    home.edit("e1");
    home.answer(200, json!({"bundles": [{"versionCode": 3}]}));
    home.answer(200, json!({}));
    home.answer(200, json!({"tracks": []}));
    home.answer(200, json!({"defaultLanguage": "en-US"}));
    home.answer(200, json!({"listings": []}));
    home.empty(204);
    for answer in answers {
        home.answer(200, answer.clone());
    }
}

fn products_steps(document: &Value) -> Vec<Value> {
    document["steps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|step| step["area"] == "products")
        .cloned()
        .collect()
}

#[test]
fn provision_plan_lists_a_create_step_when_a_subscription_file_is_missing_on_play() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    reading_catalog(&home, &[json!({})]);
    let project = home.project(&[
        ("droidless.yml", APP_PROJECT),
        ("play/subscriptions/pro.yml", PRO_YML.as_bytes()),
    ]);
    // Act
    let ran = run(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let document = ran.json();
    let steps = products_steps(&document);
    assert_eq!(steps.len(), 1, "{steps:?}");
    assert_eq!(steps[0]["action"], "create");
    assert_eq!(steps[0]["subject"], "subscriptions/pro");
    assert_eq!(steps[0]["checked"], true);
    assert_eq!(
        home.calls().last().map(String::as_str),
        Some(&*format!("GET {SUBSCRIPTIONS}?pageSize=1000"))
    );
    assert!(
        document["notes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|note| !note.as_str().unwrap().contains("milestone 9")),
        "{document}"
    );
}

#[test]
fn provision_plan_keeps_one_none_step_when_play_holds_no_catalog_file() {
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
    let steps = products_steps(&ran.json());
    assert_eq!(steps.len(), 1, "{steps:?}");
    assert_eq!(steps[0]["action"], "none");
    assert_eq!(steps[0]["details"], "no products or subscriptions in play/");
    assert!(
        home.calls()
            .iter()
            .all(|call| !call.contains("/subscriptions") && !call.contains("/oneTimeProducts")),
        "{:?}",
        home.calls()
    );
}

#[test]
fn provision_plan_marks_a_play_only_subscription_as_drift_when_no_file_has_it() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    reading_catalog(&home, &[json!({"subscriptions": [held_pro()]}), json!({})]);
    let project = home.project(&[("droidless.yml", APP_PROJECT)]);
    std::fs::create_dir_all(project.join("play/subscriptions")).unwrap();
    // Act
    let ran = run(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let document = ran.json();
    assert_eq!(
        document["drift"],
        json!([{
            "area": "products",
            "subject": "subscriptions/pro",
            "details": "only on Play",
            "fix": "droidless store push --only products,subscriptions --prune",
        }])
    );
    let steps = products_steps(&document);
    assert_eq!(steps.len(), 1, "{steps:?}");
    assert_eq!(steps[0]["action"], "none");
}

#[test]
fn provision_apply_sends_the_catalog_when_the_products_area_has_steps() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    reading_catalog(&home, &[json!({})]);
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    let project = home.project(&[
        ("droidless.yml", APP_PROJECT),
        ("play/data-safety.csv", b"a,b\n1,2\n"),
        ("play/subscriptions/pro.yml", PRO_YML.as_bytes()),
    ]);
    // Act
    let ran = apply(&home, &project, &["--yes", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let calls = home.calls();
    let form = calls
        .iter()
        .position(|call| call.ends_with("/dataSafety"))
        .unwrap();
    let patch = calls
        .iter()
        .position(|call| call.starts_with(&format!("PATCH {SUBSCRIPTIONS}/pro?")))
        .unwrap();
    assert!(form < patch, "{calls:?}");
    assert_eq!(
        calls.last().map(String::as_str),
        Some(&*format!(
            "POST {SUBSCRIPTIONS}/pro/basePlans/monthly:activate"
        ))
    );
    let document = ran.json();
    let done: Vec<&str> = document["done"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["area"].as_str().unwrap())
        .collect();
    assert_eq!(done, ["data-safety", "products"]);
}

#[test]
fn provision_apply_refuses_a_deactivation_when_a_file_says_inactive() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    let catalog = [json!({"subscriptions": [held_pro()]}), json!({})];
    reading_catalog(&home, &catalog);
    for answer in &catalog {
        home.answer(200, answer.clone());
    }
    let inactive = PRO_YML.replace("state: ACTIVE", "state: INACTIVE");
    let project = home.project(&[
        ("droidless.yml", APP_PROJECT),
        ("play/subscriptions/pro.yml", inactive.as_bytes()),
    ]);
    // Act
    let ran = apply(&home, &project, &["--yes", "--json"]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    let document = ran.json();
    assert_eq!(
        document["failed"]["error"],
        "[listing] the products area now deactivates 1 item(s) \u{2014} run droidless store push --only products,subscriptions, which asks first"
    );
    assert_eq!(document["failed"]["step"]["subject"], "subscriptions/pro");
    let calls = home.calls();
    assert!(
        calls
            .iter()
            .all(|call| call.starts_with("GET ") || call == EDITS || call == EDIT),
        "{calls:?}"
    );
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.contains("/subscriptions?"))
            .count(),
        2
    );
}

/// `PRO_YML` with its base plan's `regionalConfigs` misspelled.
fn misspelled_pro() -> String {
    PRO_YML.replace("    regionalConfigs:\n", "    regionalConfig:\n")
}

const MISSPELLED_LINE: &str =
    "error  play/subscriptions/pro.yml  basePlans[].regionalConfig is not a field of BasePlan";

#[test]
fn provision_apply_is_exit_20_and_sends_nothing_when_a_catalog_file_has_an_unknown_key() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let pro = misspelled_pro();
    let project = home.project(&[
        ("droidless.yml", APP_PROJECT),
        ("play/subscriptions/pro.yml", pro.as_bytes()),
    ]);
    // Act
    let ran = apply(&home, &project, &["--yes"]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(ran.messages.contains(MISSPELLED_LINE), "{}", ran.messages);
    assert!(
        ran.messages.trim_end().ends_with(
            "[listing] play/ has 1 problem(s) \u{2014} fix them, then run droidless store validate"
        ),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn provision_plan_is_exit_20_before_any_read_when_a_catalog_file_has_an_unknown_key() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let pro = misspelled_pro();
    let project = home.project(&[
        ("droidless.yml", APP_PROJECT),
        ("play/subscriptions/pro.yml", pro.as_bytes()),
    ]);
    // Act
    let ran = run(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(ran.messages.contains(MISSPELLED_LINE), "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn provision_plan_is_exit_20_when_a_catalog_file_holds_a_base_plan_twice() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let twice = PRO_YML.replacen(
        "basePlans:\n",
        "basePlans:\n  - basePlanId: monthly\n    autoRenewingBasePlanType:\n      billingPeriodDuration: P1M\n",
        1,
    );
    let project = home.project(&[
        ("droidless.yml", APP_PROJECT),
        ("play/subscriptions/pro.yml", twice.as_bytes()),
    ]);
    // Act
    let ran = run(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages.contains("holds monthly twice"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

const DEV: &str = "1111111111111111111";
const CONSOLE_APP: &str = "2222222222222222222";
const CREATE_ARGS: &[&str] = &[
    "--developer",
    DEV,
    "--name",
    "Example",
    "--language",
    "en-US",
    "--accept",
    "developer-policies",
    "--accept",
    "export-laws",
];

/// The Console's app list once `com.example.app` exists.
fn listed() -> Value {
    json!({"1": [{
        "1": {"1": {"1": DEV}, "2": {"1": CONSOLE_APP}},
        "2": "Example",
        "5": "com.example.app",
    }]})
}

/// The Play API's account, as `with_play`'s key names it.
const API_ACCOUNT: &str = "bot@p1.iam.gserviceaccount.com";

/// The Console's users once the API account holds permissions for the app.
fn listed_users() -> Value {
    json!({"1": [{"1": API_ACCOUNT, "6": [{"1": {"1": CONSOLE_APP}, "2": [4]}]}]})
}

/// Scripts the answer to a token request, which each new Play client sends.
fn token(home: &Home) {
    home.answer(
        200,
        json!({"access_token": "ya29.play", "expires_in": 3599}),
    );
}

fn apply_with(home: &Home, project: &std::path::Path, before: &[&str], after: &[&str]) -> Ran {
    let path = project.display().to_string();
    let mut args: Vec<&str> = before.to_vec();
    args.extend(["provision", "apply", "--project", &path]);
    args.extend_from_slice(after);
    home.run(&args, false)
}

#[test]
fn provision_apply_creates_the_app_before_the_api_apply_when_a_session_is_held() {
    // Arrange
    let console = droidless_console::ScriptedConsole::new(DEV);
    console.answer("appSummaries", json!({}));
    console.answer("appSummaries", json!({}));
    console.answer("appSummaries", listed());
    console.answer("appSummaries", listed());
    console.answer("appSummaries", listed());
    console.answer("/users", json!({}));
    console.answer("/users", json!({}));
    console.answer("/users", listed_users());
    let home = Home::new(&[]).with_play().with_console(console.clone());
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    home.answer(404, json!({"error": {"code": 404, "message": "not found"}}));
    token(&home);
    home.edit("e1");
    home.answer(200, json!({"defaultLanguage": "en-US"}));
    home.empty(204);
    token(&home);
    reading(&home, &[]);
    home.edit("e2");
    home.answer(200, json!({"tracks": []}));
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    home.answer(200, json!({"id": "e2"}));
    let project = home.project(&[("droidless.yml", CLOSED_PROJECT)]);
    // Act
    let ran = apply_with(&home, &project, &["--yes"], CREATE_ARGS);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        console
            .actions()
            .contains(&droidless_console::ConsoleAction::Press(
                "Create app button"
            )),
        "{:?}",
        console.actions()
    );
    assert!(
        ran.messages.contains(&format!(
            "Created com.example.app as Console app {CONSOLE_APP}"
        )),
        "{}",
        ran.messages
    );
    let actions = console.actions();
    let created = actions
        .iter()
        .position(|action| *action == droidless_console::ConsoleAction::Press("Create app button"));
    let invited = actions
        .iter()
        .position(|action| *action == droidless_console::ConsoleAction::Press("Invite button"));
    assert!(created < invited && created.is_some(), "{actions:?}");
    let calls = home.calls();
    assert_eq!(
        calls.last().map(String::as_str),
        Some(APPLY_COMMIT),
        "{calls:?}"
    );
    assert!(
        calls.contains(&format!("PUT {APPLY_EDIT}/testers/alpha")),
        "{calls:?}"
    );
}

#[test]
fn provision_apply_keeps_the_app_step_a_checklist_when_accept_is_not_given() {
    // Arrange
    let console = droidless_console::ScriptedConsole::new(DEV);
    console.answer("appSummaries", json!({}));
    let home = Home::new(&[]).with_play().with_console(console.clone());
    home.answer(404, json!({"error": {"code": 404, "message": "not found"}}));
    let project = home.project(&[("droidless.yml", PROJECT_FILE)]);
    // Act
    let ran = apply_with(
        &home,
        &project,
        &["--yes"],
        &[
            "--developer",
            DEV,
            "--name",
            "Example",
            "--language",
            "en-US",
        ],
    );
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[account] provision apply cannot start:"),
        "{}",
        ran.messages
    );
    assert!(
        ran.messages.contains("without --accept"),
        "{}",
        ran.messages
    );
    assert_eq!(
        console.actions(),
        [droidless_console::ConsoleAction::Read(format!(
            "v1/developers/{DEV}/appSummaries?pageSize=500"
        ))],
        "only the app list is read"
    );
}

#[test]
fn provision_apply_invites_the_api_account_before_the_api_apply_when_the_console_lists_it() {
    // Arrange
    let console = droidless_console::ScriptedConsole::new(DEV);
    console.answer("appSummaries", listed());
    console.answer("appSummaries", listed());
    console.answer("appSummaries", listed());
    console.answer("/users", json!({}));
    console.answer("/users", json!({}));
    console.answer("/users", listed_users());
    let home = Home::new(&[]).with_play().with_console(console.clone());
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    home.answer(404, json!({"error": {"code": 404, "message": "not found"}}));
    token(&home);
    reading(&home, &[]);
    home.edit("e2");
    home.answer(200, json!({"tracks": []}));
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    home.answer(200, json!({"id": "e2"}));
    let project = home.project(&[("droidless.yml", CLOSED_PROJECT)]);
    // Act
    let ran = apply_with(&home, &project, &["--yes"], &["--developer", DEV]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        console
            .actions()
            .contains(&droidless_console::ConsoleAction::Enter(
                "invite email field",
                API_ACCOUNT.to_owned()
            )),
        "{:?}",
        console.actions()
    );
    assert!(
        ran.messages.contains(&format!(
            "First: access  invite  {API_ACCOUNT} [web], through Play Console; then the plan is made again and applied"
        )),
        "{}",
        ran.messages
    );
    assert!(
        ran.messages.contains(&format!(
            "Invited {API_ACCOUNT} to com.example.app through Play Console."
        )),
        "{}",
        ran.messages
    );
    assert!(!pressed_create(&console), "{:?}", console.actions());
    let calls = home.calls();
    assert_eq!(
        calls.last().map(String::as_str),
        Some(APPLY_COMMIT),
        "{calls:?}"
    );
}

#[test]
fn provision_apply_leaves_the_access_step_to_google_when_the_console_lists_the_account() {
    // Arrange
    let console = droidless_console::ScriptedConsole::new(DEV);
    console.answer("appSummaries", listed());
    console.answer("appSummaries", listed());
    console.answer("/users", listed_users());
    let home = Home::new(&[]).with_play().with_console(console.clone());
    home.answer(404, json!({"error": {"code": 404, "message": "not found"}}));
    let project = home.project(&[("droidless.yml", PROJECT_FILE)]);
    // Act
    let ran = apply_with(&home, &project, &["--yes"], CREATE_ARGS);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("already has access to com.example.app"),
        "{}",
        ran.messages
    );
    assert!(
        !console
            .actions()
            .iter()
            .any(|action| matches!(action, droidless_console::ConsoleAction::Open(_))),
        "{:?}",
        console.actions()
    );
}

#[test]
fn provision_apply_invites_nothing_when_the_answer_is_no() {
    // Arrange
    let console = droidless_console::ScriptedConsole::new(DEV);
    console.answer("appSummaries", listed());
    console.answer("appSummaries", listed());
    console.answer("/users", json!({}));
    let home = Home::new(&[]).with_play().with_console(console.clone());
    home.answer(404, json!({"error": {"code": 404, "message": "not found"}}));
    let project = home.project(&[("droidless.yml", PROJECT_FILE)]);
    // Act
    let path = project.display().to_string();
    let args = ["provision", "apply", "--project", &path, "--developer", DEV];
    let ran = home.run_typing(&args, true, "n\n");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(ran.out.contains("Nothing was applied."), "{}", ran.out);
    assert!(
        !console
            .actions()
            .iter()
            .any(|action| matches!(action, droidless_console::ConsoleAction::Open(_))),
        "{:?}",
        console.actions()
    );
}

#[test]
fn provision_apply_creates_no_app_when_dry_run_is_set() {
    // Arrange
    let console = droidless_console::ScriptedConsole::new(DEV);
    let home = Home::new(&[]).with_play().with_console(console.clone());
    home.answer(404, json!({"error": {"code": 404, "message": "not found"}}));
    let project = home.project(&[("droidless.yml", PROJECT_FILE)]);
    // Act
    let mut after = CREATE_ARGS.to_vec();
    after.push("--dry-run");
    let ran = apply_with(&home, &project, &["--yes"], &after);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(console.actions().is_empty(), "{:?}", console.actions());
}

/// Whether the Console was asked to press the Create app button.
fn pressed_create(console: &droidless_console::ScriptedConsole) -> bool {
    console
        .actions()
        .contains(&droidless_console::ConsoleAction::Press(
            "Create app button",
        ))
}

#[test]
fn provision_apply_presses_nothing_when_no_input_is_set_without_yes() {
    // Arrange
    let console = droidless_console::ScriptedConsole::new(DEV);
    console.answer("appSummaries", json!({}));
    console.answer("appSummaries", json!({}));
    console.answer("/users", json!({}));
    let home = Home::new(&[]).with_play().with_console(console.clone());
    home.answer(404, json!({"error": {"code": 404, "message": "not found"}}));
    let project = home.project(&[("droidless.yml", CLOSED_PROJECT)]);
    // Act
    let path = project.display().to_string();
    let mut args = vec!["--no-input", "provision", "apply", "--project", &path];
    args.extend_from_slice(CREATE_ARGS);
    let ran = home.run(&args, true);
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("Play Console apps cannot be deleted."),
        "{}",
        ran.messages
    );
    assert!(!pressed_create(&console), "{:?}", console.actions());
}

#[test]
fn provision_apply_creates_nothing_when_the_answer_is_no() {
    // Arrange
    let console = droidless_console::ScriptedConsole::new(DEV);
    console.answer("appSummaries", json!({}));
    console.answer("appSummaries", json!({}));
    console.answer("/users", json!({}));
    let home = Home::new(&[]).with_play().with_console(console.clone());
    home.answer(404, json!({"error": {"code": 404, "message": "not found"}}));
    let project = home.project(&[("droidless.yml", CLOSED_PROJECT)]);
    // Act
    let path = project.display().to_string();
    let mut args = vec!["provision", "apply", "--project", &path];
    args.extend_from_slice(CREATE_ARGS);
    let ran = home.run_typing(&args, true, "n\n");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(ran.out.contains("Nothing was applied."), "{}", ran.out);
    assert!(
        ran.messages.contains("app  create  com.example.app [web]"),
        "{}",
        ran.messages
    );
    assert!(!pressed_create(&console), "{:?}", console.actions());
}

#[test]
fn provision_apply_is_a_usage_error_when_an_accept_name_is_unknown() {
    // Arrange
    let console = droidless_console::ScriptedConsole::new(DEV);
    let home = Home::new(&[]).with_play().with_console(console.clone());
    let project = home.project(&[("droidless.yml", PROJECT_FILE)]);
    // Act
    let ran = apply_with(&home, &project, &["--yes"], &["--accept", "all-of-them"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(ran.messages.contains("all-of-them"), "{}", ran.messages);
    assert!(home.calls().is_empty(), "{:?}", home.calls());
    assert!(console.actions().is_empty(), "{:?}", console.actions());
}

#[test]
fn provision_apply_stops_with_24_after_the_create_when_the_account_is_listed_without_the_app() {
    // Arrange
    let console = droidless_console::ScriptedConsole::new(DEV);
    console.answer("appSummaries", json!({}));
    console.answer("appSummaries", json!({}));
    console.answer("appSummaries", listed());
    console.answer("appSummaries", listed());
    console.answer(
        "/users",
        json!({"1": [{"1": API_ACCOUNT, "6": [{"1": {"1": "3333333333333333333"}, "2": [4]}]}]}),
    );
    let home = Home::new(&[]).with_play().with_console(console.clone());
    home.answer(404, json!({"error": {"code": 404, "message": "not found"}}));
    let project = home.project(&[("droidless.yml", CLOSED_PROJECT)]);
    // Act
    let ran = apply_with(&home, &project, &["--yes"], CREATE_ARGS);
    // Assert
    assert_eq!(ran.code, 24, "{}", ran.messages);
    assert!(pressed_create(&console), "{:?}", console.actions());
    assert!(
        !console
            .actions()
            .contains(&droidless_console::ConsoleAction::Press("Invite button")),
        "{:?}",
        console.actions()
    );
    assert_eq!(
        home.calls(),
        [EDITS.to_owned()],
        "no language call, no apply"
    );
    for wanted in [
        "created com.example.app as Console app",
        "is listed without permissions for com.example.app",
        "Give the API account the app",
        "droidless provision apply",
        "--default-language en-US",
    ] {
        assert!(ran.messages.contains(wanted), "{wanted}: {}", ran.messages);
    }
}

#[test]
fn provision_apply_prints_the_access_step_as_a_checklist_when_no_session_is_held() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(404, json!({"error": {"code": 404, "message": "not found"}}));
    let project = home.project(&[("droidless.yml", CLOSED_PROJECT)]);
    // Act
    let ran = apply_with(&home, &project, &["--yes"], CREATE_ARGS);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("access  manual  invite the API account to Play [web]"),
        "{}",
        ran.messages
    );
    assert!(
        ran.messages.contains("no Play Console session"),
        "{}",
        ran.messages
    );
    assert_eq!(home.calls(), [EDITS.to_owned()]);
}

#[test]
fn provision_apply_names_create_and_invite_in_one_first_line_when_the_app_is_new() {
    // Arrange
    let console = droidless_console::ScriptedConsole::new(DEV);
    console.answer("appSummaries", json!({}));
    console.answer("appSummaries", json!({}));
    console.answer("/users", json!({}));
    let home = Home::new(&[]).with_play().with_console(console.clone());
    home.answer(404, json!({"error": {"code": 404, "message": "not found"}}));
    let project = home.project(&[("droidless.yml", CLOSED_PROJECT)]);
    // Act
    let path = project.display().to_string();
    let mut args = vec!["provision", "apply", "--project", &path];
    args.extend_from_slice(CREATE_ARGS);
    let ran = home.run_typing(&args, true, "n\n");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "First: app  create  com.example.app [web], then access  invite  {API_ACCOUNT} [web], through Play Console; then the plan is made again and applied"
        )),
        "{}",
        ran.messages
    );
    assert_eq!(
        ran.messages.matches("First:").count(),
        1,
        "{}",
        ran.messages
    );
}

const PRIVACY: &str = "https://example.com/privacy";
/// The Console's ID of the internal track.
const INTERNAL: &str = "4700000000000000001";
/// The Console's ID of the email list `provision apply` creates.
const LIST: &str = "4444444444444444444";
const LIST_NAME: &str = "com.example.app internal testers";
/// `play/app.yml` declaring a privacy policy and no ads.
const DECLARING: (&str, &[u8]) = (
    "play/app.yml",
    b"package: com.example.app\ndeclarations:\n  privacyPolicy: https://example.com/privacy\n  ads: false\n",
);
/// `droidless.yml` naming one internal tester.
const INTERNAL_TESTERS: &[u8] =
    b"package: com.example.app\ntesting:\n  internal:\n    testers: [a@example.com]\n";

/// Queues what the Console answers when the app holds no ads and nothing else, its privacy policy
/// reads back once saved, and the internal track holds no list until the created one is put on it.
fn console_without_declarations_or_lists() -> droidless_console::ScriptedConsole {
    use droidless_console::answers;
    let console = droidless_console::ScriptedConsole::new(DEV);
    let held = droidless_manifest::Declarations {
        ads: Some(false),
        ..droidless_manifest::Declarations::default()
    };
    console.holds(CONSOLE_APP, "com.example.app", &held);
    console.answer(
        "privacyPolicy:startupData",
        answers::privacy_policy(Some(PRIVACY)),
    );
    console.answer(
        "appSummaries",
        answers::apps(DEV, &[(CONSOLE_APP, "com.example.app")]),
    );
    for lists in [&[][..], &[LIST][..]] {
        console.answer(
            "/tracks",
            answers::tracks(&[answers::track(INTERNAL, "internal", lists, &[], false)]),
        );
    }
    console.answer("emaillists", answers::email_lists(DEV, &[]));
    for _ in 0..2 {
        console.answer(
            "emaillists",
            answers::email_lists(DEV, &[(LIST, LIST_NAME, &["a@example.com"])]),
        );
    }
    console
}

/// The steps of `document`'s array `key` as `(area, subject)`.
fn steps_of(document: &Value, key: &str) -> Vec<(String, String)> {
    document[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| {
            (
                step["area"].as_str().unwrap().to_owned(),
                step["subject"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn position(
    console: &droidless_console::ScriptedConsole,
    wanted: &droidless_console::ConsoleAction,
) -> Option<usize> {
    console.actions().iter().position(|action| action == wanted)
}

#[test]
fn apply_runs_web_steps_when_a_session_is_held() {
    // Arrange
    use droidless_console::ConsoleAction;
    let console = console_without_declarations_or_lists();
    let home = Home::new(&[]).with_play().with_console(console.clone());
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    holding_a_bundle(&home, json!([]));
    let project = home.project(&[("droidless.yml", INTERNAL_TESTERS), DECLARING]);
    // Act
    let ran = apply_with(&home, &project, &["--yes", "--json"], &["--developer", DEV]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let fill = ConsoleAction::Fill("privacy policy field", PRIVACY.to_owned());
    let create = ConsoleAction::Press("Create button");
    let tick = ConsoleAction::CheckLabelled("email list checkbox", LIST_NAME.to_owned(), true);
    let (filled, created, ticked) = (
        position(&console, &fill),
        position(&console, &create),
        position(&console, &tick),
    );
    assert!(
        filled.is_some() && filled < created && created < ticked,
        "{:?}",
        console.actions()
    );
    assert!(
        console.actions().contains(&ConsoleAction::Enter(
            "email addresses field",
            "a@example.com".to_owned()
        )),
        "{:?}",
        console.actions()
    );
    let document = ran.json();
    assert_eq!(document["failed"], Value::Null);
    assert_eq!(
        steps_of(&document, "done"),
        [
            (
                "declarations".to_owned(),
                "app content declarations".to_owned()
            ),
            ("testing".to_owned(), "internal testers".to_owned()),
        ]
    );
    assert_eq!(document["left"], json!([]));
    assert!(
        home.calls().iter().all(|call| !call.starts_with("PUT ")),
        "no API change: {:?}",
        home.calls()
    );
}

#[test]
fn apply_runs_the_app_and_access_steps_before_the_api_apply_when_a_session_is_held() {
    // Arrange
    use droidless_console::{ConsoleAction, answers};
    let console = droidless_console::ScriptedConsole::new(DEV);
    console.answer("appSummaries", json!({}));
    console.answer("appSummaries", json!({}));
    console.answer("appSummaries", listed());
    console.answer("appSummaries", listed());
    console.answer("appSummaries", listed());
    console.answer("/users", json!({}));
    console.answer("/users", json!({}));
    console.answer("/users", listed_users());
    console.holds(
        CONSOLE_APP,
        "com.example.app",
        &droidless_manifest::Declarations {
            ads: Some(false),
            ..droidless_manifest::Declarations::default()
        },
    );
    console.answer(
        "privacyPolicy:startupData",
        answers::privacy_policy(Some(PRIVACY)),
    );
    let home = Home::new(&[]).with_play().with_console(console.clone());
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    home.answer(404, json!({"error": {"code": 404, "message": "not found"}}));
    token(&home);
    home.edit("e1");
    home.answer(200, json!({"defaultLanguage": "en-US"}));
    home.empty(204);
    token(&home);
    home.edit("e1");
    home.answer(200, json!({"bundles": []}));
    home.answer(200, json!({}));
    home.answer(200, json!({"tracks": []}));
    home.answer(200, json!({"defaultLanguage": "en-US"}));
    home.answer(200, json!({"listings": []}));
    home.empty(204);
    home.edit("e2");
    home.answer(200, json!({"tracks": []}));
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    home.answer(200, json!({"id": "e2"}));
    let project = home.project(&[("droidless.yml", CLOSED_PROJECT), DECLARING]);
    // Act
    let ran = apply_with(&home, &project, &["--yes", "--json"], CREATE_ARGS);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let created = position(&console, &ConsoleAction::Press("Create app button"));
    let invited = position(&console, &ConsoleAction::Press("Invite button"));
    let declared = position(
        &console,
        &ConsoleAction::Fill("privacy policy field", PRIVACY.to_owned()),
    );
    assert!(
        created.is_some() && created < invited && invited < declared,
        "{:?}",
        console.actions()
    );
    let calls = home.calls();
    assert!(calls.contains(&APPLY_COMMIT.to_owned()), "{calls:?}");
    let document = ran.json();
    assert_eq!(
        steps_of(&document, "done"),
        [
            ("testing".to_owned(), "alpha".to_owned()),
            ("testing".to_owned(), "qa@example.com to alpha".to_owned()),
            (
                "declarations".to_owned(),
                "app content declarations".to_owned()
            ),
        ]
    );
}

#[test]
fn apply_prints_checklists_when_no_session_is_held() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    holding_a_bundle(&home, json!([]));
    let project = home.project(&[("droidless.yml", INTERNAL_TESTERS), DECLARING]);
    // Act
    let ran = apply_with(&home, &project, &["--yes", "--json"], &["--developer", DEV]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "Note: no Play Console session, so the declarations and the internal testers stay checklists; run droidless auth login"
        ),
        "{}",
        ran.messages
    );
    let document = ran.json();
    let app_list = format!("https://play.google.com/console/u/0/developers/{DEV}/app-list");
    assert_eq!(
        document["left"],
        json!([
            {
                "area": "declarations",
                "action": "manual",
                "subject": "app content declarations",
                "details": "only the Play Console holds them",
                "web": true,
                "checked": false,
                "checklist": {
                    "title": "Fill in the declarations",
                    "steps": [
                        "Open the app, then Policy and programs, App content",
                        "Answer each declaration the page lists",
                    ],
                    "console": app_list,
                },
            },
            {
                "area": "testing",
                "action": "manual",
                "subject": "internal testers",
                "details": "email lists have no API: a@example.com",
                "web": true,
                "checked": false,
                "checklist": {
                    "title": "Set the internal testers",
                    "steps": [
                        "Open the app, then Test and release, Testing, Internal testing",
                        "Open the Testers tab and add the email list",
                    ],
                    "console": "https://play.google.com/console",
                },
            },
        ])
    );
    assert_eq!(document["done"], json!([]));
}

#[test]
fn apply_notes_the_console_steps_and_goes_on_when_the_session_is_gone() {
    // Arrange
    let home = Home::new(&[]).with_play().with_console_opening(DEV, || {
        Err(droidless_core::Error::new(
            droidless_core::Stage::WebSession,
            "the Play Console session has ended: Google shows its sign-in page",
        )
        .with_fix("run droidless auth login"))
    });
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    holding_a_bundle(&home, json!([]));
    let project = home.project(&[("droidless.yml", INTERNAL_TESTERS), DECLARING]);
    // Act
    let ran = apply_with(&home, &project, &["--yes", "--json"], &["--developer", DEV]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "Note: the Play Console session has ended: Google shows its sign-in page, so the declarations and the internal testers stay checklists; run droidless auth login"
        ),
        "{}",
        ran.messages
    );
    assert_eq!(
        steps_of(&ran.json(), "left"),
        [
            (
                "declarations".to_owned(),
                "app content declarations".to_owned()
            ),
            ("testing".to_owned(), "internal testers".to_owned()),
        ]
    );
}

#[test]
fn apply_puts_the_list_that_holds_the_testers_on_internal_when_one_exists() {
    // Arrange
    use droidless_console::{ConsoleAction, answers};
    let console = droidless_console::ScriptedConsole::new(DEV);
    console.answer(
        "appSummaries",
        answers::apps(DEV, &[(CONSOLE_APP, "com.example.app")]),
    );
    for lists in [&[][..], &[LIST][..]] {
        console.answer(
            "/tracks",
            answers::tracks(&[answers::track(INTERNAL, "internal", lists, &[], false)]),
        );
    }
    console.answer(
        "emaillists",
        answers::email_lists(DEV, &[(LIST, "QA team", &["A@example.com"])]),
    );
    let home = Home::new(&[]).with_play().with_console(console.clone());
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    holding_a_bundle(&home, json!([]));
    let project = home.project(&[("droidless.yml", INTERNAL_TESTERS)]);
    // Act
    let ran = apply_with(&home, &project, &["--yes", "--json"], &["--developer", DEV]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let actions = console.actions();
    assert!(
        actions.contains(&ConsoleAction::CheckLabelled(
            "email list checkbox",
            "QA team".to_owned(),
            true
        )),
        "{actions:?}"
    );
    assert!(
        !actions.contains(&ConsoleAction::Press("Create button")),
        "{actions:?}"
    );
    let document = ran.json();
    assert_eq!(document["done"][0]["action"], "add");
    assert_eq!(
        document["done"][0]["details"],
        "put the email list QA team on internal"
    );
}

/// `droidless.yml` naming one internal tester and a closed track alpha with one group.
const INTERNAL_AND_ALPHA: &[u8] = b"package: com.example.app\ntesting:\n  internal:\n    testers: [a@example.com]\n  closed:\n    - track: alpha\n      groups: [qa@example.com]\n";

/// The plan's read of an app with no bundle and no track, and a `play/` with only `app.yml`;
/// then the apply's edit `e2`, which creates alpha, puts its group and commits.
fn reading_then_alpha(home: &Home) {
    home.edit("e1");
    home.answer(200, json!({"bundles": []}));
    home.answer(200, json!({}));
    home.answer(200, json!({"tracks": []}));
    home.answer(200, json!({"defaultLanguage": "en-US"}));
    home.answer(200, json!({"listings": []}));
    home.empty(204);
    home.edit("e2");
    home.answer(200, json!({"tracks": []}));
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    home.answer(200, json!({"id": "e2"}));
}

/// The Console's form steps: what it opens, fills, enters, ticks and presses.
fn form_actions(
    console: &droidless_console::ScriptedConsole,
) -> Vec<droidless_console::ConsoleAction> {
    use droidless_console::ConsoleAction;
    console
        .actions()
        .into_iter()
        .filter(|action| !matches!(action, ConsoleAction::Read(_)))
        .collect()
}

#[test]
fn apply_leaves_the_internal_testers_a_checklist_when_the_console_has_no_internal_track() {
    // Arrange
    use droidless_console::answers;
    let console = droidless_console::ScriptedConsole::new(DEV);
    console.answer(
        "appSummaries",
        answers::apps(DEV, &[(CONSOLE_APP, "com.example.app")]),
    );
    console.answer(
        "/tracks",
        answers::tracks(&[answers::track(INTERNAL, "beta", &[], &[], false)]),
    );
    let home = Home::new(&[]).with_play().with_console(console.clone());
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    reading(&home, &[]);
    home.edit("e2");
    home.answer(200, json!({"tracks": []}));
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    home.answer(200, json!({"id": "e2"}));
    let project = home.project(&[("droidless.yml", INTERNAL_AND_ALPHA)]);
    // Act
    let ran = apply_with(&home, &project, &["--yes", "--json"], &["--developer", DEV]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        home.calls().contains(&APPLY_COMMIT.to_owned()),
        "{:?}",
        home.calls()
    );
    assert!(
        ran.messages.contains(
            "Note: the Console's tracks of com.example.app have no internal track, so the internal testers stay a checklist"
        ),
        "{}",
        ran.messages
    );
    assert!(!ran.messages.contains("--track"), "{}", ran.messages);
    let document = ran.json();
    let left = document["left"].as_array().unwrap();
    let testers = left
        .iter()
        .find(|step| step["subject"] == "internal testers")
        .unwrap();
    assert_eq!(testers["action"], "manual");
    assert_eq!(testers["checklist"]["title"], "Set the internal testers");
    assert!(form_actions(&console).is_empty(), "{:?}", console.actions());
}

#[test]
fn write_does_nothing_when_dry_run() {
    // Arrange
    use droidless_console::answers;
    let console = droidless_console::ScriptedConsole::new(DEV);
    console.holds(
        CONSOLE_APP,
        "com.example.app",
        &droidless_manifest::Declarations {
            ads: Some(false),
            ..droidless_manifest::Declarations::default()
        },
    );
    console.answer(
        "appSummaries",
        answers::apps(DEV, &[(CONSOLE_APP, "com.example.app")]),
    );
    console.answer(
        "/tracks",
        answers::tracks(&[answers::track(INTERNAL, "internal", &[], &[], false)]),
    );
    console.answer("emaillists", answers::email_lists(DEV, &[]));
    let home = Home::new(&[]).with_play().with_console(console.clone());
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    holding_a_bundle(&home, json!([]));
    let project = home.project(&[("droidless.yml", INTERNAL_TESTERS), DECLARING]);
    // Act
    let ran = apply_with(&home, &project, &[], &["--developer", DEV, "--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(form_actions(&console).is_empty(), "{:?}", console.actions());
    assert!(
        ran.out
            .contains("declarations  send  app content declarations [web] (checked)\n    1 change(s) to save in Play Console"),
        "{}",
        ran.out
    );
    assert!(
        ran.out.contains(&format!(
            "testing  create  internal testers [web] (checked)\n    create the email list {LIST_NAME} with 1 address(es), then put it on internal"
        )),
        "{}",
        ran.out
    );
    assert!(
        ran.out
            .contains("Dry run: 2 step(s) would be applied; nothing was sent."),
        "{}",
        ran.out
    );
    assert!(home.calls().iter().all(|call| !call.starts_with("PUT ")));
}

#[test]
fn apply_reports_what_landed_and_skips_the_testers_when_a_declaration_does_not_read_back() {
    // Arrange
    use droidless_console::{ConsoleAction, answers};
    let console = droidless_console::ScriptedConsole::new(DEV);
    console.holds(
        CONSOLE_APP,
        "com.example.app",
        &droidless_manifest::Declarations {
            ads: Some(false),
            ..droidless_manifest::Declarations::default()
        },
    );
    console.answer("privacyPolicy:startupData", answers::privacy_policy(None));
    console.answer(
        "appSummaries",
        answers::apps(DEV, &[(CONSOLE_APP, "com.example.app")]),
    );
    console.answer(
        "/tracks",
        answers::tracks(&[answers::track(INTERNAL, "internal", &[], &[], false)]),
    );
    console.answer("emaillists", answers::email_lists(DEV, &[]));
    let home = Home::new(&[]).with_play().with_console(console.clone());
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    reading_then_alpha(&home);
    let project = home.project(&[("droidless.yml", INTERNAL_AND_ALPHA), DECLARING]);
    // Act
    let ran = apply_with(&home, &project, &["--yes", "--json"], &["--developer", DEV]);
    // Assert
    assert_eq!(ran.code, 26, "{}", ran.messages);
    assert!(
        home.calls().contains(&APPLY_COMMIT.to_owned()),
        "{:?}",
        home.calls()
    );
    let document = ran.json();
    assert_eq!(
        steps_of(&document, "done"),
        [
            ("testing".to_owned(), "alpha".to_owned()),
            ("testing".to_owned(), "qa@example.com to alpha".to_owned()),
        ]
    );
    assert_eq!(document["failed"]["step"]["area"], "declarations");
    let left = steps_of(&document, "left");
    assert!(
        left.contains(&("testing".to_owned(), "internal testers".to_owned()))
            && !left.iter().any(|(area, _)| area == "declarations"),
        "{left:?}"
    );
    let actions = console.actions();
    assert!(
        !actions.contains(&ConsoleAction::Press("Create button"))
            && !actions
                .iter()
                .any(|action| matches!(action, ConsoleAction::CheckLabelled(..))),
        "{actions:?}"
    );
}

#[test]
fn apply_names_the_created_list_when_the_track_does_not_read_it_back() {
    // Arrange
    use droidless_console::answers;
    let console = droidless_console::ScriptedConsole::new(DEV);
    console.answer(
        "appSummaries",
        answers::apps(DEV, &[(CONSOLE_APP, "com.example.app")]),
    );
    for _ in 0..2 {
        console.answer(
            "/tracks",
            answers::tracks(&[answers::track(INTERNAL, "internal", &[], &[], false)]),
        );
    }
    console.answer("emaillists", answers::email_lists(DEV, &[]));
    for _ in 0..2 {
        console.answer(
            "emaillists",
            answers::email_lists(DEV, &[(LIST, LIST_NAME, &["a@example.com"])]),
        );
    }
    let home = Home::new(&[]).with_play().with_console(console.clone());
    home.system_with(&["DROIDLESS_UPLOAD_KEYSTORE"]);
    holding_a_bundle(&home, json!([]));
    let project = home.project(&[("droidless.yml", INTERNAL_TESTERS)]);
    // Act
    let ran = apply_with(&home, &project, &["--yes"], &["--developer", DEV]);
    // Assert
    assert_eq!(ran.code, 26, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[web] created the email list {LIST_NAME}, but the email lists of the track: sent"
        )),
        "{}",
        ran.messages
    );
}
