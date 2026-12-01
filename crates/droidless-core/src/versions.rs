//! What Google Play requires, read from `versions.env` at the repository root (D7).

use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::SystemTime;

use crate::{Error, Result, Stage, parse_date};

/// `versions.env`, compiled in.
const TEXT: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../versions.env"));

/// Play's target API floors and the date of the 16 KB rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayFloors {
    /// The lowest target API of a phone or tablet app.
    pub phone: u32,
    pub wear: u32,
    pub automotive: u32,
    pub tv: u32,
    pub xr: u32,
    /// The lowest target API the 16 KB page size rule binds.
    pub page_size_target: u32,
    /// The UTC day from which an update that fails the rule cannot be released.
    pub page_size_from: SystemTime,
}

/// The floors, parsed once.
///
/// # Errors
///
/// Fails in the `run` stage when `versions.env` cannot be read; a test proves it can, so this
/// is a bug in droidless.
pub fn play_floors() -> Result<PlayFloors> {
    static FLOORS: OnceLock<core::result::Result<PlayFloors, String>> = OnceLock::new();
    FLOORS
        .get_or_init(|| parse(TEXT))
        .clone()
        .map_err(|reason| unreadable(&reason))
}

fn unreadable(reason: &str) -> Error {
    Error::new(Stage::Run, format!("versions.env cannot be read: {reason}"))
        .with_fix("report this as a bug")
}

/// The keys of the file, each once.
const KEYS: [&str; 7] = [
    "PLAY_TARGET_API",
    "PLAY_TARGET_API_WEAR",
    "PLAY_TARGET_API_AUTOMOTIVE",
    "PLAY_TARGET_API_TV",
    "PLAY_TARGET_API_XR",
    "PLAY_16KB_TARGET_API",
    "PLAY_16KB_FROM",
];

fn parse(text: &str) -> core::result::Result<PlayFloors, String> {
    // Each key's line number and value.
    let mut found: BTreeMap<&str, (usize, &str)> = BTreeMap::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let number = index + 1;
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("line {number}: expected KEY=value"))?;
        let (key, value) = (key.trim(), value.trim());
        if !KEYS.contains(&key) {
            return Err(format!("line {number}: {key} is not a key droidless reads"));
        }
        if found.insert(key, (number, value)).is_some() {
            return Err(format!("line {number}: {key} is set twice"));
        }
    }
    let get = |key: &str| {
        found
            .get(key)
            .copied()
            .ok_or_else(|| format!("{key} is missing"))
    };
    let number = |key: &str| -> core::result::Result<u32, String> {
        let (line, value) = get(key)?;
        value
            .parse()
            .map_err(|_| format!("line {line}: {key} is not a number"))
    };
    let (line, from) = get("PLAY_16KB_FROM")?;
    Ok(PlayFloors {
        phone: number("PLAY_TARGET_API")?,
        wear: number("PLAY_TARGET_API_WEAR")?,
        automotive: number("PLAY_TARGET_API_AUTOMOTIVE")?,
        tv: number("PLAY_TARGET_API_TV")?,
        xr: number("PLAY_TARGET_API_XR")?,
        page_size_target: number("PLAY_16KB_TARGET_API")?,
        page_size_from: parse_date(from)
            .ok_or_else(|| format!("line {line}: PLAY_16KB_FROM is not a date as YYYY-MM-DD"))?,
    })
}

#[cfg(test)]
#[path = "versions_test.rs"]
mod tests;
