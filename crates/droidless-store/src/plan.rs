//! What a push would change, as data.

use droidless_manifest::{ImageFile, ImageKind, Part};
use droidless_play::types::{AppDetails, Listing};
use serde::Serialize;

use crate::catalog::CatalogStep;
use crate::web_parts::{ByHand, WebChange};

/// What a change does to its subject.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Create,
    Update,
    Delete,
}

/// One field that differs, `None` for "not there".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldChange {
    pub name: String,
    pub from: Option<String>,
    pub to: Option<String>,
}

/// A change to one subject of one part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StoreChange {
    pub action: Action,
    pub part: Part,
    pub subject: String,
    pub fields: Vec<FieldChange>,
}

/// Something Play holds that the local files lack, and a push without `--prune` keeps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RemoteOnly {
    pub part: Part,
    pub subject: String,
}

/// A part the plan could not compare.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NotChecked {
    pub part: String,
    pub reason: String,
    pub console: String,
}

/// A change to Play, as the plan and its steps.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorePlan {
    pub package_name: String,
    pub changes: Vec<StoreChange>,
    pub remote_only: Vec<RemoteOnly>,
    pub not_checked: Vec<NotChecked>,
    /// What the user should know before the plan is sent (D1).
    pub notes: Vec<String>,
    /// The changes a Play Console session writes, after the API's (D4).
    pub web_changes: Vec<WebChange>,
    /// The values `play/app.yml` declares that droidless does not write: a person sets them in
    /// the Play Console.
    pub by_hand: Vec<ByHand>,
    #[serde(skip)]
    pub(crate) steps: Vec<Step>,
}

impl StorePlan {
    /// A plan with nothing in it.
    #[must_use]
    pub fn new(package_name: &str) -> Self {
        Self {
            package_name: package_name.to_string(),
            changes: Vec::new(),
            remote_only: Vec::new(),
            not_checked: Vec::new(),
            notes: Vec::new(),
            web_changes: Vec::new(),
            by_hand: Vec::new(),
            steps: Vec::new(),
        }
    }

    /// Whether the plan holds no change to send: none to Play and none to the Play Console.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty() && self.web_changes.is_empty()
    }

    /// What a push drops from Play: deleted subjects, and each media position Play has and the
    /// local group lacks (D9). A deleted media group holds one field per position it drops.
    #[must_use]
    pub fn deletions(&self) -> usize {
        self.changes
            .iter()
            .map(|change| match change.action {
                // A dropped media position is a field with no `to`, whether the group shrinks or
                // goes whole.
                Action::Create | Action::Update | Action::Delete if change.part == Part::Media => {
                    change
                        .fields
                        .iter()
                        .filter(|field| field.to.is_none())
                        .count()
                }
                Action::Delete => 1,
                Action::Create | Action::Update => 0,
            })
            .sum()
    }

    /// What a push stops new buyers from buying: each base plan, offer or purchase option whose
    /// `state` goes to `INACTIVE` (D8).
    #[must_use]
    pub fn deactivations(&self) -> usize {
        self.changes
            .iter()
            .filter(|change| change.part.is_catalog())
            .flat_map(|change| &change.fields)
            .filter(|field| is_state(&field.name) && field.to.as_deref() == Some("INACTIVE"))
            .count()
    }

    /// The changes made inside an edit: text, media and details.
    #[must_use]
    pub fn in_edit(&self) -> usize {
        self.changes
            .iter()
            .filter(|change| matches!(change.part, Part::Text | Part::Media | Part::Details))
            .count()
    }
}

/// Whether a catalog field is an item's `state`: its own, or a base plan's or purchase option's.
fn is_state(name: &str) -> bool {
    name == "state" || name.ends_with(".state")
}

/// One request a push sends, in the order of D20.
#[derive(Debug, Clone)]
pub(crate) enum Step {
    PutListing {
        locale: String,
        body: Listing,
    },
    PatchDetails {
        body: AppDetails,
    },
    ReplaceImages {
        locale: String,
        kind: ImageKind,
        files: Vec<ImageFile>,
        clear: bool,
    },
    DeleteListing {
        locale: String,
    },
    DeleteImages {
        locale: String,
        kind: ImageKind,
    },
    SendDataSafety,
    /// A request outside the edit, after the data safety form (D7).
    Catalog(CatalogStep),
}

#[cfg(test)]
#[path = "plan_test.rs"]
mod tests;
