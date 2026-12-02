//! What `products`, `subscriptions` and `offers` share: the IDs a user types, a change acted on
//! Play at once (D21), and the lines of a list.

use droidless_core::{Error, Result, Stage, quoted};
use droidless_manifest::{CatalogFile, Part, Parts, is_catalog_id, is_item_id, load_for};
use droidless_play::call::Call;
use serde_json::{Value, json};

use crate::context::Context;

/// How much of a typed ID an error shows.
const MAX_SHOWN: usize = 60;

/// What a line of a list prints for a value Google leaves out.
const NONE: &str = "-";

/// The ID that stands for every base plan of a subscription, which only a list takes.
const EVERY_BASE_PLAN: &str = "-";

/// An ID a user types, by what it names (D24).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Product,
    Subscription,
    BasePlan,
    Offer,
    PurchaseOption,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Product => "product",
            Self::Subscription => "subscription",
            Self::BasePlan => "base plan",
            Self::Offer => "offer",
            Self::PurchaseOption => "purchase option",
        }
    }

    fn rule(self) -> &'static str {
        match self {
            Self::Product => "lower-case letters, digits, . and _",
            Self::Subscription => "lower-case letters, digits, . and _, at most 40",
            Self::BasePlan | Self::Offer | Self::PurchaseOption => {
                "lower-case letters, digits and -, at most 63"
            }
        }
    }

    fn accepts(self, id: &str) -> bool {
        match self {
            Self::Product => is_catalog_id(Part::Products, id),
            Self::Subscription => is_catalog_id(Part::Subscriptions, id),
            Self::BasePlan | Self::Offer | Self::PurchaseOption => is_item_id(id),
        }
    }
}

/// `id` when it can be a `kind`'s ID, so no path of a call is built from anything else.
///
/// # Errors
///
/// Fails in the `usage` stage when `id` is not one.
pub(super) fn check(kind: Kind, id: &str) -> Result<&str> {
    if kind.accepts(id) {
        return Ok(id);
    }
    Err(Error::new(
        Stage::Usage,
        format!(
            "{} is not a {} ID: {}",
            quoted(id, MAX_SHOWN),
            kind.name(),
            kind.rule()
        ),
    )
    .with_fix(format!(
        "pass the ID that droidless {} list prints",
        match kind {
            Kind::Product | Kind::PurchaseOption => "products",
            Kind::Subscription | Kind::BasePlan => "subscriptions",
            Kind::Offer => "offers",
        }
    )))
}

/// As [`check`] for the base plan of a list, where `-` stands for every base plan.
///
/// # Errors
///
/// Fails as [`check`] does.
pub(super) fn check_base_plan_or_every(id: &str) -> Result<&str> {
    if id == EVERY_BASE_PLAN {
        Ok(id)
    } else {
        check(Kind::BasePlan, id)
    }
}

/// What a command does to one item of the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Activate,
    Deactivate,
    Delete,
}

impl Action {
    fn verb(self) -> &'static str {
        match self {
            Self::Activate => "activate",
            Self::Deactivate => "deactivate",
            Self::Delete => "delete",
        }
    }

    fn done(self) -> &'static str {
        match self {
            Self::Activate => "Activated",
            Self::Deactivate => "Deactivated",
            Self::Delete => "Deleted",
        }
    }

    /// The state a file lists the item in once Play holds it so; none for a delete.
    fn state(self) -> Option<&'static str> {
        match self {
            Self::Activate => Some("ACTIVE"),
            Self::Deactivate => Some("INACTIVE"),
            Self::Delete => None,
        }
    }
}

/// Where a catalog file lists an item.
#[derive(Debug, Clone)]
pub(super) enum Place {
    /// In an array of the file's body: `purchaseOptions` or `basePlans`, by the item's ID under
    /// `id_key`.
    Array {
        key: &'static str,
        id_key: &'static str,
    },
    /// In the offers of the base plan with this ID.
    Offers(String),
}

/// The item of a catalog file a change is for, which the file may list with a state.
#[derive(Debug, Clone)]
pub(super) struct Listed {
    pub(super) part: Part,
    /// The product or subscription, which names the file.
    pub(super) product: String,
    pub(super) place: Place,
    /// The item's ID: a purchase option, a base plan or an offer.
    pub(super) id: String,
}

impl Listed {
    /// The state the file of `file` lists the item in.
    fn state_in(&self, file: &CatalogFile) -> Option<String> {
        let (items, id_key) = match &self.place {
            Place::Array { key, id_key } => (file.body.get(*key)?.as_array()?, *id_key),
            Place::Offers(base_plan) => (file.offers.get(base_plan)?, "offerId"),
        };
        items
            .iter()
            .find(|item| item.get(id_key).and_then(Value::as_str) == Some(self.id.as_str()))?
            .get("state")?
            .as_str()
            .map(str::to_owned)
    }

    /// The line that says `play/` still holds the item in a state other than `now`, when it does
    /// (D21). Any failure to find `play/` or its file is no line: it is a hint.
    fn disagreement(&self, context: &Context<'_>, now: &str) -> Option<String> {
        let root = context.play_dir().ok()?;
        let only = Parts::only(&[self.part.as_str().to_owned()]).ok()?;
        let play = load_for(&root, &only).ok().flatten()?;
        let files = match self.part {
            Part::Products => &play.products,
            _ => &play.subscriptions,
        };
        let held = self.state_in(files.get(&self.product)?)?;
        (held != now).then(|| {
            format!(
                "play/{}/{}.yml still says {held}; the next store push sets it back",
                self.part.as_str(),
                self.product
            )
        })
    }
}

/// One change to the catalog, acted on Play at once.
pub(super) struct Change<R> {
    pub(super) action: Action,
    /// What it is done to, in words: `base plan monthly of pro`.
    pub(super) subject: String,
    /// What is asked first, for a change that stops sales or cannot be undone.
    pub(super) question: Option<String>,
    pub(super) dry_run: bool,
    pub(super) listed: Option<Listed>,
    /// The call, sent once the question is answered yes.
    pub(super) call: Call<R>,
}

/// Does `change` for `app`: nothing under `--dry-run`, and nothing when the user declines.
/// Then adds the line of D21 when `play/` says otherwise.
///
/// # Errors
///
/// Fails as the credential does, in the `input` stage when the question cannot be asked, and in
/// the `account` stage when Google refuses the call.
pub(super) fn apply<R>(context: &mut Context<'_>, app: &str, change: Change<R>) -> Result<()> {
    let Change {
        action,
        subject,
        question,
        dry_run,
        listed,
        call,
    } = change;
    let mut done = false;
    if !dry_run {
        // The question comes first, so a refusal to ask or a "no" needs no credential.
        let asked = match &question {
            Some(question) => context.confirm(question)?,
            None => true,
        };
        if asked {
            context.play()?.call_value(call)?;
            done = true;
        }
    }
    if done
        && let Some((listed, now)) = listed.as_ref().zip(action.state())
        && let Some(line) = listed.disagreement(context, now)
    {
        context.ui.message(&line);
    }
    let human = if done {
        format!("{} {subject}.", action.done())
    } else if dry_run {
        format!("Would {} {subject}.", action.verb())
    } else {
        format!("Kept {subject}.")
    };
    context.ui.result(
        &human,
        &json!({
            "packageName": app,
            "subject": subject,
            "action": action.verb(),
            "changed": done,
            "dryRun": dry_run,
        }),
    )
}

/// The title of the first listing of `item`, as Google's JSON.
pub(super) fn title(item: &Value) -> &str {
    item.get("listings")
        .and_then(Value::as_array)
        .and_then(|listings| listings.first())
        .and_then(|listing| listing.get("title"))
        .and_then(Value::as_str)
        .unwrap_or(NONE)
}

/// `id: STATE` for each item of `list` of `item`, by its `id_key`, joined by commas; `-` when it
/// has none.
pub(super) fn states(item: &Value, list: &str, id_key: &str) -> String {
    let found: Vec<String> = item
        .get(list)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|entry| {
            let id = entry.get(id_key).and_then(Value::as_str).unwrap_or(NONE);
            format!("{id}: {}", state(entry))
        })
        .collect();
    if found.is_empty() {
        NONE.to_owned()
    } else {
        found.join(", ")
    }
}

/// The `state` of `item`, as Google writes it.
pub(super) fn state(item: &Value) -> &str {
    item.get("state").and_then(Value::as_str).unwrap_or(NONE)
}

/// The text of `key` in `item`.
pub(super) fn text<'a>(item: &'a Value, key: &str) -> &'a str {
    item.get(key).and_then(Value::as_str).unwrap_or(NONE)
}
