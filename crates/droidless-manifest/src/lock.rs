//! `play/media.lock` and `play/data-safety.lock`: hashes droidless keeps between runs.

use std::collections::{BTreeMap, BTreeSet};

use droidless_core::{Error, Result, Stage};

pub const MEDIA_LOCK: &str = "media.lock";
pub const DATA_SAFETY_LOCK: &str = "data-safety.lock";

const HEADER: &str =
    "# droidless: Play's SHA-256 for images it stores differently from the file. Commit this file.";

fn is_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Play's hash for the images whose bytes it stores differently (D2), by the local file's hash.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaLock {
    entries: BTreeMap<String, String>,
}

impl MediaLock {
    /// Reads the file's text. A bad line is a config error naming it, after `shown`.
    pub fn parse(text: &str, shown: &str) -> Result<Self> {
        let mut entries = BTreeMap::new();
        for (index, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut words = line.split_whitespace();
            match (words.next(), words.next(), words.next()) {
                (Some(local), Some(play), None) if is_hash(local) && is_hash(play) => {
                    entries.insert(local.to_ascii_lowercase(), play.to_ascii_lowercase());
                }
                _ => {
                    return Err(Error::new(
                        Stage::Config,
                        format!(
                            "{shown} line {} is not two SHA-256 hashes",
                            index.saturating_add(1)
                        ),
                    )
                    .with_fix("fix the line or delete the file, then run droidless store pull"));
                }
            }
        }
        Ok(Self { entries })
    }

    /// The file's text: the header, then `<local> <play>` per line, sorted.
    #[must_use]
    pub fn render(&self) -> String {
        let mut text = format!("{HEADER}\n");
        for (local, play) in &self.entries {
            text.push_str(&format!("{local} {play}\n"));
        }
        text
    }

    /// Play's hash of the image whose file hash is `local`: the mapped one, else `local`.
    #[must_use]
    pub fn play_hash<'a>(&'a self, local: &'a str) -> &'a str {
        self.entries.get(local).map_or(local, String::as_str)
    }

    pub fn insert(&mut self, local: String, play: String) {
        self.entries.insert(local, play);
    }

    /// Drops the entries whose local hash is not in `locals`.
    pub fn retain(&mut self, locals: &BTreeSet<String>) {
        self.entries.retain(|local, _| locals.contains(local));
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// The hash `play/data-safety.lock` holds: one 64-hex line.
pub fn parse_data_safety_lock(text: &str, shown: &str) -> Result<String> {
    let line = text.trim();
    if is_hash(line) {
        return Ok(line.to_ascii_lowercase());
    }
    Err(
        Error::new(Stage::Config, format!("{shown} is not a SHA-256 hash"))
            .with_fix("delete the file; the next store push sends the CSV again"),
    )
}

#[must_use]
pub fn render_data_safety_lock(sha256: &str) -> String {
    format!("{sha256}\n")
}

#[cfg(test)]
#[path = "lock_test.rs"]
mod tests;
