use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::Stage;
use droidless_testkit::{AdvancingSleeper, FakeClock};
use serde_json::{Value, json};

use super::*;
use crate::{ConsoleAction, ScriptedConsole};

const DEV: &str = "1111111111111111111";
const APP: &str = "2222222222222222222";
const PACKAGE: &str = "com.example.app";
const SUMMARIES: &str = "appSummaries";
const ALL: &[&str] = &["developer-policies", "play-app-signing", "export-laws"];

fn summary(app: &str, name: &str, package: &str) -> Value {
    json!({
        "1": {"1": {"1": DEV}, "2": {"1": app}},
        "2": name,
        "5": package,
        "16": "en-US",
    })
}

fn accepting(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// The operation, on a clock its sleeper moves on, so each wait runs out at once.
fn op(game: bool, paid: bool, names: &[&str]) -> CreateApp {
    let clock = Arc::new(FakeClock::at(
        UNIX_EPOCH + Duration::from_secs(1_700_000_000),
    ));
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    CreateApp::new(game, paid, &accepting(names), clock, sleeper).unwrap()
}

/// The steps that change the form: every action but reads and page loads.
fn changes(console: &ScriptedConsole) -> Vec<ConsoleAction> {
    console
        .actions()
        .into_iter()
        .filter(|action| !matches!(action, ConsoleAction::Read(_) | ConsoleAction::Open(_)))
        .collect()
}

#[test]
fn read_parses_the_title_when_the_console_answers_the_recorded_shape() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(
        SUMMARIES,
        json!({"1": [
            summary("3333333333333333333", "Other", "com.example.other"),
            summary(APP, "Example", PACKAGE),
        ]}),
    );
    // Act
    let title = op(false, false, ALL).read(&mut console, PACKAGE);
    // Assert
    assert_eq!(title.unwrap(), Some("Example".to_owned()));
}

#[test]
fn read_finds_no_title_when_the_package_is_not_listed() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(SUMMARIES, json!({}));
    // Act
    let title = op(false, false, ALL).read(&mut console, PACKAGE);
    // Assert
    assert_eq!(title.unwrap(), None);
}

#[test]
fn read_refuses_with_25_when_the_package_is_missing() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(
        SUMMARIES,
        json!({"1": [{"1": {"1": {"1": DEV}, "2": {"1": APP}}, "2": "Example"}]}),
    );
    // Act
    let error = op(false, false, ALL)
        .read(&mut console, PACKAGE)
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(error.stage().exit_code(), 25);
}

#[test]
fn write_fills_name_package_type_price_and_declarations_and_saves_when_the_app_is_new() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    // Act
    let written = op(true, true, ALL).write(&mut console, PACKAGE, &Some("Example".to_owned()));
    // Assert
    written.unwrap();
    assert_eq!(
        console.actions(),
        [
            ConsoleAction::Open("create-new-app".to_owned()),
            ConsoleAction::Fill("app name field", "Example".to_owned()),
            ConsoleAction::Fill("package name field", PACKAGE.to_owned()),
            ConsoleAction::Press("game radio"),
            ConsoleAction::Press("paid radio"),
            ConsoleAction::Check("developer policies checkbox", true),
            ConsoleAction::Check("export laws checkbox", true),
            ConsoleAction::Press("Create app button"),
        ]
    );
}

#[test]
fn write_chooses_app_and_free_when_neither_game_nor_paid_is_given() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    // Act
    let written = op(false, false, ALL).write(&mut console, PACKAGE, &Some("Example".to_owned()));
    // Assert
    written.unwrap();
    let actions = console.actions();
    assert!(
        actions.contains(&ConsoleAction::Press("app radio")),
        "{actions:?}"
    );
    assert!(
        actions.contains(&ConsoleAction::Press("free radio")),
        "{actions:?}"
    );
    assert!(
        !actions.contains(&ConsoleAction::Press("game radio")),
        "{actions:?}"
    );
    assert!(
        !actions.contains(&ConsoleAction::Press("paid radio")),
        "{actions:?}"
    );
}

#[test]
fn create_refuses_when_an_accept_name_is_missing() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(SUMMARIES, json!({}));
    let create = op(false, false, &["developer-policies"]);
    // Act
    let error = create.prepare(&mut console, PACKAGE).unwrap_err();
    let written = create
        .write(&mut console, PACKAGE, &Some("Example".to_owned()))
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Usage);
    assert_eq!(written.stage(), Stage::Usage);
    let cause = error.cause();
    assert!(cause.contains("export-laws"), "{cause}");
    assert!(!cause.contains("developer-policies"), "{cause}");
    assert!(
        error
            .to_string()
            .contains("--accept developer-policies,export-laws"),
        "{error}"
    );
    assert_eq!(changes(&console), []);
}

#[test]
fn create_refuses_when_the_package_is_taken() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(SUMMARIES, json!({"1": [summary(APP, "Example", PACKAGE)]}));
    // Act
    let error = op(false, false, ALL)
        .prepare(&mut console, PACKAGE)
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Account);
    let text = error.to_string();
    assert!(
        text.contains(&format!("{PACKAGE} is already an app of developer {DEV}")),
        "{text}"
    );
    assert!(text.contains("an earlier apps create"), "{text}");
    assert!(text.contains("droidless apps list --web"), "{text}");
    assert_eq!(
        console.actions(),
        [ConsoleAction::Read(format!(
            "v1/developers/{DEV}/appSummaries?pageSize=500"
        ))]
    );
}

#[test]
fn prepare_reports_a_name_as_not_asked_when_the_form_does_not_show_it() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(SUMMARIES, json!({}));
    // Act
    let prepared = op(false, false, ALL)
        .prepare(&mut console, PACKAGE)
        .unwrap();
    // Assert
    assert_eq!(prepared.not_asked, ["play-app-signing"]);
    let ticked: Vec<&str> = prepared.ticked.iter().map(|term| term.name).collect();
    assert_eq!(ticked, ["developer-policies", "export-laws"]);
    assert_eq!(changes(&console), []);
}

#[test]
fn write_ticks_only_the_declarations_the_form_shows_when_one_is_gone() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.present("export laws checkbox", None);
    // Act
    let written = op(false, false, &["developer-policies"]).write(
        &mut console,
        PACKAGE,
        &Some("Example".to_owned()),
    );
    // Assert
    written.unwrap();
    let checks: Vec<ConsoleAction> = console
        .actions()
        .into_iter()
        .filter(|action| matches!(action, ConsoleAction::Check(..)))
        .collect();
    assert_eq!(
        checks,
        [ConsoleAction::Check("developer policies checkbox", true)]
    );
}

#[test]
fn new_refuses_when_an_accept_name_is_unknown() {
    // Arrange
    let names = accepting(&["developer-policies", "all-of-them"]);
    // Act
    let clock = Arc::new(FakeClock::at(UNIX_EPOCH));
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    let error = CreateApp::new(false, false, &names, clock, sleeper).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Usage);
    assert!(error.to_string().contains("all-of-them"), "{error}");
}

#[test]
fn create_gives_the_console_id_when_the_app_appears_without_a_saved_notice() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(SUMMARIES, json!({}));
    console.answer(SUMMARIES, json!({"1": [summary(APP, "Example", PACKAGE)]}));
    // Act
    let app_id = op(false, false, ALL).create(&mut console, PACKAGE, "Example");
    // Assert
    assert_eq!(app_id.unwrap(), APP);
    let actions = console.actions();
    assert!(!actions.contains(&ConsoleAction::WaitSaved), "{actions:?}");
    let pressed = actions
        .iter()
        .position(|action| *action == ConsoleAction::Press("Create app button"))
        .unwrap();
    assert_eq!(actions[pressed + 1..].len(), 2, "{actions:?}");
    assert!(
        actions[pressed + 1..]
            .iter()
            .all(|action| matches!(action, ConsoleAction::Read(_))),
        "{actions:?}"
    );
}

#[test]
fn create_keeps_reading_when_a_read_fails_while_the_console_moves_on() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.fail(
        SUMMARIES,
        droidless_core::Error::new(Stage::ConsoleShape, "the page went away").with_fix("retry"),
    );
    console.answer(SUMMARIES, json!({"1": [summary(APP, "Example", PACKAGE)]}));
    // Act
    let app_id = op(false, false, ALL).create(&mut console, PACKAGE, "Example");
    // Assert
    assert_eq!(app_id.unwrap(), APP);
}

#[test]
fn create_says_the_app_may_have_been_created_when_it_never_appears() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    for _ in 0..40 {
        console.answer(SUMMARIES, json!({}));
    }
    // Act
    let error = op(false, false, ALL)
        .create(&mut console, PACKAGE, "Example")
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::WebWrite);
    let text = error.to_string();
    assert!(text.contains("may have been created"), "{text}");
    assert!(text.contains("droidless apps list --web"), "{text}");
    assert!(text.contains("Create the app"), "{text}");
    let reads = console
        .actions()
        .iter()
        .filter(|action| matches!(action, ConsoleAction::Read(_)))
        .count();
    assert_eq!(reads, 30);
}

#[test]
fn prepare_refuses_with_25_when_the_form_does_not_show() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(SUMMARIES, json!({}));
    console.present("app name field", None);
    // Act
    let error = op(false, false, ALL)
        .prepare(&mut console, PACKAGE)
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert!(error.to_string().contains("app name field"), "{error}");
    assert_eq!(changes(&console), []);
}

#[test]
fn prepare_refuses_with_25_when_the_form_shows_no_declaration() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(SUMMARIES, json!({}));
    console.present("developer policies checkbox", None);
    console.present("export laws checkbox", None);
    // Act
    let error = op(false, false, ALL)
        .prepare(&mut console, PACKAGE)
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert!(error.to_string().contains("declarations"), "{error}");
}

#[test]
fn checklist_is_the_store_create_app_step_when_asked() {
    // Arrange
    let create = op(false, false, ALL);
    // Act
    let step = create.checklist(Some(DEV));
    // Assert
    assert_eq!(
        step,
        droidless_store::provision::create_app_checklist(Some(DEV))
    );
}
