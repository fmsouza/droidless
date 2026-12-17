//! The catalog's half of a pull: `play/products/<id>.yml` and `play/subscriptions/<id>.yml`
//! written from Play's items (D2 to D4, D24).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use droidless_core::{Error, Result, Stage};
use droidless_manifest::{
    CatalogFile, MAX_CATALOG_BYTES, PRODUCTS_DIR, Part, Parts, PlayDir, SUBSCRIPTIONS_DIR,
    is_catalog_id,
};
use droidless_play::generated::monetization::convert_region_prices;
use droidless_play::types::{ConvertRegionPricesRequest, Money};
use droidless_play::{Play, from_wire, to_wire};
use serde_json::Value;

use crate::catalog::Catalog;
use crate::plan::Action;
use crate::pull::{Content, PullItem, PullPlan, TargetText, project_path};

/// The keys of a subscription Play holds that its file leaves out: the file name is the ID (D2).
pub(crate) const SUBSCRIPTION_OMITTED: [&str; 3] = ["packageName", "productId", "archived"];
/// The same for an offer, which the file nests in its base plan.
pub(crate) const OFFER_OMITTED: [&str; 3] = ["packageName", "productId", "basePlanId"];
/// The same for a one-time product; its `regionsVersion` is Play's output (D3).
pub(crate) const PRODUCT_OMITTED: [&str; 4] =
    ["packageName", "productId", "archived", "regionsVersion"];
const REGIONS_VERSION: &str = "regionsVersion";

fn without(value: &Value, keys: &[&str]) -> Value {
    let mut kept = value.clone();
    if let Some(map) = kept.as_object_mut() {
        for key in keys {
            map.remove(*key);
        }
    }
    kept
}

/// The current regions version, asked of Play once, when a file needs one (D4).
struct CurrentVersion<'a> {
    ask: &'a mut dyn FnMut() -> Result<String>,
    asked: Option<String>,
}

impl CurrentVersion<'_> {
    fn get(&mut self) -> Result<String> {
        if let Some(version) = &self.asked {
            return Ok(version.clone());
        }
        let version = (self.ask)()?;
        self.asked = Some(version.clone());
        Ok(version)
    }
}

/// `value`, Google's JSON of `schema`, as a file holds it, without the keys the pinned schema
/// does not list (Google adds fields, and a file holding one is a finding). Their paths are added
/// to `unknown`, prefixed with `at`.
fn known_file(schema: &str, value: &Value, at: &str, unknown: &mut Vec<String>) -> Value {
    let (kept, problems) = to_wire(schema, value, &[]);
    unknown.extend(
        problems
            .into_iter()
            .filter(|problem| problem.reason.starts_with("is not a field of"))
            .map(|problem| format!("{at}{}", problem.path)),
    );
    from_wire(schema, &kept)
}

/// Play's subscription `id` with its offers, as the file that holds them (D2). The regions
/// version is left for the caller.
fn subscription_file(
    id: &str,
    path: PathBuf,
    held: &Value,
    catalog: &Catalog,
    unknown: &mut Vec<String>,
) -> CatalogFile {
    let body = known_file(
        "Subscription",
        &without(held, &SUBSCRIPTION_OMITTED),
        "",
        unknown,
    );
    let mut offers = BTreeMap::new();
    let base_plans = body.get("basePlans").and_then(Value::as_array);
    for base_plan in base_plans
        .into_iter()
        .flatten()
        .filter_map(|plan| plan.get("basePlanId").and_then(Value::as_str))
    {
        // The list is written even when it is empty: a present list manages the offers.
        let listed = catalog
            .offers
            .get(&(id.to_string(), base_plan.to_string()))
            .map(|list| {
                list.iter()
                    .map(|offer| {
                        let name = offer.get("offerId").and_then(Value::as_str).unwrap_or("");
                        let at = format!("basePlans[{base_plan}].offers[{name}].");
                        known_file(
                            "SubscriptionOffer",
                            &without(offer, &OFFER_OMITTED),
                            &at,
                            unknown,
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        offers.insert(base_plan.to_string(), listed);
    }
    CatalogFile {
        id: id.to_string(),
        path,
        regions_version: None,
        body,
        offers,
    }
}

/// Play's one-time product as the file that holds it (D3), with the version Play gives it.
fn product_file(id: &str, path: PathBuf, held: &Value, unknown: &mut Vec<String>) -> CatalogFile {
    let version = held
        .get(REGIONS_VERSION)
        .and_then(|version| version.get("version"))
        .and_then(Value::as_str)
        .filter(|version| !version.is_empty())
        .map(str::to_string);
    CatalogFile {
        id: id.to_string(),
        path,
        regions_version: version,
        body: known_file(
            "OneTimeProduct",
            &without(held, &PRODUCT_OMITTED),
            "",
            unknown,
        ),
        offers: BTreeMap::new(),
    }
}

/// The keys whose values name an item of an array: push matches the items by them (D6).
const ID_KEYS: [&str; 5] = [
    "languageCode",
    "regionCode",
    "basePlanId",
    "offerId",
    "purchaseOptionId",
];

/// `value` with each array of items that have an ID key put in the order of those IDs, so two
/// files that differ only in that order are the same.
fn by_id(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, inner)| (key.clone(), by_id(inner)))
                .collect(),
        ),
        Value::Array(items) => {
            let mut items: Vec<Value> = items.iter().map(by_id).collect();
            if let Some(key) = ID_KEYS.into_iter().find(|key| {
                items
                    .iter()
                    .all(|item| item.get(key).is_some_and(Value::is_string))
            }) {
                let id = |item: &Value| item.get(key).and_then(Value::as_str).map(str::to_string);
                items.sort_by_key(id);
            }
            Value::Array(items)
        }
        other => other.clone(),
    }
}

fn same_content(old: &CatalogFile, new: &CatalogFile) -> bool {
    let offers = |file: &CatalogFile| {
        file.offers
            .iter()
            .map(|(plan, list)| (plan.clone(), by_id(&Value::Array(list.clone()))))
            .collect::<BTreeMap<_, _>>()
    };
    old.regions_version == new.regions_version
        && by_id(&old.body) == by_id(&new.body)
        && offers(old) == offers(new)
}

/// Adds the pull of the catalog part `part` to `plan`: one file for each item Play holds (D6 of
/// the plan's decisions say which parts are read), the old file carried when it says the same, a
/// `Delete` for an old file whose item Play lacks.
fn plan_catalog_part(
    plan: &mut PullPlan,
    local: &PlayDir,
    part: Part,
    held: &BTreeMap<String, Value>,
    catalog: &Catalog,
    version: &mut CurrentVersion<'_>,
) -> Result<()> {
    let (dir, kind, old) = if part == Part::Products {
        (PRODUCTS_DIR, "one-time product", &local.products)
    } else {
        (SUBSCRIPTIONS_DIR, "subscription", &local.subscriptions)
    };
    let mut skipped = BTreeSet::new();
    for (id, item) in held {
        // Play's word is not trusted as a file name.
        if !is_catalog_id(part, id) {
            plan.warnings.push(format!(
                "Play holds the {kind} {id}, which droidless cannot name a file after; it was not pulled"
            ));
            skipped.insert(id.as_str());
            continue;
        }
        let relative = format!("{dir}/{id}.yml");
        let path = local.root.join(dir).join(format!("{id}.yml"));
        let mut unknown = Vec::new();
        let mut file = if part == Part::Products {
            product_file(id, path, item, &mut unknown)
        } else {
            subscription_file(id, path, item, catalog, &mut unknown)
        };
        if !unknown.is_empty() {
            unknown.sort();
            plan.warnings.push(format!(
                "Play's {kind} {id} has fields droidless does not know ({}); they were not pulled — run droidless live-check",
                unknown.join(", ")
            ));
        }
        let old_file = old.get(id);
        if let Some(kept) = old_file.and_then(|old| old.regions_version.clone()) {
            file.regions_version = Some(kept);
        }
        if file.regions_version.is_none() {
            file.regions_version = Some(version.get()?);
        }
        if let Some(old_file) = old_file
            && same_content(old_file, &file)
        {
            plan.target.texts.push(TargetText {
                path: relative,
                content: Content::Carry(old_file.path.clone()),
            });
            continue;
        }
        let yaml = file.to_yaml()?;
        if yaml.len() > MAX_CATALOG_BYTES {
            plan.warnings.push(format!(
                "Play's {kind} {id} would make a file over 1 MiB, which droidless does not read; it was not pulled"
            ));
            skipped.insert(id.as_str());
            continue;
        }
        plan.items.push(PullItem {
            path: project_path(&relative),
            action: if old_file.is_some() {
                Action::Update
            } else {
                Action::Create
            },
            part,
            web: None,
        });
        plan.target.texts.push(TargetText {
            path: relative,
            content: Content::Bytes(yaml.into_bytes()),
        });
    }
    for (id, old_file) in old {
        let relative = format!("{dir}/{id}.yml");
        if !held.contains_key(id) {
            plan.items.push(PullItem {
                path: project_path(&relative),
                action: Action::Delete,
                part,
                web: None,
            });
        } else if skipped.contains(id.as_str()) {
            // Not pulled, so not lost.
            plan.target.texts.push(TargetText {
                path: relative,
                content: Content::Carry(old_file.path.clone()),
            });
        }
    }
    Ok(())
}

/// Adds the pull of the catalog to `plan`, for each catalog part `parts` reads of `local`
/// (named, or its directory exists). A part it does not read keeps its files as they are.
/// `current_version` asks Play for the current regions version; it is called at most once.
///
/// # Errors
///
/// Fails in the `config` stage when a file cannot be written as YAML, and with
/// `current_version`'s error.
pub(crate) fn plan_catalog_pull(
    plan: &mut PullPlan,
    local: &PlayDir,
    catalog: &Catalog,
    parts: &Parts,
    current_version: &mut dyn FnMut() -> Result<String>,
) -> Result<()> {
    let mut version = CurrentVersion {
        ask: current_version,
        asked: None,
    };
    for part in [Part::Products, Part::Subscriptions] {
        if !parts.reads(part, local) {
            continue;
        }
        plan.target.catalog_parts.insert(part);
        let held = if part == Part::Products {
            &catalog.products
        } else {
            &catalog.subscriptions
        };
        plan_catalog_part(plan, local, part, held, catalog, &mut version)?;
    }
    plan.items.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(())
}

/// `play/` as it is before the first pull: nothing in it.
pub(crate) fn empty_play_dir(root: &Path) -> PlayDir {
    PlayDir {
        root: root.to_path_buf(),
        app: None,
        listings: BTreeMap::new(),
        release_notes: BTreeMap::new(),
        data_safety: None,
        media_lock: droidless_manifest::MediaLock::default(),
        data_safety_lock: None,
        content_rating: None,
        unread: Vec::new(),
        products: BTreeMap::new(),
        subscriptions: BTreeMap::new(),
        // Nothing is there, so the empty catalog is all there is.
        catalog_read: [Part::Products, Part::Subscriptions].into_iter().collect(),
    }
}

/// The current regions version: what one `convertRegionPrices` of `1 USD` answers (D4).
pub(crate) fn current_regions_version(play: &Play, package: &str) -> Result<String> {
    let request = ConvertRegionPricesRequest {
        price: Some(Money {
            currency_code: Some("USD".to_string()),
            units: Some("1".to_string()),
            ..Money::default()
        }),
        ..ConvertRegionPricesRequest::default()
    };
    let answer = play.call(convert_region_prices(package, &request)?)?;
    answer
        .region_version
        .and_then(|version| version.version)
        .filter(|version| !version.is_empty())
        .ok_or_else(|| {
            Error::new(
                Stage::Account,
                "Play answered the price conversion without a regions version",
            )
            .with_fix("run droidless live-check, and report it")
        })
}

#[cfg(test)]
#[path = "pull_test.rs"]
mod tests;
