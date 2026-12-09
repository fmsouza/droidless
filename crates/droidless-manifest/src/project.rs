//! `<project>/droidless.yml`: the project's own settings. Every key is optional.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use droidless_core::{Error, Result, Stage, fs, looks_secret_name, parse_yaml, quoted};
use serde::{Deserialize, Deserializer};

pub const PROJECT_FILE: &str = "droidless.yml";

/// The greatest `versionCode` Google Play allows (source:
/// <https://developer.android.com/studio/publish/versioning>).
pub const MAX_VERSION_CODE: u32 = 2_100_000_000;

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ProjectFile {
    pub package: Option<String>,
    pub developer: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<ProjectType>,
    pub version: Option<String>,
    pub build: Option<BuildNumber>,
    pub gradle: Option<GradleSection>,
    pub jdk: Option<u32>,
    pub image: Option<String>,
    pub signing: Option<SigningSection>,
    pub release: Option<ReleaseSection>,
    pub checks: Option<ChecksSection>,
    pub testing: Option<TestingSection>,
    /// The app's directory: an overlay's key only (refused in `droidless.yml`).
    pub source: Option<String>,
    /// The project inside `source`, `.` when left out: an overlay's key only.
    pub dir: Option<String>,
    /// Plain variables given to every prepare and build tool; never a secret.
    pub env: Option<BTreeMap<String, String>>,
    pub prepare: Option<PrepareSection>,
    pub cargo: Option<CargoSection>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProjectType {
    Gradle,
    ReactNative,
    Tauri,
    Cargo,
}

impl ProjectType {
    /// The type as `droidless.yml` writes it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Gradle => "gradle",
            Self::ReactNative => "react-native",
            Self::Tauri => "tauri",
            Self::Cargo => "cargo",
        }
    }
}

/// The `versionCode` a build gets: `next`, `dated` or an integer from 1 to `MAX_VERSION_CODE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildNumber {
    Next,
    Dated,
    Code(u32),
}

impl<'de> Deserialize<'de> for BuildNumber {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        deserializer.deserialize_any(BuildVisitor)
    }
}

/// Reads `build:`: the words `next` and `dated`, or an integer, quoted or not, in the range Play
/// allows. Anything else is refused with `expecting`'s words.
struct BuildVisitor;

impl BuildVisitor {
    fn code<E: serde::de::Error>(
        self,
        value: Option<u32>,
        shown: serde::de::Unexpected<'_>,
    ) -> std::result::Result<BuildNumber, E> {
        match value {
            Some(code) if (1..=MAX_VERSION_CODE).contains(&code) => Ok(BuildNumber::Code(code)),
            _ => Err(E::invalid_value(shown, &self)),
        }
    }
}

impl serde::de::Visitor<'_> for BuildVisitor {
    type Value = BuildNumber;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("next, dated or an integer from 1 to 2100000000")
    }

    fn visit_u64<E: serde::de::Error>(self, value: u64) -> std::result::Result<BuildNumber, E> {
        self.code(
            u32::try_from(value).ok(),
            serde::de::Unexpected::Unsigned(value),
        )
    }

    fn visit_i64<E: serde::de::Error>(self, value: i64) -> std::result::Result<BuildNumber, E> {
        self.code(
            u32::try_from(value).ok(),
            serde::de::Unexpected::Signed(value),
        )
    }

    fn visit_str<E: serde::de::Error>(self, value: &str) -> std::result::Result<BuildNumber, E> {
        match value {
            "next" => Ok(BuildNumber::Next),
            "dated" => Ok(BuildNumber::Dated),
            digits if !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()) => {
                self.code(digits.parse().ok(), serde::de::Unexpected::Str(value))
            }
            _ => Err(E::invalid_value(serde::de::Unexpected::Str(value), &self)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GradleSection {
    /// The Gradle project's directory, relative to the project; each type has its default.
    pub dir: Option<String>,
    pub module: Option<String>,
    pub variant: Option<String>,
}

/// `prepare:`: shell commands run with `sh -c` in the project before the build.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrepareSection {
    pub run: Vec<String>,
}

/// `cargo:`: how a pure-Rust app becomes an Android app.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CargoSection {
    pub package: Option<String>,
    pub abis: Option<Vec<String>>,
    pub min_sdk: Option<u32>,
    pub label: Option<String>,
    pub permissions: Option<Vec<String>>,
    pub res: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SigningSection {
    pub upload_key: Option<String>,
    pub alias: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ReleaseSection {
    pub track: Option<String>,
    pub status: Option<ReleaseStatus>,
    pub user_fraction: Option<f64>,
}

/// `checks:` of `droidless.yml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ChecksSection {
    /// A bundle check that would only warn fails instead.
    pub strict: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReleaseStatus {
    Draft,
    InProgress,
    Halted,
    Completed,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TestingSection {
    pub internal: Option<TesterSet>,
    pub closed: Option<Vec<ClosedTrack>>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TesterSet {
    pub testers: Option<Vec<String>>,
    pub groups: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ClosedTrack {
    pub track: String,
    pub groups: Option<Vec<String>>,
}

/// The ABIs `cargo.abis` may name: the ones cargo-ndk builds for.
const CARGO_ABIS: [&str; 4] = ["arm64-v8a", "armeabi-v7a", "x86_64", "x86"];

/// The lowest `cargo.minSdk`: the NDK builds for API 21 or later.
const CARGO_MIN_SDK_FLOOR: u32 = 21;

/// The variables droidless sets for the tools it runs, which `env:` may not name. Any
/// `DROIDLESS_*` is refused as well.
const RESERVED_ENV: [&str; 13] = [
    "ANDROID_HOME",
    "ANDROID_SDK_ROOT",
    "ANDROID_NDK_HOME",
    "NDK_HOME",
    "JAVA_HOME",
    "GRADLE_USER_HOME",
    "PATH",
    "HOME",
    "CI",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "COREPACK_HOME",
    "npm_config_cache",
];

/// The project's `droidless.yml`, or `None` when it has none.
pub fn load_project(project: &Path) -> Result<Option<ProjectFile>> {
    let Some(bytes) = fs::read_optional(&project.join(PROJECT_FILE))? else {
        return Ok(None);
    };
    let text = String::from_utf8(bytes).map_err(|_| not_utf8(PROJECT_FILE))?;
    let file: ProjectFile = parse_yaml(&text, PROJECT_FILE, crate::FIX)?;
    if file.source.is_some() || file.dir.is_some() {
        return Err(
            Error::new(Stage::Config, "source and dir belong to an overlay")
                .with_fix("remove them from droidless.yml, or pass the file with --config"),
        );
    }
    check_project(&file, PROJECT_FILE)?;
    Ok(Some(file))
}

/// The checks `droidless.yml` and an overlay share: `env:`, `gradle.dir`, and a cargo project's
/// keys. `shown` names the file in a refusal.
pub(crate) fn check_project(file: &ProjectFile, shown: &str) -> Result<()> {
    if let Some(env) = &file.env {
        for name in env.keys() {
            check_env_name(name, shown)?;
        }
    }
    if let Some(dir) = file
        .gradle
        .as_ref()
        .and_then(|gradle| gradle.dir.as_deref())
    {
        relative_dir(dir, "gradle.dir", shown)?;
    }
    if file.kind == Some(ProjectType::Cargo) && file.gradle.is_some() {
        return Err(Error::new(
            Stage::Config,
            format!("gradle in {shown} does not apply to a cargo project"),
        )
        .with_fix("remove it"));
    }
    if let Some(cargo) = &file.cargo {
        check_cargo(cargo, shown)?;
    }
    Ok(())
}

/// Refuses a name that is not a variable's, one droidless sets itself, and one that looks like a
/// secret. The value is never shown.
fn check_env_name(name: &str, shown: &str) -> Result<()> {
    let valid = name
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !valid {
        return Err(Error::new(
            Stage::Config,
            format!(
                "env in {shown} names {}, which is not a variable name",
                quoted(name, 64)
            ),
        )
        .with_fix("use letters, digits and _, not starting with a digit"));
    }
    // Compared without case: Windows reads `Path` as `PATH`.
    let reserved = RESERVED_ENV
        .iter()
        .any(|reserved| reserved.eq_ignore_ascii_case(name))
        || name
            .get(..10)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("DROIDLESS_"));
    if reserved {
        return Err(Error::new(
            Stage::Config,
            format!("env in {shown} names {name}, which droidless sets itself"),
        )
        .with_fix("remove it"));
    }
    if looks_secret_name(name) {
        return Err(Error::new(
            Stage::Config,
            format!(
                "env in {shown} names {name}, which looks like a secret; droidless gives a build \
                 no secret"
            ),
        )
        .with_fix("remove it"));
    }
    Ok(())
}

fn check_cargo(cargo: &CargoSection, shown: &str) -> Result<()> {
    for abi in cargo.abis.iter().flatten() {
        if !CARGO_ABIS.contains(&abi.as_str()) {
            return Err(Error::new(
                Stage::Config,
                format!(
                    "cargo.abis in {shown} names {}, which droidless does not build",
                    quoted(abi, 64)
                ),
            )
            .with_fix("use arm64-v8a, armeabi-v7a, x86_64 or x86"));
        }
    }
    if let Some(min_sdk) = cargo.min_sdk.filter(|min| *min < CARGO_MIN_SDK_FLOOR) {
        return Err(Error::new(
            Stage::Config,
            format!(
                "cargo.minSdk in {shown} is {min_sdk}; the NDK builds for \
                 {CARGO_MIN_SDK_FLOOR} or later"
            ),
        )
        .with_fix("raise it"));
    }
    // Its files are copied into the shell (D11): never from outside the project.
    if let Some(res) = cargo.res.as_deref() {
        relative_dir(res, "cargo.res", shown)?;
    }
    Ok(())
}

/// `value`, the path `key` of `file` names, when it is relative and stays inside the project: no
/// root, no drive prefix (so `C:x` and `\x` on Windows), no `..` and not empty.
pub fn relative_dir(value: &str, key: &str, file: &str) -> Result<PathBuf> {
    let path = PathBuf::from(value);
    let inside = path.components().next().is_some()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
    if !inside {
        return Err(Error::new(
            Stage::Config,
            format!("{key} in {file} must be a relative path inside the project"),
        )
        .with_fix(format!("fix {key}")));
    }
    Ok(path)
}

pub(crate) fn not_utf8(shown: &str) -> Error {
    Error::new(Stage::Config, format!("{shown} is not UTF-8")).with_fix("save it as UTF-8")
}

#[cfg(test)]
#[path = "project_test.rs"]
mod tests;
