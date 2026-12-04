use std::time::{Duration, UNIX_EPOCH};

use droidless_core::Stage;

use super::*;
use crate::answers;
use crate::ops::encode::{bytes, number, text};
use crate::{ConsoleAction, ScriptedConsole};

const DEV: &str = "1111111111111111111";
const APP: &str = "2222222222222222222";
const READ: &str = "publishing:startupData";
const READ_PATH: &str = "v1/developers/apps/publishing:startupData";
/// What stands for field 18's token in these answers.
const TOKEN: &str = "opaque-token-value";

/// The page data as recorded with nothing waiting: managed publishing `1.1`, `12.1`, the token
/// `18`, the last publish `21`; then `extra`.
fn page_data(managed: u64, extra: &[u8]) -> Vec<u8> {
    [
        bytes(1, &number(1, managed)),
        bytes(12, &number(1, 1)),
        text(18, TOKEN),
        bytes(21, &number(1, 1_700_000_000)),
        extra.to_vec(),
    ]
    .concat()
}

#[test]
fn read_finds_nothing_pending_when_the_answer_holds_only_the_recorded_fields() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, answers::answer(STARTUP_TYPE, &page_data(1, &[])));
    // Act
    let publishing = read_publishing(&mut console, APP).unwrap();
    // Assert
    assert_eq!(
        publishing,
        Publishing {
            managed: Some(Managed::Off),
            last_published: Some(UNIX_EPOCH + Duration::from_secs(1_700_000_000)),
            pending: Pending::Nothing,
        }
    );
    assert_eq!(
        console.actions(),
        [ConsoleAction::Read(READ_PATH.to_owned())]
    );
}

#[test]
fn read_says_changes_wait_when_the_answer_has_a_field_droidless_has_not_seen() {
    // Arrange: field 5, which the overview with nothing waiting did not hold.
    let mut console = ScriptedConsole::new(DEV);
    let extra = bytes(5, &text(1, "Store listing"));
    console.answer(READ, answers::answer(STARTUP_TYPE, &page_data(1, &extra)));
    // Act
    let publishing = read_publishing(&mut console, APP).unwrap();
    // Assert
    assert_eq!(publishing.pending, Pending::Unlisted);
}

#[test]
fn read_finds_no_publish_time_when_the_app_was_never_published() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(
        READ,
        answers::answer(STARTUP_TYPE, &bytes(1, &number(1, 1))),
    );
    // Act
    let publishing = read_publishing(&mut console, APP).unwrap();
    // Assert
    assert_eq!(publishing.last_published, None);
    assert_eq!(publishing.pending, Pending::Nothing);
}

#[test]
fn read_shows_managed_publishing_on_with_its_value_when_the_value_is_not_1() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, answers::answer(STARTUP_TYPE, &page_data(2, &[])));
    // Act
    let publishing = read_publishing(&mut console, APP).unwrap();
    // Assert
    assert_eq!(publishing.managed, Some(Managed::On(2)));
    assert_eq!(publishing.pending, Pending::Nothing);
}

#[test]
fn send_refuses_with_24_and_the_checklist_when_managed_publishing_is_on_and_changes_wait() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    let extra = bytes(5, &text(1, "Store listing"));
    console.answer(READ, answers::answer(STARTUP_TYPE, &page_data(2, &extra)));
    // Act
    let error = send_for_review(&mut console, APP).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 24);
    assert!(
        error
            .fix()
            .unwrap()
            .starts_with("Send the changes for review"),
        "{error:?}"
    );
}

#[test]
fn read_refuses_with_25_when_the_answer_is_another_page_s_data() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(
        READ,
        answers::answer("play.console.apps.api.Other", &page_data(1, &[])),
    );
    // Act
    let error = read_publishing(&mut console, APP).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 25);
}

#[test]
fn read_keeps_no_trace_of_the_token_when_it_reads_the_page_data() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, answers::answer(STARTUP_TYPE, &page_data(1, &[])));
    // A publish time that is a number, not a message: refused.
    let odd = number(21, 5);
    console.answer(READ, answers::answer(STARTUP_TYPE, &page_data(1, &odd)));
    // Act
    let read = read_publishing(&mut console, APP).unwrap();
    let refused = read_publishing(&mut console, APP).unwrap_err();
    // Assert
    assert!(!format!("{read:?}").contains(TOKEN));
    assert!(!format!("{refused:?}").contains(TOKEN));
}

#[test]
fn send_presses_nothing_when_nothing_is_pending() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, answers::publishing(false));
    // Act
    let publishing = send_for_review(&mut console, APP).unwrap();
    // Assert
    assert_eq!(publishing.pending, Pending::Nothing);
    assert_eq!(
        console.actions(),
        [ConsoleAction::Read(READ_PATH.to_owned())]
    );
}

#[test]
fn send_refuses_with_24_and_the_checklist_when_changes_are_pending() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, answers::publishing(true));
    // Act
    let error = send_for_review(&mut console, APP).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::WebSession);
    assert_eq!(error.exit_code(), 24);
    assert!(
        error
            .cause()
            .contains("droidless cannot send them for review yet"),
        "{}",
        error.cause()
    );
    let fix = error.fix().unwrap();
    assert!(
        fix.starts_with("Send the changes for review: Open the app, then Publishing overview"),
        "{fix}"
    );
    assert!(
        fix.contains(&format!("/developers/{DEV}/app-list")),
        "{fix}"
    );
    assert_eq!(
        console.actions(),
        [ConsoleAction::Read(READ_PATH.to_owned())]
    );
}
