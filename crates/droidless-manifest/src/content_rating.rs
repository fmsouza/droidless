//! `play/content-rating.yml`: the answers to the content-rating questionnaire, by IARC question
//! ID, for one version of the questionnaire.
//!
//! The Console gives no read of a filled questionnaire (the research document's "Settled", item
//! 6): `store pull` leaves the file as it is, and whether it changed since the last push is told
//! from the hash of its bytes.

use std::collections::BTreeMap;
use std::path::PathBuf;

use droidless_core::{Result, parse_yaml};
use serde::{Deserialize, Serialize};

use crate::project::not_utf8;

/// The file's name in `play/`, which `declarations.contentRating.answers` names.
pub const CONTENT_RATING: &str = "content-rating.yml";

/// How the file is named in a message.
const SHOWN: &str = "play/content-rating.yml";

/// The answers to one version of the questionnaire.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContentRatingFile {
    /// The questionnaire's version, as the Console numbers it (`"10.0"`).
    pub questionnaire: String,
    /// Each question's ID, with the IDs of the answers given to it.
    pub answers: BTreeMap<u32, Vec<u32>>,
}

impl ContentRatingFile {
    /// Reads the file's text. A refusal is a config error that starts with `shown`.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when the text is not the file's YAML.
    pub fn parse(text: &str, shown: &str) -> Result<Self> {
        parse_yaml(text, shown, crate::FIX)
    }
}

/// `play/content-rating.yml` as `load` finds it: its bytes, parsed only when asked, so a broken
/// file stops only the commands that use it.
#[derive(Debug, Clone)]
pub struct ContentRatingDoc {
    pub path: PathBuf,
    pub bytes: Vec<u8>,
    /// The hash of `bytes`, which tells whether the file changed since the last push.
    pub sha256: String,
}

impl ContentRatingDoc {
    /// The answers the file holds.
    ///
    /// # Errors
    ///
    /// Fails in the `config` stage when the file is not UTF-8 or not the file's YAML.
    pub fn parse(&self) -> Result<ContentRatingFile> {
        let text = std::str::from_utf8(&self.bytes).map_err(|_| not_utf8(SHOWN))?;
        ContentRatingFile::parse(text, SHOWN)
    }
}

#[cfg(test)]
#[path = "content_rating_test.rs"]
mod tests;
