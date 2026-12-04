use droidless_core::Stage;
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

fn op(game: bool, paid: bool, names: &[&str]) -> CreateApp {
    CreateApp::new(game, paid, &accepting(names)).unwrap()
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
    let error = CreateApp::new(false, false, &names).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Usage);
    assert!(error.to_string().contains("all-of-them"), "{error}");
}

#[test]
fn create_reads_back_the_app_and_gives_its_console_id_when_the_form_saves() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    let listed = json!({"1": [summary(APP, "Example", PACKAGE)]});
    console.answer(SUMMARIES, listed.clone());
    console.answer(SUMMARIES, listed);
    // Act
    let app_id = op(false, false, ALL).create(&mut console, PACKAGE, "Example");
    // Assert
    assert_eq!(app_id.unwrap(), APP);
    let actions = console.actions();
    let pressed = actions
        .iter()
        .position(|action| *action == ConsoleAction::Press("Create app button"))
        .unwrap();
    assert_eq!(actions[pressed + 1], ConsoleAction::WaitSaved);
    assert!(matches!(actions[pressed + 2], ConsoleAction::Read(_)));
}

#[test]
fn create_refuses_with_26_when_the_app_does_not_read_back() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(SUMMARIES, json!({}));
    // Act
    let error = op(false, false, ALL)
        .create(&mut console, PACKAGE, "Example")
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::WebWrite);
    assert!(error.to_string().contains("Create the app"), "{error}");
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
