use std::collections::BTreeMap;

use droidless_core::Stage;
use droidless_manifest::ContentRatingFile;
use serde_json::{Value, json};

use super::*;
use crate::{ConsoleAction, ScriptedConsole};

const DEV: &str = "1111111111111111111";
const APP: &str = "2222222222222222222";
const READ: &str = "contentRating/filledQuestionnaireOverviews";

/// The recorded answer, with placeholders: one submitted questionnaire rated by two authorities.
fn recorded() -> Value {
    serde_json::from_str(include_str!("../../fixtures/content-rating-overviews.json")).unwrap()
}

fn read(body: Value) -> droidless_core::Result<Option<Rating>> {
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, body);
    ContentRating::default().read(&mut console, APP)
}

fn pegi() -> AuthorityRating {
    AuthorityRating {
        authority: 1,
        region: Some("EU".into()),
        rating: "PEGI 3".into(),
        descriptors: Vec::new(),
    }
}

fn esrb() -> AuthorityRating {
    AuthorityRating {
        authority: 2,
        region: Some("US".into()),
        rating: "Everyone".into(),
        descriptors: vec!["Mild Fantasy Violence".into()],
    }
}

#[test]
fn read_parses_the_resulting_rating_when_the_console_answers_the_recorded_shape() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, recorded());
    // Act
    let rating = ContentRating::default().read(&mut console, APP);
    // Assert
    let expected = Rating {
        email: Some("rating@example.com".into()),
        ratings: vec![pegi(), esrb()],
    };
    assert_eq!(rating.unwrap(), Some(expected));
    assert_eq!(
        console.actions(),
        [ConsoleAction::Read(format!(
            "v1/developers/{DEV}/apps/{APP}/contentRating/filledQuestionnaireOverviews?filter=submitted"
        ))]
    );
}

#[test]
fn read_is_none_when_no_questionnaire_was_submitted() {
    // Arrange
    let body = json!({});
    // Act
    let rating = read(body);
    // Assert
    assert_eq!(rating.unwrap(), None);
}

#[test]
fn read_refuses_with_25_when_a_rating_lacks_its_text() {
    // Arrange
    let body = json!({"1": [{"2": "rating@example.com", "10": [{"1": 1, "6": "EU"}]}]});
    // Act
    let error = read(body).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(error.exit_code(), 25);
}

#[test]
fn read_refuses_with_25_when_the_list_is_not_a_list() {
    // Arrange
    let body = json!({"1": {"2": "rating@example.com"}});
    // Act
    let error = read(body).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 25);
}

#[test]
fn read_compares_the_resulting_rating_when_answers_cannot_be_read() {
    // Arrange: the same ratings in another order, then one with another descriptor.
    let reordered = json!({"1": [{"2": "rating@example.com", "10": [
        {"1": "1", "4": "PEGI 3", "6": "EU"},
        {"1": 2, "4": "Everyone", "6": "US", "7": ["Mild Fantasy Violence"]}
    ]}]});
    let other = json!({"1": [{"2": "rating@example.com", "10": [
        {"1": 1, "4": "PEGI 3", "6": "EU"},
        {"1": 2, "4": "Everyone", "6": "US", "7": ["Fantasy Violence"]}
    ]}]});
    // Act
    let first = read(recorded()).unwrap();
    let same = read(reordered).unwrap();
    let changed = read(other).unwrap();
    // Assert
    assert_eq!(first, same);
    assert_ne!(first, changed);
}

#[test]
fn read_refuses_with_25_when_the_questionnaire_version_is_unknown() {
    // Arrange
    let file = ContentRatingFile {
        questionnaire: "10.0".into(),
        answers: BTreeMap::from([(1, vec![2])]),
    };
    // Act
    let error = ContentRating::default()
        .answers_for(&file, "11.0")
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(error.exit_code(), 25);
    assert!(error.cause().contains("11.0"), "{}", error.cause());
    assert!(error.cause().contains("10.0"), "{}", error.cause());
}

#[test]
fn answers_for_gives_the_answers_when_the_version_matches() {
    // Arrange
    let file = ContentRatingFile {
        questionnaire: "10.0".into(),
        answers: BTreeMap::from([(1, vec![2])]),
    };
    // Act
    let answers = ContentRating::default().answers_for(&file, "10.0");
    // Assert
    assert_eq!(answers.unwrap(), &file.answers);
}

#[test]
fn write_refuses_when_the_iarc_terms_are_not_accepted_for_a_first_rating() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, json!({}));
    let op = ContentRating { iarc_terms: false };
    // Act
    let error = op.write(&mut console, APP, &None).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Usage);
    assert!(
        error.fix().unwrap().contains("--accept iarc-terms"),
        "{error}"
    );
    assert!(
        !console
            .actions()
            .iter()
            .any(|action| matches!(action, ConsoleAction::Open(_))),
        "{:?}",
        console.actions()
    );
}

#[test]
fn write_refuses_with_the_checklist_when_the_terms_are_accepted() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, json!({}));
    let op = ContentRating { iarc_terms: true };
    // Act
    let error = op.write(&mut console, APP, &None).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::WebSession);
    assert!(
        error
            .fix()
            .unwrap()
            .starts_with("Fill the content-rating questionnaire:"),
        "{error}"
    );
}

#[test]
fn write_needs_no_terms_when_the_app_is_already_rated() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, recorded());
    let op = ContentRating { iarc_terms: false };
    // Act
    let error = op.write(&mut console, APP, &None).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::WebSession);
}

#[test]
fn writes_is_false_when_the_questionnaire_form_is_not_recorded() {
    // Arrange
    let op = ContentRating { iarc_terms: true };
    // Act
    let writes = op.writes();
    // Assert
    assert!(!writes);
}
