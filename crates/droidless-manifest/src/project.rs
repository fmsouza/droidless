//! `<project>/droidless.yml`: the project's own settings. Every key is optional.

use std::path::Path;

use droidless_core::{Error, Result, Stage, fs, parse_yaml};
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
    pub testing: Option<TestingSection>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProjectType {
    Gradle,
    ReactNative,
    Tauri,
    Cargo,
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
    pub module: Option<String>,
    pub variant: Option<String>,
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

/// The project's `droidless.yml`, or `None` when it has none.
pub fn load_project(project: &Path) -> Result<Option<ProjectFile>> {
    let Some(bytes) = fs::read_optional(&project.join(PROJECT_FILE))? else {
        return Ok(None);
    };
    let text = String::from_utf8(bytes).map_err(|_| not_utf8(PROJECT_FILE))?;
    parse_yaml(&text, PROJECT_FILE, crate::FIX).map(Some)
}

pub(crate) fn not_utf8(shown: &str) -> Error {
    Error::new(Stage::Config, format!("{shown} is not UTF-8")).with_fix("save it as UTF-8")
}

#[cfg(test)]
#[path = "project_test.rs"]
mod tests;
