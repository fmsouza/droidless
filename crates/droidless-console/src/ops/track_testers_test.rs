use droidless_core::Stage;
use serde_json::{Value, json};

use super::*;
use crate::{ConsoleAction, ScriptedConsole, write_verified};

const DEV: &str = "1111111111111111111";
const APP: &str = "2222222222222222222";
const READ: &str = "/tracks";
const QA: &str = "5550000000000000001";
const LICENSE: &str = "5550000000000000002";

/// The recorded answer: production, beta (tested by `QA team`) and alpha.
fn recorded() -> Value {
    serde_json::from_str(include_str!("../../fixtures/tracks.json")).unwrap()
}

fn list(id: &str, name: &str) -> EmailList {
    EmailList {
        id: id.to_owned(),
        name: name.to_owned(),
        addresses: Vec::new(),
        count: 0,
        google_made: false,
    }
}

/// The beta track as recorded.
fn beta() -> ConsoleTrack {
    ConsoleTrack {
        id: "4700000000000000002".to_owned(),
        name: "beta".to_owned(),
        lists: vec![QA.to_owned()],
        countries: vec!["BR".to_owned(), "PT".to_owned()],
        synced_with_production: false,
    }
}

/// The lists of beta's Testers tab, as the operation is given them.
fn op() -> TrackLists {
    TrackLists::new(
        beta(),
        vec![list(QA, "QA team"), list(LICENSE, "License testers")],
    )
}

#[test]
fn read_parses_the_tracks_when_the_console_answers_the_recorded_shape() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, recorded());
    // Act
    let tracks = console_tracks(&mut console, APP).unwrap();
    // Assert
    assert_eq!(tracks.len(), 3);
    assert_eq!(tracks[1], beta());
    assert_eq!(
        tracks[0].countries,
        ["BR".to_owned(), "US".to_owned()],
        "the regions of a country are not countries"
    );
    assert!(tracks[2].synced_with_production);
    assert_eq!(
        console.actions(),
        [ConsoleAction::Read(format!(
            "v1/developers/{DEV}/apps/{APP}/tracks"
        ))]
    );
}

#[test]
fn read_refuses_with_25_when_a_track_lacks_its_id() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, json!({"1": [{"3": "beta"}]}));
    // Act
    let refused = console_tracks(&mut console, APP).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(refused.exit_code(), 25);
    assert_eq!(
        refused.cause(),
        "a track of the Console's answer lacks its ID or name"
    );
}

#[test]
fn read_refuses_with_25_when_a_list_on_a_track_lacks_its_id() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(
        READ,
        json!({"1": [{"1": {"3": {"1": "4700000000000000002"}}, "3": "beta",
            "5": {"3": {"1": [{"1": {"1": DEV}}]}}}]}),
    );
    // Act
    let refused = console_tracks(&mut console, APP).unwrap_err();
    // Assert
    assert_eq!(refused.exit_code(), 25);
    assert_eq!(
        refused.cause(),
        "an email list on the track beta lacks its ID"
    );
}

#[test]
fn console_track_refuses_naming_the_tracks_when_the_track_is_unknown() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, recorded());
    // Act
    let refused = console_track(&mut console, APP, "gamma").unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::Usage);
    assert_eq!(
        refused.cause(),
        "the app has no track gamma; its tracks are production, beta and alpha"
    );
}

#[test]
fn read_gives_the_lists_on_the_track_sorted_when_the_track_is_read_again() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, recorded());
    // Act
    let lists = op().read(&mut console, APP).unwrap();
    // Assert
    assert_eq!(lists, [QA.to_owned()]);
}

#[test]
fn write_ticks_the_added_lists_unticks_the_removed_and_saves_when_the_lists_change() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    // Act
    op().write(&mut console, APP, &vec![LICENSE.to_owned()])
        .unwrap();
    // Assert
    assert_eq!(
        console.actions(),
        [
            ConsoleAction::Open(format!("app/{APP}/tracks/4700000000000000002?tab=testers")),
            ConsoleAction::WaitFor("email list table"),
            ConsoleAction::CheckLabelled("email list checkbox", "License testers".to_owned(), true),
            ConsoleAction::CheckLabelled("email list checkbox", "QA team".to_owned(), false),
            ConsoleAction::Press("Save button"),
        ]
    );
}

#[test]
fn write_verified_passes_when_the_track_shows_the_lists_after_the_save() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(
        READ,
        json!({"1": [{"1": {"3": {"1": "4700000000000000002"}}, "3": "beta",
            "5": {"3": {"1": [{"3": {"1": LICENSE}}, {"3": {"1": QA}}]}}}]}),
    );
    let want = vec![QA.to_owned(), LICENSE.to_owned()];
    // Act
    let written = write_verified(&op(), &mut console, APP, &want);
    // Assert
    assert!(written.is_ok(), "{written:?}");
    assert_eq!(
        console.actions().last(),
        Some(&ConsoleAction::Read(format!(
            "v1/developers/{DEV}/apps/{APP}/tracks"
        )))
    );
}

#[test]
fn write_verified_refuses_with_26_when_the_track_does_not_show_the_list() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, recorded());
    let want = vec![QA.to_owned(), LICENSE.to_owned()];
    // Act
    let refused = write_verified(&op(), &mut console, APP, &want).unwrap_err();
    // Assert
    assert_eq!(refused.exit_code(), 26);
    assert!(
        refused
            .fix()
            .unwrap_or_default()
            .starts_with("Set the email lists that test beta"),
        "{:?}",
        refused.fix()
    );
}

fn internal() -> TrackLists {
    let mut track = beta();
    track.name = "internal".to_owned();
    TrackLists::new(
        track,
        vec![list(QA, "QA team"), list(LICENSE, "License testers")],
    )
}

#[test]
fn write_presses_the_internal_save_button_when_the_track_is_internal() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    // Act
    internal()
        .write(&mut console, APP, &vec![LICENSE.to_owned()])
        .unwrap();
    // Assert
    assert_eq!(
        console.actions().last(),
        Some(&ConsoleAction::Press("internal track Save button"))
    );
    assert!(
        internal()
            .controls()
            .iter()
            .any(|control| control.selectors == [r#"[debug-id="save-button"]"#])
    );
}

#[test]
fn write_presses_the_shared_save_button_when_the_track_is_closed() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    // Act
    op().write(&mut console, APP, &vec![LICENSE.to_owned()])
        .unwrap();
    // Assert
    assert_eq!(
        console.actions().last(),
        Some(&ConsoleAction::Press("Save button"))
    );
    assert!(
        op().controls()
            .iter()
            .any(|control| control.selectors == [r#"[debug-id="main-button"]"#])
    );
}
