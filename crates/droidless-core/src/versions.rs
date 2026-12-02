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
    /// The CMake version as `sdkmanager` names it (`cmake;<version>`): a React Native project's
    /// (M8 D7).
    pub cmake: String,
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

/// The Gradle and Android Gradle plugin of the shell droidless generates for a `cargo` project
/// (M8 D11): the same as `samples/hello-gradle`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellPins {
    /// The Gradle version of the wrapper's distribution.
    pub gradle: String,
    /// The SHA-256 of that distribution, which the wrapper checks.
    pub gradle_sha256: String,
    /// The Android Gradle plugin's version.
    pub agp: String,
}

/// The shell's pins, parsed once.
///
/// # Errors
///
/// Fails in the `run` stage when `versions.env` cannot be read; a test proves it can, so this
/// is a bug in droidless.
pub fn shell_pins() -> Result<ShellPins> {
    static PINS: OnceLock<core::result::Result<ShellPins, String>> = OnceLock::new();
    PINS.get_or_init(|| parse_shell(TEXT))
        .clone()
        .map_err(|reason| unreadable(&reason))
}

fn parse_shell(text: &str) -> core::result::Result<ShellPins, String> {
    let found = lines(text)?;
    Ok(ShellPins {
        gradle: text_of(&found, "SHELL_GRADLE")?,
        gradle_sha256: sha256_of(&found, "SHELL_GRADLE_SHA256")?,
        agp: text_of(&found, "SHELL_AGP")?,
    })
}

/// The tools of the kit images droidless builds on its build image (M8 D14): Node.js for a
/// `react-native` or `tauri` project, Rust and cargo-ndk for a `tauri` or `cargo` one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolPins {
    /// Node.js's version, whose `linux-x64` tarball the node kit unpacks.
    pub node: String,
    /// The SHA-256 of that tarball.
    pub node_sha256_linux_x64: String,
    /// rustup's version, whose `x86_64-unknown-linux-gnu` `rustup-init` the rust kit runs.
    pub rustup: String,
    /// The SHA-256 of that `rustup-init`.
    pub rustup_init_sha256_linux_x64: String,
    /// The rust kit's default toolchain: the workspace's own.
    pub rust: String,
    /// The cargo-ndk the rust kit installs with `cargo install --locked`.
    pub cargo_ndk: String,
}

/// The kits' pins, parsed once.
///
/// # Errors
///
/// Fails in the `run` stage when `versions.env` cannot be read; a test proves it can, so this
/// is a bug in droidless.
pub fn tool_pins() -> Result<ToolPins> {
    static PINS: OnceLock<core::result::Result<ToolPins, String>> = OnceLock::new();
    PINS.get_or_init(|| parse_tools(TEXT))
        .clone()
        .map_err(|reason| unreadable(&reason))
}

fn parse_tools(text: &str) -> core::result::Result<ToolPins, String> {
    let found = lines(text)?;
    Ok(ToolPins {
        node: text_of(&found, "NODE_VERSION")?,
        node_sha256_linux_x64: sha256_of(&found, "NODE_SHA256_LINUX_X64")?,
        rustup: text_of(&found, "RUSTUP_VERSION")?,
        rustup_init_sha256_linux_x64: sha256_of(&found, "RUSTUP_INIT_SHA256_LINUX_X64")?,
        rust: text_of(&found, "IMAGE_RUST")?,
        cargo_ndk: text_of(&found, "CARGO_NDK_VERSION")?,
    })
}

/// The JDK of droidless's build image when `droidless.yml` names none (D1).
pub const IMAGE_JDK_DEFAULT: u32 = 17;

/// The bases droidless's build image is made from, each pinned by digest (D1).
#[derive(Debug, Clone, PartialEq, Eq)]
struct ImageBases {
    jdk17: String,
    jdk21: String,
}

/// The base of droidless's build image for `major`, the `jdk:` of `droidless.yml`; absent means
/// [`IMAGE_JDK_DEFAULT`]. An `eclipse-temurin` image pinned by the digest of its `linux/amd64`
/// manifest.
///
/// # Errors
///
/// Fails in the `config` stage when `major` is neither 17 nor 21, and in the `run` stage when
/// `versions.env` cannot be read, which a test proves it can.
pub fn image_base(major: Option<u32>) -> Result<String> {
    static BASES: OnceLock<core::result::Result<ImageBases, String>> = OnceLock::new();
    let bases = BASES
        .get_or_init(|| parse_images(TEXT))
        .clone()
        .map_err(|reason| unreadable(&reason))?;
    match major.unwrap_or(IMAGE_JDK_DEFAULT) {
        17 => Ok(bases.jdk17),
        21 => Ok(bases.jdk21),
        other => Err(Error::new(
            Stage::Config,
            format!("jdk: {other} has no droidless image"),
        )
        .with_fix("use 17 or 21, or name your own image:")),
    }
}

/// An image reference that ends in `@sha256:` and 64 lower-case hex digits.
fn pinned_image(found: &Found<'_>, key: &str) -> core::result::Result<String, String> {
    let value = text_of(found, key)?;
    let (line, _) = get(found, key)?;
    let pinned = value.split_once("@sha256:").is_some_and(|(name, digest)| {
        !name.is_empty()
            && digest.len() == 64
            && digest
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    });
    if !pinned {
        return Err(format!(
            "line {line}: {key} is not an image pinned by @sha256:<digest>"
        ));
    }
    Ok(value)
}

fn parse_images(text: &str) -> core::result::Result<ImageBases, String> {
    let found = lines(text)?;
    Ok(ImageBases {
        jdk17: pinned_image(&found, "IMAGE_BASE_17")?,
        jdk21: pinned_image(&found, "IMAGE_BASE_21")?,
    })
}

/// The keys of the file, each once.
const KEYS: [&str; 28] = [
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
    "SDK_CMAKE",
    "SDK_CMDLINE_TOOLS_BUILD",
    "SDK_CMDLINE_TOOLS_MB",
    "SDK_CMDLINE_TOOLS_SHA256_LINUX",
    "SDK_CMDLINE_TOOLS_SHA256_MAC_X86_64",
    "SDK_CMDLINE_TOOLS_SHA256_MAC_ARM64",
    "JDK_MIN",
    "IMAGE_BASE_17",
    "IMAGE_BASE_21",
    "SHELL_GRADLE",
    "SHELL_GRADLE_SHA256",
    "SHELL_AGP",
    "NODE_VERSION",
    "NODE_SHA256_LINUX_X64",
    "RUSTUP_VERSION",
    "RUSTUP_INIT_SHA256_LINUX_X64",
    "IMAGE_RUST",
    "CARGO_NDK_VERSION",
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
        cmake: text_of(&found, "SDK_CMAKE")?,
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
