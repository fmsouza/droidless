use droidless_console::{ConsoleAction, ScriptedConsole, answers};
use serde_json::json;

use crate::home::{Home, Ran};

const DEV: &str = "1111111111111111111";
const CONSOLE_APP: &str = "2222222222222222222";
const APP: &str = "com.example.app";
const BETA: &str = "4700000000000000002";

/// A Console whose app has the track beta in BR and PT, synced with production when `synced`.
fn console_with(synced: bool) -> ScriptedConsole {
    let console = ScriptedConsole::new(DEV);
    console.answer("appSummaries", answers::apps(DEV, &[(CONSOLE_APP, APP)]));
    console.answer(
        "/tracks",
        answers::tracks(&[answers::track(BETA, "beta", &[], &["PT", "BR"], synced)]),
    );
    console
}

/// `tracks countries <verb> --track beta` for the app and developer, then `extra`.
fn countries(home: &Home, verb: &str, extra: &[&str]) -> Ran {
    let mut args = vec![
        "tracks",
        "countries",
        verb,
        "--track",
        "beta",
        "--app",
        APP,
        "--developer",
        DEV,
    ];
    args.extend_from_slice(extra);
    home.run(&args, false)
}

/// Whether the Console opened no page.
fn opened_nothing(console: &ScriptedConsole) -> bool {
    !console
        .actions()
        .iter()
        .any(|action| matches!(action, ConsoleAction::Open(_)))
}

#[test]
fn countries_show_prints_the_track_s_countries_when_the_console_answers() {
    // Arrange
    let console = console_with(false);
    let home = Home::new(&[]).with_console(console.clone());
    let console_json = console_with(true);
    let home_json = Home::new(&[]).with_console(console_json);
    // Act
    let human = countries(&home, "show", &[]);
    let json = countries(&home_json, "show", &["--json"]);
    // Assert
    assert_eq!(human.code, 0, "{}", human.messages);
    assert_eq!(human.out, "BR\nPT\n");
    assert!(opened_nothing(&console));
    assert_eq!(
        json.json(),
        json!({
            "packageName": APP,
            "track": "beta",
            "countries": ["BR", "PT"],
            "syncedWithProduction": true,
        })
    );
}

#[test]
fn countries_set_refuses_when_a_code_is_unknown_before_the_form_opens() {
    // Arrange
    let console = console_with(false);
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    let ran = countries(&home, "set", &["BR", "XX"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("XX is not an ISO 3166-1 country code"),
        "{}",
        ran.messages
    );
    assert!(opened_nothing(&console), "{:?}", console.actions());
    assert!(console.actions().is_empty(), "{:?}", console.actions());
}

#[test]
fn countries_set_lists_what_to_add_and_remove_and_writes_nothing_when_codes_are_given() {
    // Arrange
    let console = console_with(false);
    let home = Home::new(&[]).with_console(console.clone());
    let console_json = console_with(false);
    let home_json = Home::new(&[]).with_console(console_json);
    // Act
    let human = countries(&home, "set", &["br", "US", "DE"]);
    let json = countries(&home_json, "set", &["br", "US", "DE", "--json"]);
    // Assert
    assert_eq!(human.code, 0, "{}", human.messages);
    assert!(
        human.out.starts_with(
            "droidless does not set a track's countries yet; do it by hand in Play Console:\n  Add: DE Germany, US United States\n  Remove: PT Portugal\n"
        ),
        "{}",
        human.out
    );
    assert!(
        human.out.contains("Set the countries of beta, starting at"),
        "{}",
        human.out
    );
    assert!(opened_nothing(&console), "{:?}", console.actions());
    let document = json.json();
    assert_eq!(
        document["add"],
        json!([{"code": "DE", "name": "Germany"}, {"code": "US", "name": "United States"}])
    );
    assert_eq!(
        document["remove"],
        json!([{"code": "PT", "name": "Portugal"}])
    );
    assert_eq!(document["countries"], json!(["BR", "PT"]));
    assert_eq!(document["syncProduction"], false);
    assert_eq!(document["byHand"], true);
    assert_eq!(document["dryRun"], false);
    assert_eq!(document["checklist"]["title"], "Set the countries of beta");
}

#[test]
fn countries_set_says_nothing_is_left_when_the_track_already_has_the_codes() {
    // Arrange
    let console = console_with(false);
    let home = Home::new(&[]).with_console(console);
    // Act
    let ran = countries(&home, "set", &["PT", "BR"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "The countries of beta already are BR and PT.\n");
}

#[test]
fn countries_set_sync_production_hands_the_step_over_when_the_track_is_not_synced() {
    // Arrange
    let console = console_with(false);
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    let ran = countries(&home, "set", &["--sync-production", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let document = ran.json();
    assert_eq!(document["syncProduction"], true);
    assert_eq!(document["byHand"], true);
    assert_eq!(
        document["checklist"]["title"],
        "Sync the countries of beta with production"
    );
    assert!(opened_nothing(&console), "{:?}", console.actions());
}

#[test]
fn countries_set_refuses_codes_with_sync_production_when_both_are_given() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let ran = countries(&home, "set", &["BR", "--sync-production"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
}

#[test]
fn countries_set_refuses_the_internal_track_when_it_is_named_before_the_form_opens() {
    // Arrange
    let console = console_with(false);
    let home = Home::new(&[]).with_console(console.clone());
    // Act
    let ran = home.run(
        &[
            "tracks",
            "countries",
            "set",
            "--track",
            "internal",
            "--app",
            APP,
            "--developer",
            DEV,
            "BR",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains("internal") && ran.messages.contains("closed track"),
        "{}",
        ran.messages
    );
    assert!(console.actions().is_empty(), "{:?}", console.actions());
}
