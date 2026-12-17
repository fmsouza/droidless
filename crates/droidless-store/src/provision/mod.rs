//! What a project needs from Google, area by area: the model of `provision` (D26, D27).

mod apply;
mod observe;
mod plan;

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::{ByHand, StorePlan, WebStep};

pub use apply::{Applied, ApplyOptions, Failed, apply};
pub use observe::observe_play;
pub use plan::{
    app_content_checklist, app_signing_checklist, create_app_checklist, first_bundle_checklist,
    grant_app_checklist, internal_testers_checklist, invite_checklist, plan, testers_list_name,
    testers_seen, with_console,
};

/// The areas of a project's setup, in the order they are done.
pub const AREAS: [&str; 11] = [
    "cloud",
    "access",
    "upload-key",
    "app",
    "signing",
    "first-upload",
    "listing",
    "data-safety",
    "declarations",
    "testing",
    "products",
];

/// One thing a project needs in one area; `action` is `none`, `create`, `add`, `send` or `manual`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Step {
    pub area: &'static str,
    pub action: &'static str,
    pub subject: String,
    pub details: String,
    /// A step only a person can do in the Play Console.
    pub web: bool,
    /// Whether the step's state was read from Google.
    pub checked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checklist: Option<WebStep>,
}

/// Something Google holds that the project's files do not name.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Drift {
    pub area: &'static str,
    pub subject: String,
    pub details: String,
    pub fix: String,
}

/// What stops the read before the areas after it can be seen.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Blocker {
    pub area: &'static str,
    pub cause: String,
    pub fix: String,
}

/// The steps, the drift and the blockers of one project.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProvisionPlan {
    pub developer: Option<String>,
    pub steps: Vec<Step>,
    pub drift: Vec<Drift>,
    pub blockers: Vec<Blocker>,
    pub notes: Vec<String>,
}

impl ProvisionPlan {
    /// The steps `provision apply` carries out: those that create, add or send.
    #[must_use]
    pub fn to_do(&self) -> Vec<&Step> {
        self.steps
            .iter()
            .filter(|step| matches!(step.action, "create" | "add" | "send"))
            .collect()
    }
}

/// Whether the API credential gives a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredentialSeen {
    Works,
    /// Why it does not.
    Missing(String),
}

/// What data safety is like in the project: Play's form is write-only (M4 D1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataSafetySeen {
    NoFile,
    /// The lock holds the hash of the file.
    Sent,
    NotSent,
}

/// What Play holds, once an edit on the package opens.
#[derive(Debug, Clone)]
pub struct PlaySeen {
    pub bundles: usize,
    pub apks: usize,
    pub tracks: BTreeSet<String>,
    /// The tester groups of each track.
    pub groups: BTreeMap<String, Vec<String>>,
    /// `None`: the project has no `play/`.
    pub store_plan: Option<StorePlan>,
    pub data_safety: DataSafetySeen,
    /// `None`: the project has no `play/`.
    pub catalog: Option<CatalogSeen>,
}

/// The catalog files of `play/` against what Play holds, read outside the edit (D22).
#[derive(Debug, Clone)]
pub struct CatalogSeen {
    /// Each catalog file as a subject: `products/<id>` or `subscriptions/<id>`.
    pub files: Vec<String>,
    /// What a push of the files would change, never pruning.
    pub plan: StorePlan,
}

/// What a read found; `None` is "not read" because a blocker came first.
#[derive(Debug, Clone)]
pub struct Observed {
    pub api_access: CredentialSeen,
    pub app_opens: Option<bool>,
    pub upload_key: Option<bool>,
    pub play: Option<PlaySeen>,
}

/// What a Play Console session read for the `[web]` steps that come after the API's: the
/// declarations and the internal testers (pre-flight 15). `None` is "not read": the step stays
/// the plan's checklist.
#[derive(Debug, Clone, Default)]
pub struct ConsoleSeen {
    pub declarations: Option<DeclarationsSeen>,
    pub internal_testers: Option<TestersSeen>,
}

/// What `play/app.yml` declares against what the Console holds: the changes droidless saves, and
/// those a person makes, each with its step.
#[derive(Debug, Clone, Default)]
pub struct DeclarationsSeen {
    pub writes: usize,
    pub by_hand: Vec<ByHand>,
}

/// The internal testers of `droidless.yml` against the developer's email lists and those on the
/// internal track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestersSeen {
    /// The lists on the internal track hold every tester.
    Held,
    /// The developer's email list `id`, named `name`, holds exactly the testers: it is put on the
    /// track.
    Put { id: String, name: String },
    /// No list holds them: the list `name` is created with `count` addresses and put on the track.
    Create { name: String, count: usize },
    /// The list of this name holds other addresses, which droidless cannot change: by hand.
    ByHand(String),
}

/// One email list of the developer, as a Play Console session reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TesterList {
    pub id: String,
    pub name: String,
    pub addresses: Vec<String>,
}
