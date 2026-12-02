//! The findings of the catalog files against the pinned schemas: what `store validate` adds
//! to the manifest's own checks.

use droidless_core::{quoted, unquoted_reason};
use droidless_manifest::{Finding, Part, Parts, PlayDir, Severity};
use droidless_play::to_wire;
use droidless_play::types::{OneTimeProduct, Subscription, SubscriptionOffer};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::catalog::plan::{
    BASE_PLAN_ID, BASE_PLANS, ITEM_STATES, OFFER, OFFER_ID, PRODUCT, PURCHASE_OPTION_ID,
    PURCHASE_OPTION_STATES, PURCHASE_OPTIONS, REGIONS_VERSION, STATE, SUBSCRIPTION, join, shown,
};
use crate::catalog::pull::{OFFER_OMITTED, PRODUCT_OMITTED, SUBSCRIPTION_OMITTED};

/// The keys whose values name an item of a list, for a path. `offerId` comes before
/// `basePlanId`, so an offer that holds both is named by its own.
const ID_KEYS: [&str; 5] = [
    "languageCode",
    "regionCode",
    OFFER_ID,
    BASE_PLAN_ID,
    PURCHASE_OPTION_ID,
];

/// What is wrong with the catalog files `parts` reads of `local` against the pinned schemas: a
/// key or a value of the wrong kind (`to_wire`'s problems, prices among them, D5), a state
/// droidless does not know (D6), and a value its generated type does not take, named by its path
/// and never quoted. `regionsVersion` and file names are `droidless_manifest::validate`'s.
#[must_use]
pub fn catalog_findings(local: &PlayDir, parts: &Parts) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (part, files) in [
        (Part::Products, &local.products),
        (Part::Subscriptions, &local.subscriptions),
    ] {
        if !parts.reads(part, local) {
            continue;
        }
        for file in files.values() {
            let mut messages = Vec::new();
            let mut body = file.body.clone();
            if let Some(map) = body.as_object_mut() {
                map.remove(REGIONS_VERSION);
            }
            if part == Part::Products {
                set_elsewhere(&body, &PRODUCT_OMITTED, "", &mut messages);
                check::<OneTimeProduct>(PRODUCT, &body, "", "", &mut messages);
                list_states(
                    &body,
                    PURCHASE_OPTIONS,
                    &PURCHASE_OPTION_STATES,
                    &mut messages,
                );
            } else {
                set_elsewhere(&body, &SUBSCRIPTION_OMITTED, "", &mut messages);
                check::<Subscription>(SUBSCRIPTION, &body, "", "", &mut messages);
                list_states(&body, BASE_PLANS, &ITEM_STATES, &mut messages);
                for (base_plan, offers) in &file.offers {
                    for (position, offer) in offers.iter().enumerate() {
                        let at = format!(
                            "{BASE_PLANS}[{base_plan}].offers[{}]",
                            label(offer, position)
                        );
                        set_elsewhere(offer, &OFFER_OMITTED, &at, &mut messages);
                        check::<SubscriptionOffer>(
                            OFFER,
                            offer,
                            "basePlans[].offers[]",
                            &at,
                            &mut messages,
                        );
                        if let Some(state) = offer.get(STATE) {
                            state_finding(&join(&at, STATE), state, &ITEM_STATES, &mut messages);
                        }
                    }
                }
            }
            let path = shown(local, file);
            findings.extend(messages.into_iter().map(|message| Finding {
                severity: Severity::Error,
                part: Some(part),
                path: path.clone(),
                message,
            }));
        }
    }
    findings
}

/// Each key of `omitted` that `value` holds: an identity or output key its file leaves out (D2,
/// D3), which would otherwise be a change and an `updateMask` field that the sent body never
/// carries. The file's own `regionsVersion` (D4) is not one of them.
fn set_elsewhere(value: &Value, omitted: &[&str], at: &str, messages: &mut Vec<String>) {
    for key in omitted {
        if *key == REGIONS_VERSION || value.get(key).is_none() {
            continue;
        }
        let by = match *key {
            "packageName" => "the app",
            "productId" => "the file name",
            "basePlanId" => "its base plan",
            _ => "Google",
        };
        messages.push(format!("{} is set by {by} — remove it", join(at, key)));
    }
}

/// `to_wire`'s problems of `value`, a resource of `schema`; when it has none, each value of its
/// wire JSON that `T` does not take. Paths are under `wire_at` and `typed_at`.
fn check<T: DeserializeOwned>(
    schema: &str,
    value: &Value,
    wire_at: &str,
    typed_at: &str,
    messages: &mut Vec<String>,
) {
    let (wire, problems) = to_wire(schema, value, &[]);
    if !problems.is_empty() {
        messages.extend(
            problems
                .iter()
                .map(|problem| format!("{} {}", join(wire_at, &problem.path), problem.reason)),
        );
        return;
    }
    for (path, reason) in misfits::<T>(&wire) {
        messages.push(format!(
            "{} does not fit {schema}: {reason}",
            join(typed_at, &path)
        ));
    }
}

fn list_states(body: &Value, list: &str, known: &[&str], messages: &mut Vec<String>) {
    let items = body.get(list).and_then(Value::as_array);
    for (position, item) in items.map_or(&[][..], Vec::as_slice).iter().enumerate() {
        if let Some(state) = item.get(STATE) {
            let path = format!("{list}[{}].{STATE}", label(item, position));
            state_finding(&path, state, known, messages);
        }
    }
}

/// A state that is text and not one of `known`. A state that is not text is `check`'s.
fn state_finding(path: &str, state: &Value, known: &[&str], messages: &mut Vec<String>) {
    if let Some(text) = state.as_str()
        && !known.contains(&text)
    {
        messages.push(format!(
            "{path} {:?} is not a state — write ACTIVE or INACTIVE",
            quoted(text, 40)
        ));
    }
}

/// The ID that names `item` in a path, or its position.
fn label(item: &Value, position: usize) -> String {
    ID_KEYS
        .iter()
        .find_map(|key| item.get(key).and_then(Value::as_str))
        .map_or_else(|| position.to_string(), str::to_string)
}

/// One step down a JSON value.
enum Hop {
    Key(String),
    Index(usize),
}

/// `root` holding only the path of `hops`, with `leaf` at its end: every field of a generated
/// type is optional, so this alone fits unless `leaf` does not.
fn isolated(root: &Value, hops: &[Hop], leaf: &Value) -> Value {
    match hops.split_first() {
        None => leaf.clone(),
        Some((Hop::Key(key), rest)) => {
            let inner = root
                .get(key)
                .map_or(Value::Null, |child| isolated(child, rest, leaf));
            Value::Object(Map::from_iter([(key.clone(), inner)]))
        }
        Some((Hop::Index(index), rest)) => {
            let inner = root
                .get(*index)
                .map_or(Value::Null, |child| isolated(child, rest, leaf));
            Value::Array(vec![inner])
        }
    }
}

/// Why `T` does not take `value`, without the value serde quotes; `None` when it does.
fn refusal<T: DeserializeOwned>(value: Value) -> Option<String> {
    serde_json::from_value::<T>(value)
        .err()
        .map(|error| unquoted_reason(&error.to_string()))
}

/// Each path of `wire` that `T` does not take, with serde's reason.
fn misfits<T: DeserializeOwned>(wire: &Value) -> Vec<(String, String)> {
    let mut found = Vec::new();
    if refusal::<T>(wire.clone()).is_some() {
        locate::<T>(wire, &mut Vec::new(), wire, "", &mut found);
    }
    found
}

/// Narrows a misfit under `node`, at `hops` of `root`, to the deepest values that misfit alone.
fn locate<T: DeserializeOwned>(
    root: &Value,
    hops: &mut Vec<Hop>,
    node: &Value,
    path: &str,
    found: &mut Vec<(String, String)>,
) {
    let (emptied, children): (Value, Vec<(Hop, String, &Value)>) = match node {
        Value::Object(map) => (
            Value::Object(Map::new()),
            map.iter()
                .map(|(key, child)| (Hop::Key(key.clone()), join(path, key), child))
                .collect(),
        ),
        Value::Array(items) => (
            Value::Array(Vec::new()),
            items
                .iter()
                .enumerate()
                .map(|(index, child)| {
                    let at = format!("{path}[{}]", label(child, index));
                    (Hop::Index(index), at, child)
                })
                .collect(),
        ),
        other => (other.clone(), Vec::new()),
    };
    // A scalar, or a mapping or list where the type takes neither, misfits as it stands.
    if let Some(reason) = refusal::<T>(isolated(root, hops, &emptied)) {
        found.push((path.to_string(), reason));
        return;
    }
    let mut narrowed = false;
    for (hop, at, child) in children {
        hops.push(hop);
        if refusal::<T>(isolated(root, hops, child)).is_some() {
            narrowed = true;
            locate::<T>(root, hops, child, &at, found);
        }
        hops.pop();
    }
    if !narrowed && let Some(reason) = refusal::<T>(isolated(root, hops, node)) {
        found.push((path.to_string(), reason));
    }
}

#[cfg(test)]
#[path = "findings_test.rs"]
mod tests;
