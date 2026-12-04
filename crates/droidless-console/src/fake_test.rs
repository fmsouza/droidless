use std::path::{Path, PathBuf};

use droidless_core::{Error, Secret, Stage};
use serde_json::json;

use super::*;
use crate::{Console, Control, Host, Rpc};

const FIELD: Control = Control {
    name: "privacy policy field",
    selectors: &[r#"input[formcontrolname="privacyPolicyUrl"]"#],
};

const SAVE: Control = Control {
    name: "Save button",
    selectors: &[r#"[debug-id="save-button"]"#],
};

fn read(path: &str) -> Rpc {
    Rpc {
        host: Host::Apps,
        method: "GET",
        path: path.to_owned(),
        body: None,
    }
}

#[test]
fn read_answers_in_order_by_path_fragment_when_several_are_queued() {
    // Arrange
    let console = ScriptedConsole::new("1111111111111111111");
    console
        .answer("privacyPolicy", json!(["a"]))
        .answer("privacyPolicy", json!(["b"]))
        .answer("apps", json!([]));
    let mut driven = console.clone();
    // Act
    let first = driven.read(&read("v1/apps/2/privacyPolicy")).unwrap();
    let apps = driven.read(&read("v1/apps")).unwrap();
    let second = driven.read(&read("v1/apps/2/privacyPolicy")).unwrap();
    // Assert
    assert_eq!(
        [first, apps, second],
        [json!(["a"]), json!([]), json!(["b"])]
    );
    assert_eq!(
        console.actions(),
        [
            ConsoleAction::Read("v1/apps/2/privacyPolicy".to_owned()),
            ConsoleAction::Read("v1/apps".to_owned()),
            ConsoleAction::Read("v1/apps/2/privacyPolicy".to_owned()),
        ]
    );
}

#[test]
fn read_returns_the_queued_error_when_the_path_is_failed() {
    // Arrange
    let mut console = ScriptedConsole::new("1111111111111111111");
    console.fail(
        "privacyPolicy",
        Error::new(Stage::WebSession, "Google asked to sign in again"),
    );
    // Act
    let refused = console.read(&read("v1/apps/2/privacyPolicy")).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::WebSession);
    assert_eq!(refused.cause(), "Google asked to sign in again");
}

#[test]
fn read_refuses_naming_the_path_when_nothing_is_queued() {
    // Arrange
    let mut console = ScriptedConsole::new("1111111111111111111");
    // Act
    let refused = console.read(&read("v1/apps")).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::Run);
    assert_eq!(refused.cause(), "ScriptedConsole has no answer for v1/apps");
}

#[test]
fn actions_record_every_step_without_the_secret_when_driven() {
    // Arrange
    let console = ScriptedConsole::new("1111111111111111111");
    console.download_file(PathBuf::from("/tmp/report.csv"));
    let mut driven: Box<dyn Console> = Box::new(console.clone());
    let secret = Secret::from("hunter2-reviewer".to_owned());
    // Act
    driven.open("app-list").unwrap();
    driven.fill(&FIELD, "https://example.com/privacy").unwrap();
    driven.fill_secret(&FIELD, &secret).unwrap();
    driven.set_checked(&FIELD, true).unwrap();
    driven.press(&SAVE).unwrap();
    driven.wait_saved().unwrap();
    let file = driven.download(&SAVE, Path::new("/tmp")).unwrap();
    // Assert
    assert_eq!(file, PathBuf::from("/tmp/report.csv"));
    let actions = console.actions();
    assert_eq!(
        actions,
        [
            ConsoleAction::Open("app-list".to_owned()),
            ConsoleAction::Fill(
                "privacy policy field",
                "https://example.com/privacy".to_owned()
            ),
            ConsoleAction::FillHidden("privacy policy field"),
            ConsoleAction::Check("privacy policy field", true),
            ConsoleAction::Press("Save button"),
            ConsoleAction::WaitSaved,
            ConsoleAction::Download("Save button"),
        ]
    );
    assert!(!format!("{actions:?}").contains("hunter2"));
}

#[test]
fn present_gives_the_first_selector_when_nothing_was_set() {
    // Arrange
    let mut console = ScriptedConsole::new("1111111111111111111");
    // Act
    let index = Console::present(&mut console, &FIELD).unwrap();
    // Assert
    assert_eq!(index, Some(0));
}

#[test]
fn present_gives_what_was_set_when_the_control_is_named() {
    // Arrange
    let console = ScriptedConsole::new("1111111111111111111");
    console
        .present("privacy policy field", Some(2))
        .present("Save button", None);
    let mut driven = console.clone();
    // Act
    let field = Console::present(&mut driven, &FIELD).unwrap();
    let save = Console::present(&mut driven, &SAVE).unwrap();
    // Assert
    assert_eq!((field, save), (Some(2), None));
    assert!(console.actions().is_empty());
}

#[test]
fn wait_for_records_the_wait_and_answers_from_present_when_scripted() {
    // Arrange
    let console = ScriptedConsole::new("1111111111111111111");
    console
        .present("privacy policy field", Some(1))
        .present("Save button", None);
    let mut driven = console.clone();
    // Act
    let field = driven.wait_for(&FIELD);
    let save = driven.wait_for(&SAVE).unwrap_err();
    // Assert
    assert_eq!(field.unwrap(), 1);
    assert_eq!(save.exit_code(), 25);
    assert_eq!(
        console.actions(),
        [
            ConsoleAction::WaitFor("privacy policy field"),
            ConsoleAction::WaitFor("Save button"),
        ]
    );
}

#[test]
fn wait_gone_records_the_wait_and_refuses_only_when_scripted_present() {
    // Arrange
    let console = ScriptedConsole::new("1111111111111111111");
    console
        .present("privacy policy field", Some(0))
        .present("Save button", None);
    let mut driven = console.clone();
    // Act
    let field = driven.wait_gone(&FIELD).unwrap_err();
    let save = driven.wait_gone(&SAVE);
    let unscripted = driven.wait_gone(&Control {
        name: "overlay field",
        selectors: &["[debug-id=\"name-input\"]"],
    });
    // Assert
    assert_eq!(field.exit_code(), 25);
    save.unwrap();
    unscripted.unwrap();
    assert_eq!(
        console.actions(),
        [
            ConsoleAction::WaitGone("privacy policy field"),
            ConsoleAction::WaitGone("Save button"),
            ConsoleAction::WaitGone("overlay field"),
        ]
    );
}

#[test]
fn press_refuses_like_the_page_console_when_the_control_is_absent() {
    // Arrange
    let console = ScriptedConsole::new("1111111111111111111");
    console.present("Save button", None);
    let mut driven = console.clone();
    // Act
    let refused = driven.press(&SAVE).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(refused.cause(), "the Console page has no Save button");
    assert!(console.actions().is_empty());
}

#[test]
fn download_refuses_when_no_file_is_queued() {
    // Arrange
    let mut console = ScriptedConsole::new("1111111111111111111");
    // Act
    let refused = console.download(&SAVE, Path::new("/tmp")).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::Run);
    assert_eq!(refused.cause(), "ScriptedConsole has no download left");
}

#[test]
fn download_writes_the_queued_bytes_into_the_folder_when_a_file_is_written() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let mut console = ScriptedConsole::new("1111111111111111111");
    console.download_writes("export.csv", b"a,b\n");
    // Act
    let file = console.download(&SAVE, dir.path()).unwrap();
    // Assert
    assert_eq!(file, dir.path().join("export.csv"));
    assert_eq!(std::fs::read(&file).unwrap(), b"a,b\n");
    assert_eq!(console.actions(), [ConsoleAction::Download("Save button")]);
}

#[test]
fn developer_is_the_one_given_when_made() {
    // Arrange
    let console = ScriptedConsole::new("1111111111111111111");
    // Act
    let developer = console.developer();
    // Assert
    assert_eq!(developer, "1111111111111111111");
}

const READ_OUT: Control = Control {
    name: "category read-out",
    selectors: &[r#"[debug-id="category-value"]"#],
};

#[test]
fn text_answers_what_was_set_and_records_the_read_when_scripted() {
    // Arrange
    let console = ScriptedConsole::new("1111111111111111111");
    console.shows_text("category read-out", "Travel & Local");
    let mut driven = console.clone();
    // Act
    let text = driven.text(&READ_OUT).unwrap();
    // Assert
    assert_eq!(text, "Travel & Local");
    assert_eq!(
        console.actions(),
        [ConsoleAction::Text("category read-out")]
    );
}

#[test]
fn text_refuses_with_25_when_no_text_was_set_or_the_control_is_absent() {
    // Arrange
    let console = ScriptedConsole::new("1111111111111111111");
    let mut driven = console.clone();
    let mut absent = ScriptedConsole::new("1111111111111111111");
    absent
        .shows_text("category read-out", "Travel & Local")
        .present("category read-out", None);
    // Act
    let unset = driven.text(&READ_OUT).unwrap_err();
    let missing = absent.text(&READ_OUT).unwrap_err();
    // Assert
    assert_eq!(unset.exit_code(), 25);
    assert_eq!(missing.exit_code(), 25);
    assert_eq!(missing.cause(), "the Console page has no category read-out");
}

#[test]
fn enter_and_labelled_checks_are_recorded_when_driven() {
    // Arrange
    let console = ScriptedConsole::new("1111111111111111111");
    let mut driven = console.clone();
    // Act
    driven.enter(&FIELD, "a@example.com").unwrap();
    driven.set_checked_labelled(&SAVE, "QA team", true).unwrap();
    // Assert
    assert_eq!(
        console.actions(),
        [
            ConsoleAction::Enter("privacy policy field", "a@example.com".to_owned()),
            ConsoleAction::CheckLabelled("Save button", "QA team".to_owned(), true),
        ]
    );
}

#[test]
fn wait_saved_refuses_with_25_when_a_dialog_shows_after_the_save() {
    // Arrange
    let console = ScriptedConsole::new("1111111111111111111");
    console.dialog_after_save();
    let mut driven = console.clone();
    // Act
    let refused = driven.wait_saved().unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(refused.exit_code(), 25);
    assert_eq!(
        refused.cause(),
        "the Console showed a dialog droidless does not expect"
    );
    assert_eq!(console.actions(), [ConsoleAction::WaitSaved]);
}
