//! The release notes of `play/release-notes`, as Google takes them.

use droidless_core::{Error, Result, Stage};
use droidless_manifest::{Parts, PlayDir, Severity, validate};
use droidless_play::types::LocalizedText;

/// What a refused file tells the user to do.
const FIX: &str = "fix the file, or run droidless store validate to see every finding";

/// `play/release-notes` as Google's `LocalizedText`, sorted by language (D15).
///
/// The files are judged by `store validate`'s own findings for `play/release-notes/`, so the
/// two agree; text is already normalised by `load`.
///
/// # Errors
///
/// Fails in the `listing` stage naming the first file `validate` finds an error in.
pub fn release_notes(local: &PlayDir) -> Result<Vec<LocalizedText>> {
    let found = validate(local, None, &Parts::listing());
    let bad = found
        .iter()
        .find(|finding| finding.severity == Severity::Error && finding.path.starts_with(PREFIX));
    if let Some(finding) = bad {
        let join = if finding.message.starts_with("is ") {
            " "
        } else {
            ": "
        };
        return Err(Error::new(
            Stage::Listing,
            format!("{}{join}{}", finding.path, finding.message),
        )
        .with_fix(FIX));
    }
    Ok(local
        .release_notes
        .iter()
        .filter_map(|(language, file)| {
            Some(LocalizedText {
                language: Some(language.clone()),
                text: Some(file.text.clone()?),
                ..LocalizedText::default()
            })
        })
        .collect())
}

/// Where the findings of the notes are shown.
const PREFIX: &str = "play/release-notes/";

#[cfg(test)]
#[path = "notes_test.rs"]
mod tests;
