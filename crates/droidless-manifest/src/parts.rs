//! The parts of an app's listing a store command works on.

use std::collections::BTreeSet;

use droidless_core::{Error, Result, Stage};
use serde::Serialize;

use crate::app::AppFile;

/// A part the Play Developer API manages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Part {
    Text,
    Media,
    Details,
    DataSafety,
}

/// A part only the Play Console holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WebPart {
    Settings,
    Availability,
    Pricing,
    Declarations,
    CustomListings,
}

impl Part {
    pub const ALL: [Self; 4] = [Self::Text, Self::Media, Self::Details, Self::DataSafety];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Media => "media",
            Self::Details => "details",
            Self::DataSafety => "data-safety",
        }
    }
}

impl WebPart {
    pub const ALL: [Self; 5] = [
        Self::Settings,
        Self::Availability,
        Self::Pricing,
        Self::Declarations,
        Self::CustomListings,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Settings => "settings",
            Self::Availability => "availability",
            Self::Pricing => "pricing",
            Self::Declarations => "declarations",
            Self::CustomListings => "custom-listings",
        }
    }

    /// Where the Play Console shows this part.
    #[must_use]
    pub const fn console(self) -> &'static str {
        match self {
            Self::Settings => {
                "Play Console › Grow users › Store presence › Store settings, and Publishing overview"
            }
            Self::Availability => {
                "Play Console › Test and release › Production › Countries / regions"
            }
            Self::Pricing => "Play Console › Monetize with Play › App pricing",
            Self::Declarations => "Play Console › Policy and programs › App content",
            Self::CustomListings => {
                "Play Console › Grow users › Store presence › Custom store listings"
            }
        }
    }
}

const NAMES: &str = "text, media, details, data-safety, settings, availability, pricing, declarations or custom-listings";

/// The parts a command works on: all of them, or the ones `--only` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parts {
    api: BTreeSet<Part>,
    web: BTreeSet<WebPart>,
    asked: bool,
}

impl Parts {
    #[must_use]
    pub fn all() -> Self {
        Self {
            api: Part::ALL.into_iter().collect(),
            web: WebPart::ALL.into_iter().collect(),
            asked: false,
        }
    }

    /// The parts `names` give; no name is every part.
    pub fn only(names: &[String]) -> Result<Self> {
        if names.is_empty() {
            return Ok(Self::all());
        }
        let mut parts = Self {
            api: BTreeSet::new(),
            web: BTreeSet::new(),
            asked: true,
        };
        for name in names {
            if let Some(part) = Part::ALL.into_iter().find(|part| part.as_str() == name) {
                parts.api.insert(part);
            } else if let Some(part) = WebPart::ALL.into_iter().find(|part| part.as_str() == name) {
                parts.web.insert(part);
            } else {
                let what = if matches!(name.as_str(), "products" | "subscriptions") {
                    "is not managed yet"
                } else {
                    "is not a part"
                };
                return Err(Error::new(Stage::Usage, format!("{name} {what}"))
                    .with_fix(format!("use {NAMES}")));
            }
        }
        Ok(parts)
    }

    #[must_use]
    pub fn has(&self, part: Part) -> bool {
        self.api.contains(&part)
    }

    /// Whether text, media or details is among them: the parts that go in one edit.
    #[must_use]
    pub fn edit(&self) -> bool {
        [Part::Text, Part::Media, Part::Details]
            .into_iter()
            .any(|part| self.has(part))
    }

    /// The web parts to work on: the asked ones, or, when none were named, each whose keys
    /// `app` holds.
    #[must_use]
    pub fn web(&self, app: Option<&AppFile>) -> Vec<WebPart> {
        if self.asked {
            return self.web.iter().copied().collect();
        }
        let Some(app) = app else {
            return Vec::new();
        };
        let settings = app.kind.is_some()
            || app.category.is_some()
            || app.tags.is_some()
            || app.managed_publishing.is_some();
        // Custom listings have no key yet.
        [
            (WebPart::Settings, settings),
            (WebPart::Availability, app.availability.is_some()),
            (WebPart::Pricing, app.pricing.is_some()),
            (WebPart::Declarations, app.declarations.is_some()),
        ]
        .into_iter()
        .filter_map(|(part, held)| held.then_some(part))
        .collect()
    }
}

#[cfg(test)]
#[path = "parts_test.rs"]
mod tests;
