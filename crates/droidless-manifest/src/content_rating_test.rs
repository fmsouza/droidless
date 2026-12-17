use std::collections::BTreeMap;

use droidless_core::Stage;

use super::*;

const SHOWN: &str = "play/content-rating.yml";

#[test]
fn parse_reads_the_version_and_the_answers_when_the_file_names_both() {
    // Arrange
    let text = "\
questionnaire: \"10.0\"
answers:
  # Does the app contain violence?
  1: [2]
  7: [1, 3]
";
    // Act
    let file = ContentRatingFile::parse(text, SHOWN).unwrap();
    // Assert
    assert_eq!(file.questionnaire, "10.0");
    assert_eq!(
        file.answers,
        BTreeMap::from([(1, vec![2]), (7, vec![1, 3])])
    );
}

#[test]
fn parse_refuses_when_a_key_is_unknown() {
    // Arrange
    let text = "questionnaire: \"10.0\"\nanswers: {}\nrating: PEGI 3\n";
    // Act
    let error = ContentRatingFile::parse(text, SHOWN).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(error.cause().starts_with(SHOWN), "{error}");
}

#[test]
fn parse_refuses_when_a_question_id_is_not_a_number() {
    // Arrange
    let text = "questionnaire: \"10.0\"\nanswers:\n  violence: [1]\n";
    // Act
    let error = ContentRatingFile::parse(text, SHOWN).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
}

#[test]
fn doc_parses_its_bytes_when_they_are_the_file() {
    // Arrange
    let bytes = b"questionnaire: \"10.0\"\nanswers:\n  1: [2]\n".to_vec();
    let doc = ContentRatingDoc {
        path: std::path::PathBuf::from("play").join(CONTENT_RATING),
        sha256: crate::sha256_hex(&bytes),
        bytes,
    };
    // Act
    let file = doc.parse().unwrap();
    // Assert
    assert_eq!(file.answers, BTreeMap::from([(1, vec![2])]));
}

#[test]
fn doc_refuses_naming_the_file_when_it_is_not_utf8() {
    // Arrange
    let doc = ContentRatingDoc {
        path: std::path::PathBuf::from("play").join(CONTENT_RATING),
        sha256: String::new(),
        bytes: vec![0xFF, 0xFE],
    };
    // Act
    let error = doc.parse().unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(error.cause().contains(SHOWN), "{error}");
}
