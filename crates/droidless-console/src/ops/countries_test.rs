use droidless_core::Stage;
use serde_json::Value;

use super::*;
use crate::{ConsoleAction, ScriptedConsole};

const DEV: &str = "1111111111111111111";
const APP: &str = "2222222222222222222";

/// The recorded tracks answer: production, beta and alpha.
fn recorded() -> Value {
    serde_json::from_str(include_str!("../../fixtures/tracks.json")).unwrap()
}

fn beta() -> ConsoleTrack {
    ConsoleTrack {
        id: "4700000000000000002".to_owned(),
        name: "beta".to_owned(),
        lists: Vec::new(),
        countries: vec!["BR".to_owned(), "PT".to_owned()],
        synced_with_production: false,
    }
}

fn given(codes: &[&str]) -> Vec<String> {
    codes.iter().map(|code| (*code).to_owned()).collect()
}

#[test]
fn country_codes_uppercases_sorts_and_drops_repeats_when_every_code_is_known() {
    // Arrange
    let codes = given(&["pt", "BR", "us", "Br"]);
    // Act
    let checked = country_codes(&codes).unwrap();
    // Assert
    assert_eq!(checked, given(&["BR", "PT", "US"]));
}

#[test]
fn country_codes_refuses_naming_the_unknown_codes_when_one_is_not_iso() {
    // Arrange
    let codes = given(&["BR", "XX", "Portugal"]);
    // Act
    let refused = country_codes(&codes).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::Usage);
    assert_eq!(
        refused.cause(),
        "XX and Portugal are not ISO 3166-1 country codes"
    );
    assert_eq!(
        refused.fix(),
        Some(
            "give each country as its two-letter code, such as BR or US; a code Play does not list passes this check, but Play Console shows no row for it"
        )
    );
}

#[test]
fn iso_codes_are_249_sorted_two_letter_codes_when_counted() {
    // Arrange
    let codes = ISO_3166;
    // Act
    let sorted = codes.windows(2).all(|pair| pair[0].0 < pair[1].0);
    // Assert
    assert_eq!(codes.len(), 249);
    assert!(sorted);
    assert!(codes.iter().all(|(code, name)| code.len() == 2
        && code.chars().all(|c| c.is_ascii_uppercase())
        && !name.is_empty()));
}

#[test]
fn read_parses_the_countries_when_the_console_answers_the_recorded_shape() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer("/tracks", recorded());
    // Act
    let countries = Countries::new(beta()).read(&mut console, APP).unwrap();
    // Assert
    assert_eq!(countries, given(&["BR", "PT"]));
}

#[test]
fn write_refuses_as_a_step_by_hand_and_opens_nothing_when_asked() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    // Act
    let refused = Countries::new(beta())
        .write(&mut console, APP, &given(&["BR"]))
        .unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::WebSession);
    assert!(
        refused
            .fix()
            .unwrap_or_default()
            .starts_with("Set the countries of beta"),
        "{:?}",
        refused.fix()
    );
    assert_eq!(console.actions(), Vec::<ConsoleAction>::new());
}

#[test]
fn page_is_the_track_s_countries_tab_when_asked() {
    // Arrange
    let op = Countries::new(beta());
    // Act
    let page = op.page(APP);
    // Assert
    assert_eq!(
        page,
        format!("app/{APP}/tracks/4700000000000000002?tab=countryAvailability")
    );
}

#[test]
fn country_name_gives_the_english_name_when_the_code_is_known() {
    // Arrange
    let codes = ["DE", "AG", "US", "XX"];
    // Act
    let names: Vec<Option<&str>> = codes.iter().map(|code| country_name(code)).collect();
    // Assert
    assert_eq!(
        names,
        [
            Some("Germany"),
            Some("Antigua & Barbuda"),
            Some("United States"),
            None
        ]
    );
}
