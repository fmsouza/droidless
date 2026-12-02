//! `play/products/*.yml` and `play/subscriptions/*.yml`: Google's catalog resources as YAML.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use droidless_core::{Error, Result, Stage, fs, parse_yaml_value, quoted};
use serde_json::{Map, Value};

use crate::parts::Part;
use crate::project::not_utf8;
use crate::validate::{Finding, Severity};

pub const PRODUCTS_DIR: &str = "products";
pub const SUBSCRIPTIONS_DIR: &str = "subscriptions";

const REGIONS_VERSION: &str = "regionsVersion";
const OFFERS: &str = "offers";
const BASE_PLANS: &str = "basePlans";
const BASE_PLAN_ID: &str = "basePlanId";
/// The most bytes of one catalog file.
pub const MAX_CATALOG_BYTES: usize = 1_048_576;
/// The keys whose values name an item of an array: no two items of one array share one.
const ID_KEYS: [&str; 5] = [
    "languageCode",
    "regionCode",
    BASE_PLAN_ID,
    "offerId",
    "purchaseOptionId",
];
/// The keys whose values are IDs Google gives a pattern.
const PATTERN_KEYS: [&str; 3] = [BASE_PLAN_ID, "offerId", "purchaseOptionId"];

/// One file of `products/` or `subscriptions/`.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogFile {
    /// The file stem, which is the product ID.
    pub id: String,
    pub path: PathBuf,
    /// The text of `regionsVersion`; `None` when the file has none, or holds it as something
    /// other than text (then the key stays in `body` for the finding).
    pub regions_version: Option<String>,
    /// The mapping without `regionsVersion` and without each `basePlans[].offers`.
    pub body: Value,
    /// Each base plan's ID with its offers (subscriptions only), for each base plan whose file
    /// has an `offers` key: an empty list manages the base plan's offers (Play's are then
    /// remote-only), while a base plan without the key (or with a null one) is left out and its
    /// offers are not managed (D6).
    pub offers: BTreeMap<String, Vec<Value>>,
}

impl CatalogFile {
    /// Reads `path`, shown in messages as `shown`.
    pub(crate) fn read(path: PathBuf, id: &str, shown: &str) -> Result<Self> {
        // The size is checked before the read, so a huge file is never read into memory.
        let mut file = fs::open(&path)?;
        if file.len() > u64::try_from(MAX_CATALOG_BYTES).unwrap_or(u64::MAX) {
            return Err(
                Error::new(Stage::Config, format!("{shown} is larger than 1 MiB"))
                    .with_fix("split it: one product or subscription to a file"),
            );
        }
        let bytes = file.read_at(0, MAX_CATALOG_BYTES)?;
        let text = String::from_utf8(bytes).map_err(|_| not_utf8(shown))?;
        Self::parse(id, path, &text, shown)
    }

    fn parse(id: &str, path: PathBuf, text: &str, shown: &str) -> Result<Self> {
        let Value::Object(mut map) = parse_yaml_value(text, shown)? else {
            return Err(
                Error::new(Stage::Config, format!("{shown} is not a mapping"))
                    .with_fix("write the file as a mapping of Google's fields"),
            );
        };
        let empty = |value: &Value| match value {
            Value::Null => true,
            Value::String(text) => text.trim().is_empty(),
            _ => false,
        };
        if map.get(REGIONS_VERSION).is_some_and(empty) {
            map.remove(REGIONS_VERSION);
        }
        let regions_version = match map.get(REGIONS_VERSION) {
            Some(Value::String(version)) => Some(version.clone()),
            _ => None,
        };
        if regions_version.is_some() {
            map.remove(REGIONS_VERSION);
        }
        let offers = take_offers(&mut map);
        Ok(Self {
            id: id.to_string(),
            path,
            regions_version,
            body: Value::Object(map),
            offers,
        })
    }

    /// The body with each base plan's offers nested back in it.
    fn nested(&self) -> Value {
        let mut body = self.body.clone();
        if let Some(Value::Array(plans)) = body.get_mut(BASE_PLANS) {
            for plan in plans.iter_mut().filter_map(Value::as_object_mut) {
                let list = plan
                    .get(BASE_PLAN_ID)
                    .and_then(Value::as_str)
                    .and_then(|id| self.offers.get(id));
                if let Some(list) = list {
                    plan.insert(OFFERS.to_string(), Value::Array(list.clone()));
                }
            }
        }
        body
    }

    /// The file as YAML: `regionsVersion` first, the offers nested in their base plans.
    pub fn to_yaml(&self) -> Result<String> {
        let mut text = String::new();
        if let Some(version) = &self.regions_version {
            let mut head = Map::new();
            head.insert(REGIONS_VERSION.to_string(), Value::String(version.clone()));
            text.push_str(&self.yaml(&Value::Object(head))?);
        }
        let body = self.nested();
        if body.as_object().is_some_and(|map| !map.is_empty()) {
            text.push_str(&self.yaml(&body)?);
        }
        Ok(text)
    }

    fn yaml(&self, value: &Value) -> Result<String> {
        serde_saphyr::to_string(value).map_err(|e| {
            Error::new(
                Stage::Config,
                format!("{} cannot be written: {e}", self.path.display()),
            )
            .with_fix("report this as a bug")
        })
    }
}

/// Removes each base plan's `offers` from `map`, giving them by base plan ID. A base plan without
/// the key, or with a null one, is left out; one with no ID, or whose `offers` is not a list,
/// keeps what it holds.
fn take_offers(map: &mut Map<String, Value>) -> BTreeMap<String, Vec<Value>> {
    let mut offers: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let Some(Value::Array(plans)) = map.get_mut(BASE_PLANS) else {
        return offers;
    };
    for plan in plans.iter_mut().filter_map(Value::as_object_mut) {
        let Some(id) = plan
            .get(BASE_PLAN_ID)
            .and_then(Value::as_str)
            .map(str::to_string)
        else {
            continue;
        };
        match plan.remove(OFFERS) {
            None | Some(Value::Null) => {}
            Some(Value::Array(list)) => offers.entry(id).or_default().extend(list),
            Some(other) => {
                plan.insert(OFFERS.to_string(), other);
            }
        }
    }
    offers
}

/// What is wrong with `file` of `part`, shown as `shown`.
pub(crate) fn catalog_findings(part: Part, file: &CatalogFile, shown: &str) -> Vec<Finding> {
    let mut messages = Vec::new();
    let (kind, rule) = if part == Part::Subscriptions {
        (
            "subscription",
            "lower-case letters, digits, dots and underscores, at most 40 characters",
        )
    } else {
        (
            "product",
            "lower-case letters, digits, dots and underscores",
        )
    };
    if !is_catalog_id(part, &file.id) {
        messages.push(format!(
            "the file name {:?} is not a {kind} ID — use {rule}",
            shown_id(&file.id)
        ));
    }
    if file.regions_version.is_none() {
        messages.push(match file.body.get(REGIONS_VERSION) {
            Some(Value::Number(_)) => format!(
                "{REGIONS_VERSION} is a number — quote it: {REGIONS_VERSION}: \"<version>\""
            ),
            Some(_) => format!(
                "{REGIONS_VERSION} is not text — write it as {REGIONS_VERSION}: \"<version>\""
            ),
            None => format!(
                "has no {REGIONS_VERSION} — add {REGIONS_VERSION}: \"<version>\"; droidless pricing convert 1 USD prints the current one"
            ),
        });
    }
    walk(&file.nested(), "", &mut messages);
    messages
        .into_iter()
        .map(|message| Finding {
            severity: Severity::Error,
            part: Some(part),
            path: shown.to_string(),
            message,
        })
        .collect()
}

/// Whether `id` can name the file of an item of `part` (D24): a subscription's ID is at most 40
/// characters, a product's has no bound.
#[must_use]
pub fn is_catalog_id(part: Part, id: &str) -> bool {
    let max = if part == Part::Subscriptions {
        40
    } else {
        usize::MAX
    };
    is_id(id, "._", max)
}

/// Whether `id` can be a base plan, offer or purchase option ID (D24): lower-case letters, digits
/// and hyphens, at most 63 characters, starting with a letter or a digit.
#[must_use]
pub fn is_item_id(id: &str) -> bool {
    is_id(id, "-", 63)
}

/// Whether `text` starts with a lower-case letter or a digit and goes on with those and `extra`,
/// in at most `max` characters.
fn is_id(text: &str, extra: &str, max: usize) -> bool {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    let mut chars = text.chars();
    chars.next().is_some_and(plain)
        && chars.all(|c| plain(c) || extra.contains(c))
        && text.chars().count() <= max
}

fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_string()
    } else {
        format!("{path}.{key}")
    }
}

/// The ID that names `item` in a path, or its position.
fn label(item: &Value, position: usize) -> String {
    ID_KEYS
        .iter()
        .find_map(|key| item.get(key).and_then(Value::as_str))
        .map_or_else(|| position.to_string(), shown_id)
}

/// How much of an ID from a file a finding shows: more than any ID Google takes.
const MAX_SHOWN: usize = 100;

/// `id` as a finding shows it: on one line, bounded, and without the separator of a message and
/// its fix.
fn shown_id(id: &str) -> String {
    quoted(id, MAX_SHOWN)
}

fn walk(value: &Value, path: &str, messages: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                let here = join(path, key);
                if let Some(id) = child.as_str()
                    && PATTERN_KEYS.contains(&key.as_str())
                    && !is_id(id, "-", 63)
                {
                    messages.push(format!(
                        "{here} {:?} is not an ID — use lower-case letters, digits and hyphens, at most 63 characters",
                        shown_id(id)
                    ));
                }
                walk(child, &here, messages);
            }
        }
        Value::Array(items) => {
            for key in ID_KEYS {
                let mut seen = BTreeSet::new();
                let mut twice = BTreeSet::new();
                for id in items.iter().filter_map(|item| item.get(key)?.as_str()) {
                    if !seen.insert(id) {
                        twice.insert(id);
                    }
                }
                messages.extend(
                    twice
                        .into_iter()
                        .map(|id| format!("{path} holds {} twice", shown_id(id))),
                );
            }
            for (position, item) in items.iter().enumerate() {
                walk(
                    item,
                    &format!("{path}[{}]", label(item, position)),
                    messages,
                );
            }
        }
        _ => {}
    }
}

#[cfg(test)]
#[path = "catalog_test.rs"]
mod tests;
