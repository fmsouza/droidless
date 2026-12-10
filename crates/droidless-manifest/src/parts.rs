//! The parts of an app's listing a store command works on.

use std::collections::BTreeSet;
use std::path::Path;

use droidless_core::{Error, Result, Stage, fs};
use serde::Serialize;

use crate::app::AppFile;
use crate::catalog::{PRODUCTS_DIR, SUBSCRIPTIONS_DIR};
use crate::tree::PlayDir;

/// A part the Play Developer API manages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Part {
    Text,
    Media,
    Details,
    DataSafety,
    Products,
    Subscriptions,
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
    pub const ALL: [Self; 6] = [
        Self::Text,
        Self::Media,
        Self::Details,
        Self::DataSafety,
        Self::Products,
        Self::Subscriptions,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Media => "media",
            Self::Details => "details",
            Self::DataSafety => "data-safety",
            Self::Products => PRODUCTS_DIR,
            Self::Subscriptions => SUBSCRIPTIONS_DIR,
        }
    }

    /// Whether this is a catalog part: a directory of files, read only when asked for or held.
    #[must_use]
    pub const fn is_catalog(self) -> bool {
        matches!(self, Self::Products | Self::Subscriptions)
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

const NAMES: &str = "text, media, details, data-safety, products, subscriptions, settings, availability, pricing, declarations or custom-listings";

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

    /// The parts of the listing: every part but the catalog ones.
    #[must_use]
    pub fn listing() -> Self {
        let mut parts = Self::all();
        parts.api.retain(|part| !part.is_catalog());
        parts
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
                return Err(Error::new(Stage::Usage, format!("{name} is not a part"))
                    .with_fix(format!("use {NAMES}")));
            }
        }
        Ok(parts)
    }

    #[must_use]
    pub fn has(&self, part: Part) -> bool {
        self.api.contains(&part)
    }

    /// Whether a command reads, plans and pulls `part` of `local`. A part that is not a catalog
    /// part is read when it is among them. A catalog part is read when it is among them and was
    /// named, or `play/` already holds its directory: `play/products/` or `play/subscriptions/`.
    /// A catalog part whose files `local` did not read (it came from `load`, or from `load_for`
    /// with other parts) is never read: its empty list is not an empty catalog.
    #[must_use]
    pub fn reads(&self, part: Part, local: &PlayDir) -> bool {
        if part.is_catalog() && !local.catalog_read.contains(&part) {
            return false;
        }
        self.reads_at(part, &local.root)
            || (self.has(part)
                && match part {
                    Part::Products => !local.products.is_empty(),
                    Part::Subscriptions => !local.subscriptions.is_empty(),
                    _ => false,
                })
    }

    /// As [`Parts::reads`], before `root` (the `play/` directory) is read.
    pub(crate) fn reads_at(&self, part: Part, root: &Path) -> bool {
        self.has(part)
            && (!part.is_catalog() || self.asked || fs::is_dir(&root.join(part.as_str())))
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

    /// The web parts to work on when a session that reads `session` is held: as [`Parts::web`],
    /// and, when no part was named, each of `session` whose keys `app` does not hold.
    #[must_use]
    pub fn web_with(&self, app: Option<&AppFile>, session: &[WebPart]) -> Vec<WebPart> {
        let mut parts = self.web(app);
        if !self.asked {
            for part in session {
                if self.web.contains(part) && !parts.contains(part) {
                    parts.push(*part);
                }
            }
        }
        parts
    }
}

#[cfg(test)]
#[path = "parts_test.rs"]
mod tests;
