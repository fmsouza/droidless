use std::path::{Path, PathBuf};

use droidless_core::{Error, Os, Result, Stage, fs};

use crate::Places;

/// The directories any one of which makes a directory an Android SDK.
const MARKERS: [&str; 4] = [
    "platforms",
    "build-tools",
    "cmdline-tools",
    "platform-tools",
];

/// Where an SDK was named, in the order the search looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SdkSource {
    Flag,
    DroidlessEnv,
    UserConfig,
    AndroidHome,
    AndroidSdkRoot,
    LocalProperties,
    DroidlessData,
    AndroidStudio,
}

impl SdkSource {
    /// How a message names the place: what the user would change to fix it.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Flag => "--sdk",
            Self::DroidlessEnv => "DROIDLESS_ANDROID_SDK",
            Self::UserConfig => "sdk.path in the user config",
            Self::AndroidHome => "ANDROID_HOME",
            Self::AndroidSdkRoot => "ANDROID_SDK_ROOT",
            Self::LocalProperties => "sdk.dir in local.properties",
            Self::DroidlessData => "droidless's data directory",
            Self::AndroidStudio => "Android Studio's directory",
        }
    }
}

/// The SDK a build uses and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sdk {
    pub path: PathBuf,
    pub source: SdkSource,
}

/// Finds the SDK in the order of D7: the flag, `DROIDLESS_ANDROID_SDK`, `sdk.path`,
/// `ANDROID_HOME`, `ANDROID_SDK_ROOT`, the project's `local.properties`, droidless's own
/// `<data>/sdk`, then Android Studio's place. A place among the first six that is not an SDK is an
/// error; the last two are skipped unless they are one. `Ok(None)` when no place names one.
///
/// # Errors
///
/// Fails in the `sdk` stage when an explicit place is not an SDK, or `local.properties` cannot be
/// read.
pub fn find_sdk(places: &Places<'_>, flag: Option<&Path>) -> Result<Option<Sdk>> {
    let env = places.env;
    let named = |name: &str| env.get(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let explicit = [
        (SdkSource::Flag, flag.map(Path::to_path_buf)),
        (SdkSource::DroidlessEnv, named("DROIDLESS_ANDROID_SDK")),
        (SdkSource::UserConfig, places.config.sdk_path.clone()),
        (SdkSource::AndroidHome, named("ANDROID_HOME")),
        (SdkSource::AndroidSdkRoot, named("ANDROID_SDK_ROOT")),
    ];
    for (source, path) in explicit {
        if let Some(path) = path {
            return chosen(path, source).map(Some);
        }
    }
    if let Some(path) = places
        .project
        .map(local_properties_sdk)
        .transpose()?
        .flatten()
    {
        return chosen(path, SdkSource::LocalProperties).map(Some);
    }
    let defaults = [
        (SdkSource::DroidlessData, Some(places.dirs.data.join("sdk"))),
        (SdkSource::AndroidStudio, studio_place(places)),
    ];
    for (source, path) in defaults {
        if let Some(path) = path.filter(|path| is_sdk(path)) {
            return Ok(Some(Sdk { path, source }));
        }
    }
    Ok(None)
}

/// As [`find_sdk`], and a missing SDK is an error too.
///
/// # Errors
///
/// Fails in the `sdk` stage as `find_sdk` does, and when no place names an SDK.
pub fn require_sdk(places: &Places<'_>, flag: Option<&Path>) -> Result<Sdk> {
    find_sdk(places, flag)?.ok_or_else(|| {
        Error::new(Stage::Sdk, "no Android SDK found")
            .with_fix("run droidless setup --download, or droidless setup --sdk <path>")
    })
}

/// The SDK `sdk.dir` names in `<project>/local.properties`, read as a Java properties file: the
/// last `sdk.dir` wins, and `\:`, `\\` and the other escapes are undone. `None` when there is no
/// file, no key or an empty value.
///
/// # Errors
///
/// Fails when the file exists and cannot be read.
pub fn local_properties_sdk(project: &Path) -> Result<Option<PathBuf>> {
    let Some(bytes) = fs::read_optional(&project.join("local.properties"))? else {
        return Ok(None);
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut found = None;
    for (key, value) in properties(&text) {
        if key == "sdk.dir" {
            found = Some(value);
        }
    }
    Ok(found.filter(|v| !v.is_empty()).map(PathBuf::from))
}

/// Stops a build whose `local.properties` names another SDK than the chosen one (D8): paths are
/// compared after resolving symlinks.
///
/// # Errors
///
/// Fails in the `sdk` stage when the two differ.
pub fn check_local_properties(project: &Path, sdk: &Sdk) -> Result<()> {
    let Some(named) = local_properties_sdk(project)? else {
        return Ok(());
    };
    if resolved(&named) == resolved(&sdk.path) {
        return Ok(());
    }
    Err(Error::new(
        Stage::Sdk,
        format!(
            "local.properties names the SDK {}, droidless chose {} (from {})",
            named.display(),
            sdk.path.display(),
            sdk.source.label()
        ),
    )
    .with_fix(format!(
        "remove sdk.dir from local.properties, or pass --sdk {}",
        named.display()
    )))
}

/// A path with its symlinks resolved; as written when it does not exist, so it differs from every
/// SDK that does.
fn resolved(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn chosen(path: PathBuf, source: SdkSource) -> Result<Sdk> {
    if is_sdk(&path) {
        return Ok(Sdk { path, source });
    }
    Err(Error::new(
        Stage::Sdk,
        format!(
            "{} (from {}) is not an Android SDK",
            path.display(),
            source.label()
        ),
    )
    .with_fix(format!(
        "fix {}, or run droidless setup --download --sdk {}",
        source.label(),
        path.display()
    )))
}

fn is_sdk(path: &Path) -> bool {
    MARKERS.iter().any(|marker| fs::is_dir(&path.join(marker)))
}

/// Android Studio's own place, per
/// <https://developer.android.com/tools/variables>.
fn studio_place(places: &Places<'_>) -> Option<PathBuf> {
    let env = places.env;
    let (variable, tail) = match places.platform.os {
        Os::Macos => ("HOME", "Library/Android/sdk"),
        Os::Linux => ("HOME", "Android/Sdk"),
        Os::Windows => ("LOCALAPPDATA", "Android\\Sdk"),
    };
    let base = env.get(variable).filter(|v| !v.is_empty())?;
    let separator = if places.platform.os == Os::Windows {
        '\\'
    } else {
        '/'
    };
    Some(PathBuf::from(format!("{base}{separator}{tail}")))
}

/// The key and value of each entry of a Java properties file.
fn properties(text: &str) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    let mut lines = text.lines();
    while let Some(first) = lines.next() {
        let mut line = first.trim_start_matches([' ', '\t', '\x0c']).to_owned();
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        while ends_with_continuation(&line) {
            line.pop();
            let Some(next) = lines.next() else { break };
            line.push_str(next.trim_start_matches([' ', '\t', '\x0c']));
        }
        entries.push(split_entry(&line));
    }
    entries
}

/// Whether an odd number of backslashes ends the line.
fn ends_with_continuation(line: &str) -> bool {
    line.chars().rev().take_while(|c| *c == '\\').count() % 2 == 1
}

/// Splits at the first unescaped `=`, `:` or whitespace, then undoes the escapes of each half.
fn split_entry(line: &str) -> (String, String) {
    const BLANK: [char; 3] = [' ', '\t', '\x0c'];
    let mut escaped = false;
    let mut end = line.len();
    for (at, c) in line.char_indices() {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if matches!(c, '=' | ':') || BLANK.contains(&c) {
            end = at;
            break;
        }
    }
    let key = line.get(..end).unwrap_or(line);
    let rest = line.get(end..).unwrap_or("").trim_start_matches(BLANK);
    let rest = rest
        .strip_prefix(['=', ':'])
        .unwrap_or(rest)
        .trim_start_matches(BLANK);
    (unescape(key), unescape(rest))
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('f') => out.push('\x0c'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                match u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    Some(decoded) => out.push(decoded),
                    None => {
                        out.push('u');
                        out.push_str(&hex);
                    }
                }
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

#[cfg(test)]
#[path = "sdk_test.rs"]
mod tests;
