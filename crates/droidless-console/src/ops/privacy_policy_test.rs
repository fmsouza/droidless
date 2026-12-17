use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use droidless_core::Stage;
use serde_json::{Value, json};

use super::*;
use crate::{ConsoleAction, ScriptedConsole, write_verified};

const DEV: &str = "1111111111111111111";
const APP: &str = "2222222222222222222";
const URL: &str = "https://example.com/privacy";
const READ: &str = "privacyPolicy:startupData";

/// The recorded answer: an `Any` whose field 1.1 is `https://example.com/privacy`.
fn recorded() -> Value {
    serde_json::from_str(include_str!(
        "../../fixtures/privacy-policy-startup-data.json"
    ))
    .unwrap()
}

/// An answer holding `payload` as the page data.
fn answer(payload: &[u8]) -> Value {
    json!({"1": {"1": format!("type.googleapis.com/{STARTUP_TYPE}"), "2": STANDARD.encode(payload)}})
}

/// Field 1 holding a message whose field 1 is `url`.
fn with_url(url: &str) -> Vec<u8> {
    let inner_len = u8::try_from(url.len()).unwrap();
    let mut inner = vec![0x0A, inner_len];
    inner.extend_from_slice(url.as_bytes());
    let mut out = vec![0x0A, u8::try_from(inner.len()).unwrap()];
    out.extend(inner);
    out
}

#[test]
fn read_parses_the_url_when_the_console_answers_the_recorded_shape() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, recorded());
    // Act
    let url = PrivacyPolicy.read(&mut console, APP);
    // Assert
    assert_eq!(url.unwrap().as_deref(), Some(URL));
    assert_eq!(
        console.actions(),
        [ConsoleAction::Read(
            "v1/developers/apps/appContent/privacyPolicy:startupData".to_owned()
        )]
    );
}

#[test]
fn read_finds_no_url_when_the_page_data_holds_none() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, answer(&[]));
    // Act
    let url = PrivacyPolicy.read(&mut console, APP);
    // Assert
    assert_eq!(url.unwrap(), None);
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
    let error = PrivacyPolicy.read(&mut console, APP).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(error.exit_code(), 25);
}

#[test]
fn read_refuses_with_25_when_the_url_is_not_text() {
    // Arrange: field 1.1 is a number.
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, answer(&[0x0A, 0x02, 0x08, 0x01]));
    // Act
    let error = PrivacyPolicy.read(&mut console, APP).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 25);
}

#[test]
fn write_fills_the_url_field_and_saves_when_the_url_changes() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, answer(&with_url("https://example.com/new")));
    let want = Some("https://example.com/new".to_owned());
    // Act
    let written = write_verified(&PrivacyPolicy, &mut console, APP, &want);
    // Assert
    written.unwrap();
    assert_eq!(
        console.actions(),
        [
            ConsoleAction::Open(format!("app/{APP}/app-content/privacy-policy")),
            ConsoleAction::WaitFor("privacy policy field"),
            ConsoleAction::Fill("privacy policy field", "https://example.com/new".to_owned()),
            ConsoleAction::Press("Save button"),
            ConsoleAction::WaitSaved,
            ConsoleAction::Read(
                "v1/developers/apps/appContent/privacyPolicy:startupData".to_owned()
            ),
        ]
    );
}

#[test]
fn write_verified_refuses_with_26_when_the_console_keeps_the_old_url() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, recorded());
    let want = Some("https://example.com/new".to_owned());
    // Act
    let error = write_verified(&PrivacyPolicy, &mut console, APP, &want).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 26);
    let fix = error.fix().unwrap();
    assert!(fix.contains("Privacy policy"), "{fix}");
}

#[test]
fn write_refuses_without_opening_the_page_when_no_url_is_wanted() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    // Act
    let error = PrivacyPolicy.write(&mut console, APP, &None).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    assert!(console.actions().is_empty());
}
