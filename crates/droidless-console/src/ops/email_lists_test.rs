use droidless_core::Stage;
use serde_json::{Value, json};

use super::*;
use crate::{ConsoleAction, ScriptedConsole, write_verified};

const DEV: &str = "1111111111111111111";
const APP: &str = "2222222222222222222";
const TRACK: &str = "4700000000000000002";
const READ: &str = "emaillists";

/// The recorded answer: the lists `QA team` (two addresses) and `License testers`.
fn recorded() -> Value {
    serde_json::from_str(include_str!("../../fixtures/email-lists.json")).unwrap()
}

/// The operation creating `New list` with `addresses`, on the beta track's Testers tab.
fn create(addresses: &[&str]) -> CreateEmailList {
    let addresses: Vec<String> = addresses.iter().map(|a| (*a).to_owned()).collect();
    CreateEmailList::new("New list", &addresses, TRACK)
}

#[test]
fn read_parses_the_lists_when_the_console_answers_the_recorded_shape() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, recorded());
    // Act
    let lists = email_lists(&mut console).unwrap();
    // Assert
    assert_eq!(
        lists,
        [
            EmailList {
                id: "5550000000000000001".to_owned(),
                name: "QA team".to_owned(),
                addresses: vec!["a@example.com".to_owned(), "b@example.com".to_owned()],
                count: 2,
                google_made: false,
            },
            EmailList {
                id: "5550000000000000002".to_owned(),
                name: "License testers".to_owned(),
                addresses: vec!["c@example.com".to_owned()],
                count: 1,
                google_made: true,
            },
        ]
    );
    assert_eq!(
        console.actions(),
        [ConsoleAction::Read(format!(
            "v1/developers/{DEV}/emaillists"
        ))]
    );
}

#[test]
fn read_finds_no_lists_when_the_answer_holds_none() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, json!({}));
    // Act
    let lists = email_lists(&mut console).unwrap();
    // Assert
    assert!(lists.is_empty());
}

#[test]
fn read_refuses_with_25_when_a_list_lacks_its_name() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(
        READ,
        json!({"1": [{"1": {"1": {"1": DEV}, "3": {"1": "5550000000000000001"}}, "3": 0}]}),
    );
    // Act
    let refused = email_lists(&mut console).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(refused.exit_code(), 25);
    assert_eq!(
        refused.cause(),
        "an email list of the Console's answer lacks its ID or name"
    );
}

#[test]
fn create_reads_the_list_s_addresses_sorted_when_a_list_has_the_name() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(
        READ,
        json!({"1": [{"1": {"3": {"1": "5550000000000000003"}}, "2": "New list", "3": 2,
            "4": [{"1": "B@example.com"}, {"1": "a@example.com"}]}]}),
    );
    console.answer(READ, recorded());
    // Act
    let held = create(&[]).read(&mut console, APP).unwrap();
    let absent = create(&[]).read(&mut console, APP).unwrap();
    // Assert
    assert_eq!(
        held,
        Some(vec!["a@example.com".to_owned(), "b@example.com".to_owned()])
    );
    assert_eq!(absent, None);
}

#[test]
fn write_fills_the_name_and_enters_each_address_and_creates_when_the_list_is_new() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    let op = create(&["b@example.com", "A@example.com", "b@example.com"]);
    // Act
    op.write(&mut console, APP, &op.wanted()).unwrap();
    // Assert
    assert_eq!(
        console.actions(),
        [
            ConsoleAction::Open(format!("app/{APP}/tracks/{TRACK}?tab=testers")),
            ConsoleAction::WaitFor("create email list button"),
            ConsoleAction::Press("create email list button"),
            ConsoleAction::WaitFor("email list name field"),
            ConsoleAction::Fill("email list name field", "New list".to_owned()),
            ConsoleAction::Enter("email addresses field", "a@example.com".to_owned()),
            ConsoleAction::Enter("email addresses field", "b@example.com".to_owned()),
            ConsoleAction::Press("Create button"),
            ConsoleAction::WaitGone("create email list dialog"),
        ]
    );
}

#[test]
fn write_verified_passes_when_the_read_back_shows_the_list_with_its_addresses() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(
        READ,
        json!({"1": [{"1": {"3": {"1": "5550000000000000003"}}, "2": "New list", "3": 1,
            "4": [{"1": "a@example.com"}]}]}),
    );
    let op = create(&["a@example.com"]);
    // Act
    let written = write_verified(&op, &mut console, APP, &op.wanted());
    // Assert
    written.unwrap();
    assert!(console.actions().contains(&ConsoleAction::WaitSaved));
}

#[test]
fn write_verified_refuses_with_26_when_the_list_does_not_appear() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, recorded());
    let op = create(&["a@example.com"]);
    // Act
    let refused = write_verified(&op, &mut console, APP, &op.wanted()).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::WebWrite);
    assert_eq!(refused.exit_code(), 26);
    assert!(
        refused.cause().starts_with("the email list: sent "),
        "{}",
        refused.cause()
    );
}

#[test]
fn write_verified_refuses_with_25_when_a_dialog_shows_after_create() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.dialog_after_save();
    let op = create(&["a@example.com"]);
    // Act
    let refused = write_verified(&op, &mut console, APP, &op.wanted()).unwrap_err();
    // Assert
    assert_eq!(refused.exit_code(), 25);
    assert!(
        !console
            .actions()
            .iter()
            .any(|action| matches!(action, ConsoleAction::Read(_))),
        "{:?}",
        console.actions()
    );
}
