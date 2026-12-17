use droidless_console::{ConsoleAction, ScriptedConsole, answers};
use serde_json::{Value, json};

use crate::home::{Home, PASS, Ran};

const APP: &str = "com.example.app";
const EDIT: &str = "/androidpublisher/v3/applications/com.example.app/edits/e1";
const SEARCH: &str = "GET /v1beta1/apps:search?pageSize=1000";

fn run(home: &Home) -> Ran {
    home.run(
        &["--app", APP, "--developer", "123", "--json", "live-check"],
        false,
    )
}

/// The answer of the second token request: the publisher scope's.
fn publisher_token(home: &Home) {
    home.answer(
        200,
        json!({"access_token": "ya29.publisher", "expires_in": 3599}),
    );
}

/// A home that answers `apps.search` with the app, then the second token, then opens edit `e1`.
fn opened() -> Home {
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({"apps": [{"packageName": APP, "displayName": "A"}]}),
    );
    publisher_token(&home);
    home.edit("e1");
    home
}

/// The answers of the seven edit reads, in order, with `release` as the one track release.
fn edit_reads(home: &Home, release: Value) {
    home.answer(
        200,
        json!({"contactEmail": "a@x.example", "defaultLanguage": "en-US"}),
    );
    home.answer(
        200,
        json!({"kind": "androidpublisher#listingsListResponse",
               "listings": [{"language": "en-US", "title": "A"}]}),
    );
    home.answer(
        200,
        json!({"images": [{"id": "i1", "sha256": "aa", "url": "https://lh3.googleusercontent.com/x"}]}),
    );
    home.answer(
        200,
        json!({"kind": "androidpublisher#tracksListResponse",
               "tracks": [{"track": "internal", "releases": [release]}]}),
    );
    home.answer(200, json!({"googleGroups": ["g@x.example"]}));
    home.answer(
        200,
        json!({"bundles": [{"versionCode": 7, "sha256": "aa"}, {"versionCode": 9}]}),
    );
    home.answer(200, json!({"apks": [{"versionCode": 3}]}));
}

fn release() -> Value {
    json!({"name": "r", "status": "completed", "versionCodes": ["9"]})
}

/// The answers after the edit: its deletion, the generated APKs, users, reviews and the internal
/// track's releases.
fn rest(home: &Home) {
    home.empty(204);
    home.answer(
        200,
        json!({"generatedApks": [{"certificateSha256Hash": "ab"}]}),
    );
    home.answer(200, json!({"users": [{"email": "a@x.example"}]}));
    home.answer(200, json!({"reviews": [{"reviewId": "r1"}]}));
    home.answer(
        200,
        json!({"releases": [{
            "releaseName": "r",
            "releaseLifecycleState": "RELEASE_LIFECYCLE_STATE_PUBLISHED",
            "activeArtifacts": [{"versionCode": 9}],
        }]}),
    );
    catalog(home);
    vitals(home);
}

/// The answers of the two catalog reads: one subscription, and no one-time product.
fn catalog(home: &Home) {
    home.answer(
        200,
        json!({"subscriptions": [{
            "packageName": APP,
            "productId": "pro",
            "basePlans": [{"basePlanId": "monthly", "state": "ACTIVE"}],
        }]}),
    );
    home.answer(200, json!({}));
}

/// The answer of the crash rate metric set read, the last of the checks. Its token is the one
/// `apps.search` already minted for the Reporting scope, so no token answer is scripted.
fn vitals(home: &Home) {
    home.answer(
        200,
        json!({
            "name": "apps/com.example.app/crashRateMetricSet",
            "freshnessInfo": {"freshnesses": [{
                "aggregationPeriod": "DAILY",
                "latestEndTime": {"year": 2026, "month": 11, "day": 30},
            }]},
        }),
    );
}

fn ids_ok(ran: &Ran) -> Vec<(String, bool)> {
    ran.json()["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|check| {
            (
                check["id"].as_str().unwrap().to_owned(),
                check["ok"].as_bool().unwrap(),
            )
        })
        .collect()
}

#[test]
fn live_check_reports_every_check_ok_when_google_answers_known_shapes() {
    // Arrange
    let home = opened();
    edit_reads(&home, release());
    rest(&home);
    // Act
    let ran = run(&home);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["ok"], json!(true));
    let ids: Vec<&str> = [
        "apps.search",
        "edits.details.get",
        "edits.listings.list",
        "edits.images.list",
        "edits.tracks.list",
        "edits.testers.get",
        "edits.bundles.list",
        "edits.apks.list",
        "generatedapks.list",
        "users.list",
        "reviews.list",
        "releases.list",
        "catalog",
        "vitals",
    ]
    .to_vec();
    let found = ids_ok(&ran);
    assert_eq!(
        found.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
        ids
    );
    assert!(found.iter().all(|(_, ok)| *ok), "{found:?}");
    assert_eq!(ran.json()["checks"][4]["changed"], json!([]));
    assert_eq!(
        home.calls(),
        [
            SEARCH.to_owned(),
            "POST /androidpublisher/v3/applications/com.example.app/edits".to_owned(),
            format!("GET {EDIT}/details"),
            format!("GET {EDIT}/listings"),
            format!("GET {EDIT}/listings/en-US/icon"),
            format!("GET {EDIT}/tracks"),
            format!("GET {EDIT}/testers/internal"),
            format!("GET {EDIT}/bundles"),
            format!("GET {EDIT}/apks"),
            format!("DELETE {EDIT}"),
            "GET /androidpublisher/v3/applications/com.example.app/generatedApks/9".to_owned(),
            "GET /androidpublisher/v3/developers/123/users".to_owned(),
            "GET /androidpublisher/v3/applications/com.example.app/reviews".to_owned(),
            "GET /androidpublisher/v3/applications/com.example.app/tracks/internal/releases"
                .to_owned(),
            "GET /androidpublisher/v3/applications/com.example.app/subscriptions".to_owned(),
            "GET /androidpublisher/v3/applications/com.example.app/oneTimeProducts".to_owned(),
            "GET /v1beta1/apps/com.example.app/crashRateMetricSet".to_owned(),
        ]
    );
}

#[test]
fn live_check_reads_the_catalog_when_the_account_has_one_subscription() {
    // Arrange
    let home = opened();
    edit_reads(&home, release());
    rest(&home);
    // Act
    let ran = run(&home);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ids_ok(&ran)[12], ("catalog".to_owned(), true));
    assert_eq!(ran.json()["checks"][12]["changed"], json!([]));
}

#[test]
fn live_check_names_a_field_google_added_when_a_subscription_has_one() {
    // Arrange
    let home = opened();
    edit_reads(&home, release());
    home.empty(204);
    home.answer(200, json!({"generatedApks": []}));
    home.answer(200, json!({"users": []}));
    home.answer(200, json!({"reviews": []}));
    home.answer(200, json!({"releases": []}));
    home.answer(
        200,
        json!({"subscriptions": [{"productId": "pro", "newThing": true}]}),
    );
    home.answer(
        200,
        json!({"oneTimeProducts": [{"productId": "coins", "other": 1}]}),
    );
    vitals(&home);
    // Act
    let ran = run(&home);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert_eq!(ids_ok(&ran)[12], ("catalog".to_owned(), false));
    assert_eq!(
        ran.json()["checks"][12]["changed"],
        json!(["subscriptions[].newThing", "oneTimeProducts[].other"])
    );
}

#[test]
fn live_check_reads_the_internal_releases_when_the_app_has_them() {
    // Arrange
    let home = opened();
    edit_reads(&home, release());
    rest(&home);
    // Act
    let ran = run(&home);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        home.calls().contains(
            &"GET /androidpublisher/v3/applications/com.example.app/tracks/internal/releases"
                .to_owned()
        )
    );
    assert_eq!(ids_ok(&ran)[11], ("releases.list".to_owned(), true));
}

#[test]
fn live_check_names_a_field_google_added_when_a_release_summary_has_one() {
    // Arrange
    let home = opened();
    edit_reads(&home, release());
    home.empty(204);
    home.answer(
        200,
        json!({"generatedApks": [{"certificateSha256Hash": "ab"}]}),
    );
    home.answer(200, json!({"users": [{"email": "a@x.example"}]}));
    home.answer(200, json!({"reviews": [{"reviewId": "r1"}]}));
    home.answer(
        200,
        json!({"releases": [{"releaseName": "r", "newThing": 1}]}),
    );
    // Act
    let ran = run(&home);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert_eq!(
        ran.json()["checks"][11]["changed"],
        json!(["releases[].newThing"])
    );
    assert_eq!(ran.json()["checks"][10]["ok"], json!(true));
}

#[test]
fn live_check_reads_the_listings_and_the_default_icon_when_asked() {
    // Arrange
    let home = opened();
    edit_reads(&home, release());
    rest(&home);
    // Act
    let ran = run(&home);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let calls = home.calls();
    assert!(calls.contains(&format!("GET {EDIT}/listings")), "{calls:?}");
    assert!(
        calls.contains(&format!("GET {EDIT}/listings/en-US/icon")),
        "{calls:?}"
    );
    let found = ids_ok(&ran);
    assert_eq!(found[2], ("edits.listings.list".to_owned(), true));
    assert_eq!(found[3], ("edits.images.list".to_owned(), true));
}

#[test]
fn live_check_names_a_field_google_added_when_an_answer_has_one() {
    // Arrange
    let home = opened();
    edit_reads(
        &home,
        json!({"name": "r", "status": "completed", "newThing": true}),
    );
    rest(&home);
    // Act
    let ran = run(&home);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    let document = ran.json();
    assert_eq!(document["ok"], json!(false));
    assert_eq!(
        document["checks"][4]["changed"],
        json!(["tracks[].releases[].newThing"])
    );
    assert_eq!(document["checks"][4]["ok"], json!(false));
    assert_eq!(document["checks"][1]["ok"], json!(true));
    assert!(
        ran.messages
            .contains("[account] live-check found 1 problem(s) — see the checks above"),
        "{}",
        ran.messages
    );
}

#[test]
fn live_check_deletes_its_edit_when_a_read_fails() {
    // Arrange
    let home = opened();
    home.answer(
        404,
        json!({"error": {"code": 404, "status": "NOT_FOUND", "message": "gone"}}),
    );
    home.answer(200, json!({"listings": []}));
    home.answer(200, json!({"tracks": []}));
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    home.empty(204);
    home.answer(200, json!({"users": []}));
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    catalog(&home);
    vitals(&home);
    // Act
    let ran = run(&home);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    let found = ids_ok(&ran);
    assert_eq!(found[1], ("edits.details.get".to_owned(), false));
    assert_eq!(found[2], ("edits.listings.list".to_owned(), true));
    assert_eq!(found[3], ("edits.images.list".to_owned(), true));
    assert_eq!(
        ran.json()["checks"][3]["message"],
        json!("skipped: edits.details.get failed")
    );
    assert_eq!(found[4], ("edits.tracks.list".to_owned(), true));
    assert_eq!(found[8], ("generatedapks.list".to_owned(), true));
    assert!(
        ran.json()["checks"][8]["message"]
            .as_str()
            .unwrap()
            .contains("no bundle")
    );
    assert!(home.calls().contains(&format!("DELETE {EDIT}")));
    assert!(
        ran.messages
            .contains("live-check found 1 problem(s) — see the checks above"),
        "{}",
        ran.messages
    );
}

#[test]
fn live_check_says_the_app_has_no_default_language_when_details_hold_none() {
    // Arrange
    let home = opened();
    home.answer(200, json!({"contactEmail": "a@x.example"}));
    home.answer(200, json!({"listings": []}));
    home.answer(200, json!({"tracks": []}));
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    rest(&home);
    // Act
    let ran = run(&home);
    // Assert
    assert_eq!(
        ran.json()["checks"][3]["message"],
        json!("skipped: the app has no default language"),
        "{}",
        ran.messages
    );
}

#[test]
fn live_check_fails_the_edit_checks_and_goes_on_when_the_edit_cannot_be_opened() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"apps": []}));
    publisher_token(&home);
    home.answer(
        404,
        json!({"error": {"code": 404, "status": "NOT_FOUND", "message": "gone"}}),
    );
    home.answer(200, json!({"users": []}));
    home.answer(200, json!({}));
    home.answer(200, json!({}));
    catalog(&home);
    vitals(&home);
    // Act
    let ran = run(&home);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    let found = ids_ok(&ran);
    assert_eq!(
        found.iter().map(|(_, ok)| *ok).collect::<Vec<_>>(),
        [
            false, false, false, false, false, false, false, false, true, true, true, true, true,
            true
        ]
    );
    assert_eq!(found[10], ("reviews.list".to_owned(), true));
}

#[test]
fn live_check_reads_crash_freshness_when_the_reporting_api_answers() {
    // Arrange
    let home = opened();
    edit_reads(&home, release());
    rest(&home);
    // Act
    let ran = run(&home);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ids_ok(&ran)[13], ("vitals".to_owned(), true));
    assert_eq!(ran.json()["checks"][13]["changed"], json!([]));
}

#[test]
fn live_check_names_a_field_google_added_when_the_crash_freshness_has_one() {
    // Arrange
    let home = opened();
    edit_reads(&home, release());
    home.empty(204);
    home.answer(200, json!({"generatedApks": []}));
    home.answer(200, json!({"users": []}));
    home.answer(200, json!({"reviews": []}));
    home.answer(200, json!({"releases": []}));
    catalog(&home);
    home.answer(
        200,
        json!({"name": "apps/com.example.app/crashRateMetricSet", "newThing": true}),
    );
    // Act
    let ran = run(&home);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert_eq!(ids_ok(&ran)[13], ("vitals".to_owned(), false));
    assert_eq!(ran.json()["checks"][13]["changed"], json!(["newThing"]));
}

#[test]
fn live_check_is_hidden_from_help_when_commands_are_listed() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let ran = home.run(&["--help"], false);
    // Assert
    assert!(ran.out.contains("reviews"), "{}{}", ran.out, ran.messages);
    assert!(!ran.out.contains("live-check"), "{}", ran.out);
}

#[test]
fn live_check_is_exit_23_and_sends_nothing_when_the_vault_is_locked_under_no_input() {
    // Arrange
    let home = Home::new(&[PASS]).with_locked_play();
    let commands: [&[&str]; 1] = [&["--app", APP, "--developer", "123", "live-check"]];
    // Act
    let wrong = home.not_refused_to_ask(&commands);
    // Assert
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(home.asker.asked().is_empty());
    assert!(home.transport.sent().is_empty());
}

const DEV: &str = "1111111111111111111";
const CONSOLE_APP: &str = "2222222222222222222";

fn run_web(home: &Home) -> Ran {
    home.run(
        &[
            "--app",
            APP,
            "--developer",
            DEV,
            "--json",
            "live-check",
            "--web",
        ],
        false,
    )
}

/// A console that lists the app, twice, and holds `tracks` (each `(id, name)`), as often as the
/// probes read them.
fn web_console(tracks: &[(&str, &str)]) -> ScriptedConsole {
    let console = ScriptedConsole::new(DEV);
    for _ in 0..3 {
        console.answer("appSummaries", answers::apps(DEV, &[(CONSOLE_APP, APP)]));
    }
    for _ in 0..8 {
        let list: Vec<Value> = tracks
            .iter()
            .map(|(id, name)| answers::track(id, name, &[], &["US"], false))
            .collect();
        console.answer("/tracks", json!({ "1": list }));
    }
    console
}

fn row<'a>(json: &'a Value, id: &str) -> &'a Value {
    json["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|check| check["id"] == id)
        .unwrap_or_else(|| panic!("no row {id} in {json}"))
}

#[test]
fn web_check_reports_missing_controls_when_a_form_changed() {
    // Arrange
    let console = web_console(&[("5", "internal")]);
    console.present("no ads radio", None);
    console.present("add app button", Some(1));
    console.answer("/users", json!({}));
    let home = Home::new(&[]).with_console(console);
    // Act
    let ran = run_web(&home);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    let json = ran.json();
    let ads = row(&json, "web:ads");
    assert_eq!(ads["ok"], json!(false));
    assert_eq!(ads["changed"], json!(["missing: no ads radio"]));
    let invite = row(&json, "web:invite");
    assert_eq!(invite["changed"], json!(["fallback 1: add app button"]));
}

#[test]
fn web_check_never_presses_when_probing() {
    // Arrange
    let console = web_console(&[("5", "internal")]);
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    let ran = run_web(&home);
    // Assert
    assert!(ran.json()["checks"].as_array().unwrap().len() > 10);
    let touched: Vec<ConsoleAction> = console
        .actions()
        .into_iter()
        .filter(|action| {
            !matches!(
                action,
                ConsoleAction::Read(_) | ConsoleAction::Open(_) | ConsoleAction::WaitFor(_)
            )
        })
        .collect();
    assert_eq!(touched, Vec::new());
}

#[test]
fn web_check_needs_an_app_when_web_is_given() {
    // Arrange
    let home = Home::new(&[]).with_console(web_console(&[]));
    // Act
    let ran = home.run(
        &["--developer", DEV, "--json", "live-check", "--web"],
        false,
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(ran.messages.starts_with("[usage] "), "{}", ran.messages);
}

#[test]
fn web_check_labels_each_policy_declaration_when_probing() {
    // Arrange
    let home = Home::new(&[]).with_console(web_console(&[("5", "internal")]));
    // Act
    let ran = run_web(&home);
    // Assert
    let json = ran.json();
    for id in [
        "web:policy:advertising-id",
        "web:policy:government-apps",
        "web:policy:financial-features",
        "web:policy:health",
    ] {
        assert_eq!(row(&json, id)["id"], json!(id));
    }
}

#[test]
fn web_check_names_controls_behind_a_press_when_a_dialog_holds_them() {
    // Arrange
    let home = Home::new(&[]).with_console(web_console(&[("5", "internal")]));
    // Act
    let ran = run_web(&home);
    // Assert
    let json = ran.json();
    let lists = row(&json, "web:email-list");
    assert!(
        lists["message"].as_str().unwrap().contains("not probed"),
        "{lists}"
    );
    assert_eq!(lists["changed"], json!([]));
}

#[test]
fn web_check_says_there_is_nothing_to_probe_when_the_app_has_no_track() {
    // Arrange
    let home = Home::new(&[]).with_console(web_console(&[]));
    // Act
    let ran = run_web(&home);
    // Assert
    let json = ran.json();
    for id in ["web:track-countries", "web:track-lists", "web:email-list"] {
        let found = row(&json, id);
        assert_eq!(found["ok"], json!(true), "{found}");
        assert!(
            found["message"]
                .as_str()
                .unwrap()
                .contains("nothing to probe"),
            "{found}"
        );
    }
}

#[test]
fn web_check_prefers_the_internal_track_when_the_app_has_several() {
    // Arrange
    let console = web_console(&[("4", "production"), ("5", "internal")]);
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    run_web(&home);
    // Assert
    let opened: Vec<String> = console
        .actions()
        .into_iter()
        .filter_map(|action| match action {
            ConsoleAction::Open(path) => Some(path),
            _ => None,
        })
        .filter(|path| path.contains("tracks/") && path.contains("tab=testers"))
        .collect();
    assert!(!opened.is_empty());
    assert!(
        opened.iter().all(|path| path.contains("tracks/5")),
        "{opened:?}"
    );
}

#[test]
fn web_check_probes_publishing_and_the_data_safety_export_when_checking() {
    // Arrange
    let console = web_console(&[("5", "internal")]);
    console.present("data safety export button", None);
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    let ran = run_web(&home);
    // Assert
    let json = ran.json();
    row(&json, "web:publishing");
    let export = row(&json, "web:data-safety");
    assert_eq!(export["ok"], json!(false), "{export}");
    assert_eq!(
        export["changed"],
        json!(["missing: data safety export button"])
    );
    assert!(
        !console
            .actions()
            .iter()
            .any(|action| matches!(action, ConsoleAction::Download(_))),
        "{:?}",
        console.actions()
    );
}

#[test]
fn web_check_says_a_control_is_matched_by_a_fallback_when_only_fallbacks_changed() {
    // Arrange
    let console = web_console(&[("5", "internal")]);
    console.present("add app button", Some(1));
    console.answer("/users", json!({}));
    let home = Home::new(&[]).with_console(console);
    // Act
    let ran = run_web(&home);
    // Assert
    let json = ran.json();
    let message = row(&json, "web:invite")["message"].as_str().unwrap();
    assert!(message.contains("only by a fallback selector"), "{message}");
    assert!(!message.contains("no longer has"), "{message}");
}

#[test]
fn web_check_gives_one_track_lists_row_when_the_email_lists_read_fails() {
    // Arrange
    let home = Home::new(&[]).with_console(web_console(&[("5", "internal")]));
    // Act
    let ran = run_web(&home);
    // Assert
    let json = ran.json();
    let rows = json["checks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|check| check["id"] == "web:track-lists")
        .count();
    assert_eq!(rows, 1);
    assert_eq!(row(&json, "web:track-lists")["ok"], json!(false));
}

#[test]
fn web_check_sends_no_play_api_call_when_checking() {
    // Arrange
    let home = Home::new(&[]).with_console(web_console(&[("5", "internal")]));
    // Act
    run_web(&home);
    // Assert
    assert!(
        home.transport.sent().is_empty(),
        "{:?}",
        home.transport.sent()
    );
}

#[test]
fn web_check_prints_the_rows_collected_when_a_later_step_fails() {
    // Arrange
    let console = ScriptedConsole::new(DEV);
    console.answer("appSummaries", answers::apps(DEV, &[(CONSOLE_APP, APP)]));
    let home = Home::new(&[]).with_console(console);
    // Act
    let ran = run_web(&home);
    // Assert
    let json = ran.json();
    assert_eq!(row(&json, "web:apps")["ok"], json!(true));
    assert!(json["checks"].as_array().unwrap().len() > 10, "{json}");
}

#[test]
fn web_check_probes_countries_on_the_first_closed_track_when_the_app_has_several() {
    // Arrange
    let console = web_console(&[("4", "production"), ("5", "internal"), ("6", "alpha")]);
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    run_web(&home);
    // Assert
    let opened: Vec<String> = console
        .actions()
        .into_iter()
        .filter_map(|action| match action {
            ConsoleAction::Open(path) => Some(path),
            _ => None,
        })
        .filter(|path| path.contains("tab=countryAvailability"))
        .collect();
    assert!(!opened.is_empty());
    assert!(
        opened.iter().all(|path| path.contains("tracks/6")),
        "{opened:?}"
    );
}

#[test]
fn web_check_says_there_is_nothing_to_probe_for_countries_when_no_track_is_closed() {
    // Arrange
    let home = Home::new(&[]).with_console(web_console(&[("4", "production"), ("5", "internal")]));
    // Act
    let ran = run_web(&home);
    // Assert
    let json = ran.json();
    let countries = row(&json, "web:track-countries");
    assert!(
        countries["message"]
            .as_str()
            .unwrap()
            .contains("nothing to probe"),
        "{countries}"
    );
    assert_eq!(countries["ok"], json!(true));
    assert!(row(&json, "web:track-lists")["message"].as_str().is_some());
}

#[test]
fn web_check_probes_countries_on_alpha_when_alpha_beta_and_internal_are_read() {
    // Arrange
    let console = web_console(&[("5", "internal"), ("7", "beta"), ("6", "alpha")]);
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    run_web(&home);
    // Assert
    let opened: Vec<String> = console
        .actions()
        .into_iter()
        .filter_map(|action| match action {
            ConsoleAction::Open(path) => Some(path),
            _ => None,
        })
        .filter(|path| path.contains("tab=countryAvailability"))
        .collect();
    assert!(!opened.is_empty());
    assert!(
        opened.iter().all(|path| path.contains("tracks/6?")),
        "{opened:?}"
    );
}

#[test]
fn web_check_says_there_is_nothing_to_probe_for_countries_when_only_beta_is_closed() {
    // Arrange
    let home = Home::new(&[]).with_console(web_console(&[("5", "internal"), ("7", "beta")]));
    // Act
    let ran = run_web(&home);
    // Assert
    let json = ran.json();
    let countries = row(&json, "web:track-countries");
    assert_eq!(countries["ok"], json!(true), "{countries}");
    assert!(
        countries["message"]
            .as_str()
            .unwrap()
            .contains("nothing to probe"),
        "{countries}"
    );
}
