use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use droidless_core::Stage;
use serde_json::{Value, json};

use super::*;
use crate::{ConsoleAction, ScriptedConsole, write_verified};

const DEV: &str = "1111111111111111111";
const APP: &str = "2222222222222222222";
const READ: &str = "adsDeclaration:startupData";
const READ_PATH: &str = "v1/developers/apps/appContent/adsDeclaration:startupData";

/// An answer holding `payload` as the page data.
fn answer(payload: &[u8]) -> Value {
    json!({"1": {"1": format!("type.googleapis.com/{STARTUP_TYPE}"), "2": STANDARD.encode(payload)}})
}

#[test]
fn read_maps_1_to_no_ads_when_the_console_answers_1() {
    // Arrange: field 1 = 1, as the Portavia run's write left it.
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, answer(&[0x08, 0x01]));
    // Act
    let ads = Ads.read(&mut console, APP);
    // Assert
    assert_eq!(ads.unwrap(), Some(false));
    assert_eq!(
        console.actions(),
        [ConsoleAction::Read(READ_PATH.to_owned())]
    );
}

#[test]
fn read_is_unanswered_when_the_page_data_holds_no_answer() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, answer(&[]));
    // Act
    let ads = Ads.read(&mut console, APP);
    // Assert
    assert_eq!(ads.unwrap(), None);
}

#[test]
fn read_refuses_with_25_when_the_answer_is_one_droidless_has_not_seen() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, answer(&[0x08, 0x02]));
    // Act
    let error = Ads.read(&mut console, APP).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(error.exit_code(), 25);
    assert!(error.cause().contains('2'), "{}", error.cause());
}

#[test]
fn read_refuses_with_25_when_the_payload_is_missing() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(
        READ,
        json!({"1": {"1": format!("type.googleapis.com/{STARTUP_TYPE}")}}),
    );
    // Act
    let error = Ads.read(&mut console, APP).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 25);
}

#[test]
fn write_ticks_no_ads_and_saves_when_ads_change_to_no() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, answer(&[0x08, 0x01]));
    // Act
    let written = write_verified(&Ads, &mut console, APP, &Some(false));
    // Assert
    written.unwrap();
    assert_eq!(
        console.actions(),
        [
            ConsoleAction::Open(format!("app/{APP}/app-content/ads-declaration")),
            ConsoleAction::WaitFor("no ads radio"),
            ConsoleAction::Check("no ads radio", true),
            ConsoleAction::Press("Save button"),
            ConsoleAction::WaitSaved,
            ConsoleAction::Read(READ_PATH.to_owned()),
        ]
    );
}

#[test]
fn write_refuses_with_the_checklist_when_the_app_contains_ads() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    // Act
    let error = Ads.write(&mut console, APP, &Some(true)).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::WebSession);
    assert!(error.fix().unwrap().starts_with("Declare ads:"), "{error}");
    assert!(console.actions().is_empty());
}

#[test]
fn writes_is_true_only_for_no_ads_when_asked() {
    // Arrange
    let wants = [Some(false), Some(true), None];
    // Act
    let writes: Vec<bool> = wants.iter().map(|want| Ads.writes(want)).collect();
    // Assert
    assert_eq!(writes, [true, false, false]);
}
