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

/// The Android SDK and JDK pins `setup` installs and `build` checks (D35).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdkPins {
    /// The platform's API level (`platforms;android-<n>`).
    pub platform: u32,
    pub build_tools: String,
    /// The NDK version as `sdkmanager` names it (`ndk;<version>`).
    pub ndk: String,
    /// The command-line tools build in the download's file name (D4).
    pub cmdline_tools_build: String,
    /// About how large that download is, in megabytes: the licence question names it (D3).
    pub cmdline_tools_mb: u32,
    pub cmdline_tools_sha256_linux: String,
    pub cmdline_tools_sha256_mac_x86_64: String,
    pub cmdline_tools_sha256_mac_arm64: String,
    /// The oldest JDK major version droidless accepts.
    pub jdk_min: u32,
}

/// The SDK and JDK pins, parsed once.
///
/// # Errors
///
/// Fails in the `run` stage when `versions.env` cannot be read; a test proves it can, so this
/// is a bug in droidless.
pub fn sdk_pins() -> Result<SdkPins> {
    static PINS: OnceLock<core::result::Result<SdkPins, String>> = OnceLock::new();
    PINS.get_or_init(|| parse_sdk(TEXT))
        .clone()
        .map_err(|reason| unreadable(&reason))
}

/// The keys of the file, each once.
const KEYS: [&str; 16] = [
    "PLAY_TARGET_API",
    "PLAY_TARGET_API_WEAR",
    "PLAY_TARGET_API_AUTOMOTIVE",
    "PLAY_TARGET_API_TV",
    "PLAY_TARGET_API_XR",
    "PLAY_16KB_TARGET_API",
    "PLAY_16KB_FROM",
    "SDK_PLATFORM",
    "SDK_BUILD_TOOLS",
    "SDK_NDK",
    "SDK_CMDLINE_TOOLS_BUILD",
    "SDK_CMDLINE_TOOLS_MB",
    "SDK_CMDLINE_TOOLS_SHA256_LINUX",
    "SDK_CMDLINE_TOOLS_SHA256_MAC_X86_64",
    "SDK_CMDLINE_TOOLS_SHA256_MAC_ARM64",
    "JDK_MIN",
];

/// Each key's line number and value; a line that is not a known key, or a key twice, is refused.
type Found<'a> = BTreeMap<&'a str, (usize, &'a str)>;

fn lines(text: &str) -> core::result::Result<Found<'_>, String> {
    let mut found: Found<'_> = BTreeMap::new();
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
    Ok(found)
}

fn get<'a>(found: &Found<'a>, key: &str) -> core::result::Result<(usize, &'a str), String> {
    found
        .get(key)
        .copied()
        .ok_or_else(|| format!("{key} is missing"))
}

fn number(found: &Found<'_>, key: &str) -> core::result::Result<u32, String> {
    let (line, value) = get(found, key)?;
    value
        .parse()
        .map_err(|_| format!("line {line}: {key} is not a number"))
}

fn text_of(found: &Found<'_>, key: &str) -> core::result::Result<String, String> {
    let (line, value) = get(found, key)?;
    if value.is_empty() {
        return Err(format!("line {line}: {key} is empty"));
    }
    Ok(value.to_owned())
}

/// A SHA-256 as 64 lower-case hex digits.
fn sha256_of(found: &Found<'_>, key: &str) -> core::result::Result<String, String> {
    let value = text_of(found, key)?;
    let (line, _) = get(found, key)?;
    if value.len() != 64
        || !value
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(format!(
            "line {line}: {key} is not a SHA-256 in lower-case hex"
        ));
    }
    Ok(value)
}

fn parse_sdk(text: &str) -> core::result::Result<SdkPins, String> {
    let found = lines(text)?;
    Ok(SdkPins {
        platform: number(&found, "SDK_PLATFORM")?,
        build_tools: text_of(&found, "SDK_BUILD_TOOLS")?,
        ndk: text_of(&found, "SDK_NDK")?,
        cmdline_tools_build: text_of(&found, "SDK_CMDLINE_TOOLS_BUILD")?,
        cmdline_tools_mb: number(&found, "SDK_CMDLINE_TOOLS_MB")?,
        cmdline_tools_sha256_linux: sha256_of(&found, "SDK_CMDLINE_TOOLS_SHA256_LINUX")?,
        cmdline_tools_sha256_mac_x86_64: sha256_of(&found, "SDK_CMDLINE_TOOLS_SHA256_MAC_X86_64")?,
        cmdline_tools_sha256_mac_arm64: sha256_of(&found, "SDK_CMDLINE_TOOLS_SHA256_MAC_ARM64")?,
        jdk_min: number(&found, "JDK_MIN")?,
    })
}

fn parse(text: &str) -> core::result::Result<PlayFloors, String> {
    let found = lines(text)?;
    let number = |key: &str| number(&found, key);
    let (line, from) = get(&found, "PLAY_16KB_FROM")?;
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
