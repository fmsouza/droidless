use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::home::{Home, Ran};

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
