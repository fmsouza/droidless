use droidless_http::{Body, Method};
use serde_json::{Value, json};

use crate::home::{Home, PASS, Ran};

const APP: &str = "com.example.app";
const EDITS: &str = "/androidpublisher/v3/applications/com.example.app/edits";
const COMMIT: &str = "e1:commit?changesInReviewBehavior=ERROR_IF_IN_REVIEW";

fn run(home: &Home, args: &[&str]) -> Ran {
    home.run(args, false)
}

/// A home whose edit `e1` lists `tracks`.
fn listing(tracks: Value) -> Home {
    let home = Home::new(&[]).with_play();
    home.edit("e1");
    home.answer(200, json!({"tracks": tracks}));
    home
}

/// The JSON bodies of the `POST`s to `tracks` sent.
fn created(home: &Home) -> Vec<Value> {
    home.transport
        .sent()
        .iter()
        .filter(|request| request.method == Method::Post && request.url.path().ends_with("/tracks"))
        .map(|request| match &request.body {
            Body::Json(value) => value.clone(),
            other => panic!("not a JSON body: {other:?}"),
        })
        .collect()
}

#[test]
fn tracks_list_prints_every_release_when_the_app_has_three_tracks() {
    // Arrange
    let home = listing(json!([
        {"track": "production", "releases": [
            {"status": "inProgress", "versionCodes": ["12", "13"], "userFraction": 0.25},
            {"status": "completed", "versionCodes": ["11"]},
        ]},
        {"track": "internal", "releases": [{"status": "draft"}]},
        {"track": "beta"},
    ]));
    home.empty(204);
    // Act
    let ran = run(&home, &["tracks", "list", "--app", APP]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        "production  inProgress  12,13  0.25\n\
         production  completed  11\n\
         internal  draft  -\n\
         beta  (empty)\n"
    );
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/tracks"),
            format!("DELETE {EDITS}/e1"),
        ]
    );
}

#[test]
fn tracks_list_names_the_package_and_every_track_when_in_json_mode() {
    // Arrange
    let home = listing(json!([{"track": "beta"}]));
    home.empty(204);
    // Act
    let ran = run(&home, &["tracks", "list", "--app", APP, "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json(),
        json!({"packageName": APP, "tracks": [{"track": "beta"}]})
    );
}

#[test]
fn tracks_show_prints_the_track_as_google_sends_it_when_in_json_mode() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.edit("e1");
    home.answer(
        200,
        json!({"track": "internal", "releases": [{"status": "completed", "versionCodes": ["7"]}]}),
    );
    home.empty(204);
    // Act
    let ran = run(
        &home,
        &["tracks", "show", "internal", "--app", APP, "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json(),
        json!({"track": "internal", "releases": [{"status": "completed", "versionCodes": ["7"]}]})
    );
    assert_eq!(home.calls()[1], format!("GET {EDITS}/e1/tracks/internal"));
}

#[test]
fn tracks_show_is_exit_20_when_the_track_does_not_exist() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.edit("e1");
    home.answer(
        404,
        json!({"error": {"code": 404, "message": "Track not found", "status": "NOT_FOUND"}}),
    );
    home.empty(204);
    // Act
    let ran = run(&home, &["tracks", "show", "nope", "--app", APP]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(ran.messages.starts_with("[account] "), "{}", ran.messages);
}

#[test]
fn tracks_create_sends_a_closed_wear_track_when_the_name_has_the_wear_prefix() {
    // Arrange
    let home = listing(json!([{"track": "internal"}]));
    home.answer(200, json!({"track": "wear:beta"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(
        &home,
        &["tracks", "create", "wear:beta", "--app", APP, "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        created(&home),
        [json!({"formFactor": "WEAR", "track": "wear:beta", "type": "CLOSED_TESTING"})]
    );
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/tracks"),
            format!("POST {EDITS}/e1/tracks"),
            format!("POST {EDITS}/{COMMIT}"),
        ]
    );
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP,
            "track": "wear:beta",
            "formFactor": "WEAR",
            "created": true,
            "dryRun": false,
            "committed": true,
        })
    );
}

#[test]
fn tracks_create_sends_an_automotive_track_when_the_name_has_the_automotive_prefix() {
    // Arrange
    let home = listing(json!([]));
    home.answer(200, json!({"track": "automotive:beta"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(
        &home,
        &["tracks", "create", "automotive:beta", "--app", APP],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        created(&home),
        [json!({"formFactor": "AUTOMOTIVE", "track": "automotive:beta", "type": "CLOSED_TESTING"})]
    );
    assert_eq!(
        ran.out,
        "Created track automotive:beta in com.example.app.\n"
    );
}

#[test]
fn tracks_create_sends_a_default_track_when_the_name_has_no_prefix() {
    // Arrange
    let home = listing(json!([]));
    home.answer(200, json!({"track": "beta"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(&home, &["tracks", "create", "beta", "--app", APP]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        created(&home),
        [json!({"formFactor": "DEFAULT", "track": "beta", "type": "CLOSED_TESTING"})]
    );
}

#[test]
fn tracks_create_is_a_usage_error_when_the_form_factor_is_one_the_api_does_not_create() {
    // Arrange
    let names = ["tv:beta", "android_xr:beta"];
    // Act
    let ran: Vec<(u8, String, usize)> = names
        .iter()
        .map(|name| {
            let home = Home::new(&[]).with_play();
            let ran = run(&home, &["tracks", "create", name, "--app", APP]);
            (
                ran.code,
                ran.messages.trim_end().to_owned(),
                home.transport.sent().len(),
            )
        })
        .collect();
    // Assert
    let refusal = "[usage] the API creates closed tracks only for the default, wear and automotive \
                   form factors — create tv and android_xr tracks in Play Console";
    assert_eq!(
        ran,
        [(64, refusal.to_owned(), 0), (64, refusal.to_owned(), 0)]
    );
}

#[test]
fn tracks_create_is_a_usage_error_when_the_prefix_is_not_a_form_factor() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["tracks", "create", "phone:beta", "--app", APP]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert_eq!(
        ran.messages.trim_end(),
        "[usage] the track name starts with \"phone\", which is not a form factor prefix — use \
         the prefix wear:, automotive:, tv: or android_xr:, or no prefix"
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn tracks_create_creates_nothing_when_the_track_exists() {
    // Arrange
    let home = listing(json!([{"track": "beta"}]));
    home.empty(204);
    // Act
    let ran = run(&home, &["tracks", "create", "beta", "--app", APP, "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(created(&home).is_empty());
    assert_eq!(
        home.calls().last().map(String::as_str),
        Some(format!("DELETE {EDITS}/e1").as_str())
    );
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP,
            "track": "beta",
            "formFactor": "DEFAULT",
            "created": false,
            "dryRun": false,
            "committed": false,
        })
    );
}

#[test]
fn tracks_create_says_the_track_exists_when_the_output_is_for_a_person() {
    // Arrange
    let home = listing(json!([{"track": "beta"}]));
    home.empty(204);
    // Act
    let ran = run(&home, &["tracks", "create", "beta", "--app", APP]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "com.example.app already has the track beta.\n");
}

#[test]
fn tracks_create_compares_the_name_exactly_when_a_track_differs_in_case() {
    // Arrange
    let home = listing(json!([{"track": "Beta"}]));
    home.answer(200, json!({"track": "beta"}));
    home.answer(200, json!({"id": "e1"}));
    // Act
    let ran = run(&home, &["tracks", "create", "beta", "--app", APP]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(created(&home).len(), 1);
}

#[test]
fn tracks_create_sends_no_create_when_dry_run() {
    // Arrange
    let home = listing(json!([]));
    home.empty(204);
    // Act
    let ran = run(
        &home,
        &[
            "tracks",
            "create",
            "wear:beta",
            "--app",
            APP,
            "--dry-run",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/tracks"),
            format!("DELETE {EDITS}/e1"),
        ],
        "only the read, and the edit's own insert and delete"
    );
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP,
            "track": "wear:beta",
            "formFactor": "WEAR",
            "created": false,
            "dryRun": true,
            "committed": false,
        })
    );
}

#[test]
fn tracks_create_says_what_it_would_create_when_dry_run() {
    // Arrange
    let home = listing(json!([]));
    home.empty(204);
    // Act
    let ran = run(
        &home,
        &["tracks", "create", "beta", "--app", APP, "--dry-run"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "Would create track beta in com.example.app.\n");
}

#[test]
fn tracks_create_keeps_one_dash_when_the_typed_prefix_holds_one() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["tracks", "create", "a — b:beta", "--app", APP]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert_eq!(ran.messages.trim_end().matches(" — ").count(), 1);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn tracks_show_is_a_usage_error_and_sends_nothing_when_the_track_would_move_the_path() {
    // Arrange
    let typed = ["", ".", ".."];
    // Act
    let ran: Vec<(u8, String, usize)> = typed
        .iter()
        .map(|track| {
            let home = Home::new(&[]).with_play();
            let ran = run(&home, &["tracks", "show", track, "--app", APP]);
            (
                ran.code,
                ran.messages.trim_end().to_owned(),
                home.transport.sent().len(),
            )
        })
        .collect();
    // Assert
    let refusal = (
        64,
        "[usage] the track given is empty, \".\" or \"..\" — give the real track".to_owned(),
        0,
    );
    assert_eq!(ran, [refusal.clone(), refusal.clone(), refusal]);
}

#[test]
fn tracks_commands_are_exit_23_and_send_nothing_when_the_vault_is_locked_under_no_input() {
    // Arrange
    let home = Home::new(&[PASS]).with_locked_play();
    let commands: [&[&str]; 3] = [
        &["tracks", "list", "--app", APP],
        &["tracks", "show", "internal", "--app", APP],
        &["tracks", "create", "beta", "--app", APP],
    ];
    // Act
    let wrong = home.not_refused_to_ask(&commands);
    // Assert
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(home.asker.asked().is_empty());
    assert!(home.transport.sent().is_empty());
}
