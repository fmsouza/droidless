//! `play/app.yml`: the app's own settings, and the keys only the Play Console holds.

use std::collections::BTreeMap;
use std::path::Path;

use droidless_core::{Error, Result, Stage, fs, parse_yaml};
use serde::{Deserialize, Serialize};

use crate::project::{ProjectFile, not_utf8};

pub const APP_FILE: &str = "app.yml";

/// How `play/app.yml` is named in a message.
const SHOWN: &str = "play/app.yml";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AppFile {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact: Option<Contact>,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pricing: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub availability: Option<Availability>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub managed_publishing: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub declarations: Option<BTreeMap<String, serde_json::Value>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Contact {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub website: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Availability {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub countries: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rest_of_world: Option<bool>,
}

impl AppFile {
    /// Reads the file's text. A refusal is a config error that starts with `shown`.
    pub fn parse(text: &str, shown: &str) -> Result<Self> {
        parse_yaml(text, shown, crate::FIX)
    }

    /// The file as YAML; a key that is not set is left out.
    pub fn to_yaml(&self) -> Result<String> {
        serde_saphyr::to_string(self).map_err(|e| {
            Error::new(Stage::Config, format!("{SHOWN} cannot be written: {e}"))
                .with_fix("report this as a bug")
        })
    }
}

/// `app.yml` in `play_dir`, or `None` when it has none.
pub fn load_app(play_dir: &Path) -> Result<Option<AppFile>> {
    let Some(bytes) = fs::read_optional(&play_dir.join(APP_FILE))? else {
        return Ok(None);
    };
    let text = String::from_utf8(bytes).map_err(|_| not_utf8(SHOWN))?;
    AppFile::parse(&text, SHOWN).map(Some)
}

/// The two files' packages when both name one and they differ: `(project's, app's)`.
#[must_use]
pub fn package_conflict(
    project: Option<&ProjectFile>,
    app: Option<&AppFile>,
) -> Option<(String, String)> {
    let from_project = project?.package.as_deref()?;
    let from_app = app?.package.as_deref()?;
    (from_project != from_app).then(|| (from_project.to_string(), from_app.to_string()))
}

#[cfg(test)]
#[path = "app_test.rs"]
mod tests;
