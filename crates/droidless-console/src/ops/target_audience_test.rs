use droidless_core::Stage;
use droidless_manifest::AgeGroup;

use super::*;
use crate::ops::encode::{answer, bytes, number, packed, text};
use crate::{ConsoleAction, ScriptedConsole, write_and_verify, write_verified};

const DEV: &str = "1111111111111111111";
const APP: &str = "2222222222222222222";
const READ: &str = "targetAudienceContent:startupData";
const READ_PATH: &str = "v1/developers/apps/appContent/targetAudienceContent:startupData";

/// The page data as recorded for an app for adults only: `1.1` = [6], `2` the privacy policy,
/// `10.1` = 1, `11` = 1, `14` = 1.
fn adults_only() -> Vec<u8> {
    [
        bytes(1, &packed(1, &[6])),
        text(2, "https://example.com/privacy"),
        bytes(10, &number(1, 1)),
        number(11, 1),
        number(14, 1),
    ]
    .concat()
}

fn read(payload: &[u8]) -> droidless_core::Result<Option<Audience>> {
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, answer(STARTUP_TYPE, payload));
    TargetAudience.read(&mut console, APP)
}

fn adults() -> Audience {
    Audience {
        ages: vec![AgeGroup::EighteenPlus],
        appeals_to_children: Some(false),
    }
}

#[test]
fn read_parses_adults_only_when_the_console_answers_the_recorded_shape() {
    // Arrange
    let payload = adults_only();
    // Act
    let audience = read(&payload);
    // Assert
    assert_eq!(audience.unwrap(), Some(adults()));
}

#[test]
fn read_maps_age_ids_to_names_when_the_console_lists_them() {
    // Arrange
    let payload = bytes(1, &packed(1, &[6, 1, 2, 3, 4, 5]));
    // Act
    let audience = read(&payload);
    // Assert
    let audience = audience.unwrap().unwrap();
    assert_eq!(audience.ages, AgeGroup::ALL);
    assert_eq!(audience.appeals_to_children, None);
}

#[test]
fn read_is_unanswered_when_the_page_data_holds_no_ages() {
    // Arrange
    let payload = text(2, "https://example.com/privacy");
    // Act
    let audience = read(&payload);
    // Assert
    assert_eq!(audience.unwrap(), None);
}

#[test]
fn read_refuses_with_25_when_an_age_id_is_unknown() {
    // Arrange
    let payload = bytes(1, &packed(1, &[6, 7]));
    // Act
    let error = read(&payload).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(error.exit_code(), 25);
    assert!(error.cause().contains('7'), "{}", error.cause());
}

#[test]
fn read_refuses_with_25_when_field_11_is_neither_0_nor_1() {
    // Arrange
    let payload = [bytes(1, &packed(1, &[6])), number(11, 2)].concat();
    // Act
    let error = read(&payload).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 25);
}

#[test]
fn read_refuses_with_25_when_the_payload_is_missing() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(
        READ,
        serde_json::json!({"1": {"1": format!("type.googleapis.com/{STARTUP_TYPE}")}}),
    );
    // Act
    let error = TargetAudience.read(&mut console, APP).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 25);
}

#[test]
fn write_ticks_18_plus_and_saves_when_the_audience_changes_to_adults() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, answer(STARTUP_TYPE, &adults_only()));
    // Act
    let written = write_verified(&TargetAudience, &mut console, APP, &Some(adults()));
    // Assert
    written.unwrap();
    let mut expected = vec![
        ConsoleAction::Open(format!("app/{APP}/app-content/target-audience-content")),
        ConsoleAction::WaitFor("18+ checkbox"),
        ConsoleAction::Check("5 and under checkbox", false),
        ConsoleAction::Check("6-8 checkbox", false),
        ConsoleAction::Check("9-12 checkbox", false),
        ConsoleAction::Check("13-15 checkbox", false),
        ConsoleAction::Check("16-17 checkbox", false),
        ConsoleAction::Check("18+ checkbox", true),
    ];
    // The scripted Next never goes, so the write presses it as often as the stepper may need.
    expected.extend(std::iter::repeat_n(
        ConsoleAction::Press("Next button"),
        STEPS,
    ));
    expected.extend([
        ConsoleAction::WaitSaved,
        ConsoleAction::Read(READ_PATH.to_owned()),
    ]);
    assert_eq!(console.actions(), expected);
}

#[test]
fn write_refuses_with_25_when_the_stepper_shows_no_next_button() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.present("Next button", None);
    // Act
    let error = TargetAudience
        .write(&mut console, APP, &Some(adults()))
        .unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 25);
    assert!(error.cause().contains("Next button"), "{}", error.cause());
}

/// The error a press gives when the session ends under it.
fn signed_out() -> droidless_core::Error {
    droidless_core::Error::new(Stage::WebSession, "Google asked to sign in again")
}

#[test]
fn write_and_verify_reports_saved_when_a_press_after_the_first_next_fails() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.press_fails("Next button", 1, signed_out());
    // Act
    let failed = write_and_verify(&TargetAudience, &mut console, APP, &Some(adults())).unwrap_err();
    // Assert
    assert!(
        failed.saved,
        "a later Next saves what the first one checked"
    );
    assert_eq!(failed.error.exit_code(), 24);
}

#[test]
fn write_and_verify_reports_not_saved_when_the_first_next_fails() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.press_fails("Next button", 0, signed_out());
    // Act
    let failed = write_and_verify(&TargetAudience, &mut console, APP, &Some(adults())).unwrap_err();
    // Assert
    assert!(!failed.saved);
    assert_eq!(failed.error.exit_code(), 24);
}

#[test]
fn write_refuses_with_the_checklist_when_the_audience_includes_children() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    let want = Audience {
        ages: vec![AgeGroup::NineToTwelve, AgeGroup::EighteenPlus],
        appeals_to_children: Some(true),
    };
    // Act
    let error = TargetAudience
        .write(&mut console, APP, &Some(want))
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::WebSession);
    assert!(
        error.fix().unwrap().starts_with("Set the target audience:"),
        "{error}"
    );
    assert!(error.cause().contains("9-12"), "{}", error.cause());
    assert!(console.actions().is_empty());
}

#[test]
fn writes_is_true_only_for_adults_who_do_not_appeal_to_children_when_asked() {
    // Arrange
    let wants = [
        adults(),
        Audience {
            appeals_to_children: Some(true),
            ..adults()
        },
        Audience {
            ages: vec![AgeGroup::SixteenToSeventeen, AgeGroup::EighteenPlus],
            ..adults()
        },
    ];
    // Act
    let writes: Vec<bool> = wants
        .iter()
        .map(|want| TargetAudience.writes(want))
        .collect();
    // Assert
    assert_eq!(writes, [true, false, false]);
}

#[test]
fn audience_declared_sorts_the_ages_when_built_from_app_yml() {
    // Arrange
    let declared = droidless_manifest::TargetAudience {
        ages: vec![AgeGroup::EighteenPlus, AgeGroup::SixteenToSeventeen],
        appeals_to_children: false,
    };
    // Act
    let audience = Audience::declared(&declared);
    // Assert
    assert_eq!(
        audience.ages,
        [AgeGroup::SixteenToSeventeen, AgeGroup::EighteenPlus]
    );
    assert_eq!(audience.appeals_to_children, Some(false));
}

#[test]
fn bands_select_the_nth_band_by_structure_when_each_checkbox_has_its_own_row() {
    // Arrange
    let controls = TargetAudience.controls();
    // Act
    let selectors: Vec<&str> = controls[..6]
        .iter()
        .map(|control| control.selectors[0])
        .collect();
    // Assert
    for (index, selector) in selectors.iter().enumerate() {
        assert_eq!(
            *selector,
            format!(
                r#":nth-child({} of :has(> [debug-id="age-band-checkboxes"])) > [debug-id="age-band-checkboxes"]"#,
                index + 1
            )
        );
    }
}
