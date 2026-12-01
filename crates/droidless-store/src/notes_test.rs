use super::*;
use crate::fixture_test::tree;

fn pair(note: &LocalizedText) -> (&str, &str) {
    (
        note.language.as_deref().unwrap_or_default(),
        note.text.as_deref().unwrap_or_default(),
    )
}

#[test]
fn release_notes_are_sorted_and_normalised_when_play_has_two_languages() {
    // Arrange
    let (_dir, play) = tree(&[
        ("release-notes/en-US.txt", b"Fixes\r\nand more\r\n"),
        ("release-notes/de-DE.txt", "Behoben\n".as_bytes()),
    ]);
    // Act
    let notes = release_notes(&play).unwrap();
    // Assert
    let pairs: Vec<_> = notes.iter().map(pair).collect();
    assert_eq!(pairs, [("de-DE", "Behoben"), ("en-US", "Fixes\nand more")]);
}

#[test]
fn release_notes_are_none_when_the_directory_has_no_file() {
    // Arrange
    let (_dir, play) = tree(&[("app.yml", b"defaultLanguage: en-US\n")]);
    // Act
    let notes = release_notes(&play).unwrap();
    // Assert
    assert!(notes.is_empty());
}

#[test]
fn release_notes_is_exit_20_when_a_file_is_over_500_characters() {
    // Arrange
    let long = "n".repeat(501);
    let (_dir, play) = tree(&[("release-notes/en-US.txt", long.as_bytes())]);
    // Act
    let error = release_notes(&play).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        error.to_string(),
        "[listing] play/release-notes/en-US.txt: release notes are 501 characters; Play allows 500 \
         — fix the file, or run droidless store validate to see every finding"
    );
}

#[test]
fn release_notes_is_exit_20_when_a_file_is_empty() {
    // Arrange
    let (_dir, play) = tree(&[("release-notes/en-US.txt", b"\n")]);
    // Act
    let error = release_notes(&play).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        error.to_string(),
        "[listing] play/release-notes/en-US.txt: release notes are empty; write them or remove the \
         file — fix the file, or run droidless store validate to see every finding"
    );
}

#[test]
fn release_notes_ignores_a_finding_outside_release_notes_when_the_notes_are_fine() {
    // Arrange
    let (_dir, play) = tree(&[
        ("release-notes/en-US.txt", b"Fixes\n"),
        ("listings/en-US/title.txt", "t".repeat(31).as_bytes()),
    ]);
    // Act
    let notes = release_notes(&play).unwrap();
    // Assert
    assert_eq!(notes.len(), 1);
}

#[test]
fn release_notes_is_exit_20_when_a_file_is_not_utf8() {
    // Arrange
    let (_dir, play) = tree(&[("release-notes/en-US.txt", &[0xff, 0xfe, 0x41])]);
    // Act
    let error = release_notes(&play).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        error.to_string(),
        "[listing] play/release-notes/en-US.txt is not UTF-8 text; save it as UTF-8 — fix the \
         file, or run droidless store validate to see every finding"
    );
}
