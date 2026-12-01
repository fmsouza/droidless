//! The listing's text files: how a value is normalised, counted and written.

use std::path::PathBuf;

/// A text as Play and the file compare it (D6): no byte-order mark, LF line breaks, no trailing
/// line breaks.
#[must_use]
pub fn normalise(text: &str) -> String {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    text.replace("\r\n", "\n")
        .trim_end_matches('\n')
        .to_string()
}

/// The length Play limits: Unicode scalar values, not bytes.
#[must_use]
pub fn char_count(text: &str) -> usize {
    text.chars().count()
}

/// What pull writes for a value: the value and one final line break; nothing for an empty value.
#[must_use]
pub fn text_file_bytes(value: &str) -> Vec<u8> {
    if value.is_empty() {
        return Vec::new();
    }
    format!("{value}\n").into_bytes()
}

/// A text of a locale's listing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TextField {
    Title,
    ShortDescription,
    FullDescription,
    VideoUrl,
}

impl TextField {
    pub const ALL: [Self; 4] = [
        Self::Title,
        Self::ShortDescription,
        Self::FullDescription,
        Self::VideoUrl,
    ];

    /// The file under `listings/<locale>/`.
    #[must_use]
    pub const fn file_name(self) -> &'static str {
        match self {
            Self::Title => "title.txt",
            Self::ShortDescription => "short_description.txt",
            Self::FullDescription => "full_description.txt",
            Self::VideoUrl => "video_url.txt",
        }
    }

    /// Google's field name in a `Listing`.
    #[must_use]
    pub const fn wire(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::ShortDescription => "shortDescription",
            Self::FullDescription => "fullDescription",
            Self::VideoUrl => "video",
        }
    }

    /// The most characters Play takes (D5); the video address has no limit.
    #[must_use]
    pub const fn limit(self) -> Option<usize> {
        match self {
            Self::Title => Some(30),
            Self::ShortDescription => Some(80),
            Self::FullDescription => Some(4000),
            Self::VideoUrl => None,
        }
    }
}

/// The most characters of a release note Play takes (D5).
pub const RELEASE_NOTES_LIMIT: usize = 500;

/// A text file read from disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextFile {
    pub path: PathBuf,
    /// The normalised text; `None` when the file is not UTF-8.
    pub text: Option<String>,
}

#[cfg(test)]
#[path = "text_test.rs"]
mod tests;
