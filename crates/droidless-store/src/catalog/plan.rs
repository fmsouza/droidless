//! The catalog's plan: what a push changes of the one-time products and subscriptions, compared
//! by D6 and merged into the bodies it sends by D7, and the findings of the catalog files against
//! the pinned schemas.

use std::collections::{BTreeMap, BTreeSet};

use droidless_core::{Error, Result, Stage, quoted, unquoted_reason};
use droidless_manifest::{CatalogFile, Finding, Part, Parts, PlayDir, Severity};
use droidless_play::call::FieldShape;
use droidless_play::generated::shapes::SHAPES;
use droidless_play::types::{OneTimeProduct, Subscription, SubscriptionOffer};
use droidless_play::{from_wire, to_wire};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::build::PlanOptions;
use crate::catalog::Catalog;
use crate::plan::{Action, FieldChange, RemoteOnly, Step, StoreChange, StorePlan};

const SUBSCRIPTION: &str = "Subscription";
const OFFER: &str = "SubscriptionOffer";
const PRODUCT: &str = "OneTimeProduct";
const MONEY: &str = "Money";
const REGIONS_VERSION: &str = "regionsVersion";
const STATE: &str = "state";
const ACTIVE: &str = "ACTIVE";
const INACTIVE: &str = "INACTIVE";
const DRAFT: &str = "DRAFT";
const BASE_PLANS: &str = "basePlans";
const BASE_PLAN_ID: &str = "basePlanId";
const OFFER_ID: &str = "offerId";
const PURCHASE_OPTIONS: &str = "purchaseOptions";
const PURCHASE_OPTION_ID: &str = "purchaseOptionId";
const PHASES: &str = "phases";
/// The states a base plan or an offer can hold.
const ITEM_STATES: [&str; 3] = [ACTIVE, INACTIVE, DRAFT];
const INACTIVE_PUBLISHED: &str = "INACTIVE_PUBLISHED";
/// The states a purchase option can hold.
const PURCHASE_OPTION_STATES: [&str; 4] = [ACTIVE, INACTIVE, DRAFT, INACTIVE_PUBLISHED];
/// The states, other than `INACTIVE`, of an item that is not on sale and that Google cannot
/// deactivate.
const NOT_ON_SALE: [&str; 2] = [DRAFT, INACTIVE_PUBLISHED];
/// The keys whose values name an item of a list, for a path.
const ID_KEYS: [&str; 5] = [
    "languageCode",
    "regionCode",
    BASE_PLAN_ID,
    OFFER_ID,
    PURCHASE_OPTION_ID,
];
/// The fields an update mask may name, in the order it names them (D7).
const SUBSCRIPTION_MASK: [&str; 4] = [
    "listings",
    BASE_PLANS,
    "taxAndComplianceSettings",
    "restrictedPaymentCountries",
];
const OFFER_MASK: [&str; 5] = [
    PHASES,
    "targeting",
    "regionalConfigs",
    "otherRegionsConfig",
    "offerTags",
];
const PRODUCT_MASK: [&str; 5] = [
    "listings",
    PURCHASE_OPTIONS,
    "offerTags",
    "taxAndComplianceSettings",
    "restrictedPaymentCountries",
];

/// What a plan that changes a product Play holds says (D1).
pub(crate) const ONE_TIME_PRODUCTS_NOTE: &str = "one-time products are sent through Google's new one-time products API; a product it changes can no longer be managed through the older inappproducts API";

/// One request of the catalog, sent outside the edit (D7). `mask: None` creates the item.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CatalogStep {
    PatchProduct {
        id: String,
        body: Value,
        mask: Option<String>,
        regions_version: String,
    },
    ProductStates {
        id: String,
        activate: Vec<String>,
        deactivate: Vec<String>,
    },
    PatchSubscription {
        id: String,
        body: Value,
        mask: Option<String>,
        regions_version: String,
    },
    PatchOffer {
        subscription: String,
        base_plan: String,
        offer: String,
        body: Value,
        mask: Option<String>,
        regions_version: String,
    },
    BasePlanState {
        subscription: String,
        base_plan: String,
        activate: bool,
    },
    OfferState {
        subscription: String,
        base_plan: String,
        offer: String,
        activate: bool,
    },
    DeleteOffer {
        subscription: String,
        base_plan: String,
        offer: String,
    },
    DeleteBasePlan {
        subscription: String,
        base_plan: String,
    },
    DeleteSubscription {
        id: String,
    },
    DeleteProduct {
        id: String,
    },
}

/// The catalog's steps, each list one place of D7's order.
#[derive(Debug, Default)]
struct Steps {
    /// Each product's patch, then its purchase option states.
    products: Vec<CatalogStep>,
    subscriptions: Vec<CatalogStep>,
    offers: Vec<CatalogStep>,
    base_plans_on: Vec<CatalogStep>,
    offers_on: Vec<CatalogStep>,
    offers_off: Vec<CatalogStep>,
    base_plans_off: Vec<CatalogStep>,
    deletions: Vec<CatalogStep>,
}

impl Steps {
    fn in_order(self) -> Vec<CatalogStep> {
        let mut deletions = self.deletions;
        // Offers, base plans, subscriptions, then products.
        deletions.sort_by_key(|step| match step {
            CatalogStep::DeleteOffer { .. } => 0,
            CatalogStep::DeleteBasePlan { .. } => 1,
            CatalogStep::DeleteSubscription { .. } => 2,
            _ => 3,
        });
        [
            self.products,
            self.subscriptions,
            self.offers,
            self.base_plans_on,
            self.offers_on,
            self.offers_off,
            self.base_plans_off,
            deletions,
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

/// What the catalog adds to a plan, gathered before it is added.
struct Planner<'a> {
    package: &'a str,
    prune: bool,
    changes: Vec<StoreChange>,
    deletions: Vec<StoreChange>,
    remote_only: Vec<RemoteOnly>,
    notes: BTreeSet<&'static str>,
    steps: Steps,
}

/// One resource compared with what Play holds of it, without `state`.
struct Compared {
    /// The leaves that differ, as the file shows them.
    fields: Vec<FieldChange>,
    /// Play's resource with the file's keys written over it, as Google's JSON.
    body: Value,
    /// The top-level fields that differ, joined by commas; empty when none does.
    mask: String,
}

/// Adds to `plan` what a push of the catalog parts `options` reads of `local` changes on Play,
/// which holds `catalog` (D6, D7): the changes, what only Play holds (deleted under `--prune`),
/// D1's note, and the steps in D7's order after the plan's own.
///
/// # Errors
///
/// Fails in the `listing` stage when a file has no `regionsVersion` as text, holds an offer
/// without `offerId`, or asks for a state only Google sets (`DRAFT`, `INACTIVE_PUBLISHED`) that
/// Play does not hold (D6).
pub(crate) fn plan_catalog(
    local: &PlayDir,
    catalog: &Catalog,
    options: &PlanOptions,
    plan: &mut StorePlan,
) -> Result<()> {
    let package = plan.package_name.clone();
    let mut planner = Planner {
        package: &package,
        prune: options.prune,
        changes: Vec::new(),
        deletions: Vec::new(),
        remote_only: Vec::new(),
        notes: BTreeSet::new(),
        steps: Steps::default(),
    };
    if options.parts.reads(Part::Products, local) {
        for file in local.products.values() {
            planner.product(local, file, catalog.products.get(&file.id))?;
        }
        for id in catalog.products.keys() {
            if !local.products.contains_key(id) {
                planner.play_only(
                    Part::Products,
                    format!("products/{id}"),
                    CatalogStep::DeleteProduct { id: id.clone() },
                );
            }
        }
    }
    if options.parts.reads(Part::Subscriptions, local) {
        for file in local.subscriptions.values() {
            planner.subscription(local, file, catalog)?;
        }
        for id in catalog.subscriptions.keys() {
            if !local.subscriptions.contains_key(id) {
                planner.play_only(
                    Part::Subscriptions,
                    format!("subscriptions/{id}"),
                    CatalogStep::DeleteSubscription { id: id.clone() },
                );
            }
        }
    }
    let Planner {
        changes,
        deletions,
        remote_only,
        notes,
        steps,
        ..
    } = planner;
    plan.changes.extend(changes);
    plan.changes.extend(deletions);
    plan.remote_only.extend(remote_only);
    plan.notes.extend(notes.into_iter().map(str::to_string));
    plan.steps
        .extend(steps.in_order().into_iter().map(Step::Catalog));
    Ok(())
}

impl Planner<'_> {
    fn product(&mut self, local: &PlayDir, file: &CatalogFile, held: Option<&Value>) -> Result<()> {
        let shown = shown(local, file);
        let version = regions_version(file, &shown)?;
        let mut body = file.body.clone();
        let wanted = take_states(&mut body, PURCHASE_OPTIONS, PURCHASE_OPTION_ID);
        let mut held_body = held.cloned();
        let held_states = held_body.as_mut().map_or_else(BTreeMap::new, |held| {
            // Play's own `regionsVersion` is output; push sends the file's as a parameter.
            if let Some(map) = held.as_object_mut() {
                map.remove(REGIONS_VERSION);
            }
            take_states(held, PURCHASE_OPTIONS, PURCHASE_OPTION_ID)
        });
        let compared = compare(PRODUCT, &body, held_body.as_ref(), &PRODUCT_MASK);
        let mut fields = compared.fields;
        let (mut activate, mut deactivate) = (Vec::new(), Vec::new());
        for (option, state) in &wanted {
            let path = format!("{PURCHASE_OPTIONS}[{option}].{STATE}");
            if let Some((field, on)) =
                state_change(&shown, &path, &path, state, held_states.get(option))?
            {
                fields.push(field);
                if on { &mut activate } else { &mut deactivate }.push(option.clone());
            }
        }
        let id = &file.id;
        if held.is_none() || !compared.mask.is_empty() {
            self.steps.products.push(CatalogStep::PatchProduct {
                id: id.clone(),
                body: with_ids(
                    compared.body,
                    &[("packageName", self.package), ("productId", id)],
                ),
                mask: held.map(|_| compared.mask),
                regions_version: version,
            });
        }
        if !activate.is_empty() || !deactivate.is_empty() {
            self.steps.products.push(CatalogStep::ProductStates {
                id: id.clone(),
                activate,
                deactivate,
            });
        }
        if held.is_some() && !fields.is_empty() {
            self.notes.insert(ONE_TIME_PRODUCTS_NOTE);
        }
        self.change(
            Part::Products,
            format!("products/{id}"),
            held.is_none(),
            fields,
        );
        Ok(())
    }

    fn subscription(
        &mut self,
        local: &PlayDir,
        file: &CatalogFile,
        catalog: &Catalog,
    ) -> Result<()> {
        let shown = shown(local, file);
        let version = regions_version(file, &shown)?;
        let id = &file.id;
        let held = catalog.subscriptions.get(id);
        let mut body = file.body.clone();
        let wanted = take_states(&mut body, BASE_PLANS, BASE_PLAN_ID);
        let mut held_body = held.cloned();
        let held_states = held_body.as_mut().map_or_else(BTreeMap::new, |held| {
            take_states(held, BASE_PLANS, BASE_PLAN_ID)
        });
        let compared = compare(SUBSCRIPTION, &body, held_body.as_ref(), &SUBSCRIPTION_MASK);
        let mut fields = compared.fields;
        for (base_plan, state) in &wanted {
            let path = format!("{BASE_PLANS}[{base_plan}].{STATE}");
            if let Some((field, activate)) =
                state_change(&shown, &path, &path, state, held_states.get(base_plan))?
            {
                fields.push(field);
                let step = CatalogStep::BasePlanState {
                    subscription: id.clone(),
                    base_plan: base_plan.clone(),
                    activate,
                };
                if activate {
                    &mut self.steps.base_plans_on
                } else {
                    &mut self.steps.base_plans_off
                }
                .push(step);
            }
        }
        if held.is_none() || !compared.mask.is_empty() {
            self.steps
                .subscriptions
                .push(CatalogStep::PatchSubscription {
                    id: id.clone(),
                    body: with_ids(
                        compared.body,
                        &[("packageName", self.package), ("productId", id)],
                    ),
                    mask: held.map(|_| compared.mask),
                    regions_version: version.clone(),
                });
        }
        self.change(
            Part::Subscriptions,
            format!("subscriptions/{id}"),
            held.is_none(),
            fields,
        );
        for (base_plan, offers) in &file.offers {
            let held_offers = catalog
                .offers
                .get(&(id.clone(), base_plan.clone()))
                .map_or(&[][..], Vec::as_slice);
            let mut listed = BTreeSet::new();
            for (position, offer) in offers.iter().enumerate() {
                let Some(offer_id) = offer.get(OFFER_ID).and_then(Value::as_str) else {
                    return Err(Error::new(
                        Stage::Listing,
                        format!("{shown}: {BASE_PLANS}[{base_plan}].offers[{position}] has no {OFFER_ID}"),
                    )
                    .with_fix(format!("give each offer its {OFFER_ID}")));
                };
                listed.insert(offer_id);
                let held_offer = held_offers
                    .iter()
                    .find(|held| held.get(OFFER_ID).and_then(Value::as_str) == Some(offer_id));
                let names = Names {
                    shown: &shown,
                    subscription: id,
                    base_plan,
                    offer: offer_id,
                };
                self.offer(&names, &version, offer, held_offer)?;
            }
            for held_id in held_offers
                .iter()
                .filter_map(|held| held.get(OFFER_ID).and_then(Value::as_str))
                .filter(|held_id| !listed.contains(held_id))
            {
                self.play_only(
                    Part::Subscriptions,
                    format!("subscriptions/{id}/{base_plan}/{held_id}"),
                    CatalogStep::DeleteOffer {
                        subscription: id.clone(),
                        base_plan: base_plan.clone(),
                        offer: held_id.to_string(),
                    },
                );
            }
        }
        let in_file = ids(&file.body, BASE_PLANS, BASE_PLAN_ID);
        for base_plan in held
            .map(|held| ids(held, BASE_PLANS, BASE_PLAN_ID))
            .unwrap_or_default()
        {
            if !in_file.contains(&base_plan) {
                self.play_only(
                    Part::Subscriptions,
                    format!("subscriptions/{id}/{base_plan}"),
                    CatalogStep::DeleteBasePlan {
                        subscription: id.clone(),
                        base_plan,
                    },
                );
            }
        }
        Ok(())
    }

    fn offer(
        &mut self,
        names: &Names<'_>,
        version: &str,
        offer: &Value,
        held: Option<&Value>,
    ) -> Result<()> {
        let mut body = offer.clone();
        let wanted = take_state(&mut body);
        let mut held_body = held.cloned();
        let held_state = held_body.as_mut().and_then(take_state);
        let compared = compare(OFFER, &body, held_body.as_ref(), &OFFER_MASK);
        let mut fields = compared.fields;
        let (subscription, base_plan, offer_id) = (
            names.subscription.to_string(),
            names.base_plan.to_string(),
            names.offer.to_string(),
        );
        if let Some(state) = &wanted {
            let path = format!("{BASE_PLANS}[{base_plan}].offers[{offer_id}].{STATE}");
            if let Some((field, activate)) =
                state_change(names.shown, &path, STATE, state, held_state.as_ref())?
            {
                fields.push(field);
                let step = CatalogStep::OfferState {
                    subscription: subscription.clone(),
                    base_plan: base_plan.clone(),
                    offer: offer_id.clone(),
                    activate,
                };
                if activate {
                    &mut self.steps.offers_on
                } else {
                    &mut self.steps.offers_off
                }
                .push(step);
            }
        }
        if held.is_none() || !compared.mask.is_empty() {
            let ids = [
                ("packageName", self.package),
                ("productId", names.subscription),
                (BASE_PLAN_ID, names.base_plan),
                (OFFER_ID, names.offer),
            ];
            self.steps.offers.push(CatalogStep::PatchOffer {
                subscription: subscription.clone(),
                base_plan: base_plan.clone(),
                offer: offer_id.clone(),
                body: with_ids(compared.body, &ids),
                mask: held.map(|_| compared.mask),
                regions_version: version.to_string(),
            });
        }
        self.change(
            Part::Subscriptions,
            format!("subscriptions/{subscription}/{base_plan}/{offer_id}"),
            held.is_none(),
            fields,
        );
        Ok(())
    }

    /// A change of `subject`: always for a create, for an update only when a field differs.
    fn change(&mut self, part: Part, subject: String, create: bool, fields: Vec<FieldChange>) {
        if create || !fields.is_empty() {
            self.changes.push(StoreChange {
                action: if create {
                    Action::Create
                } else {
                    Action::Update
                },
                part,
                subject,
                fields,
            });
        }
    }

    /// What only Play holds: kept and listed, or deleted by `step` under `--prune`.
    fn play_only(&mut self, part: Part, subject: String, step: CatalogStep) {
        if self.prune {
            self.deletions.push(StoreChange {
                action: Action::Delete,
                part,
                subject,
                fields: Vec::new(),
            });
            self.steps.deletions.push(step);
        } else {
            self.remote_only.push(RemoteOnly { part, subject });
        }
    }
}

/// What names an offer: its file and its IDs.
struct Names<'a> {
    shown: &'a str,
    subscription: &'a str,
    base_plan: &'a str,
    offer: &'a str,
}

/// The file as messages name it: `play/` and its path under the tree.
fn shown(local: &PlayDir, file: &CatalogFile) -> String {
    let relative = file.path.strip_prefix(&local.root).unwrap_or(&file.path);
    let names: Vec<String> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    format!("{}/{}", droidless_manifest::PLAY_DIR, names.join("/"))
}

fn regions_version(file: &CatalogFile, shown: &str) -> Result<String> {
    file.regions_version.clone().ok_or_else(|| {
        Error::new(
            Stage::Listing,
            format!("{shown} has no {REGIONS_VERSION} as text"),
        )
        .with_fix(format!(
            "add {REGIONS_VERSION}: \"<version>\"; droidless pricing convert 1 USD prints the current one"
        ))
    })
}

/// `body` with each of `ids` set, so a create names what it creates.
fn with_ids(mut body: Value, ids: &[(&str, &str)]) -> Value {
    if let Some(map) = body.as_object_mut() {
        for (key, id) in ids {
            map.insert((*key).to_string(), Value::from(*id));
        }
    }
    body
}

/// The text of each item's `id` key in `value[list]`.
fn ids(value: &Value, list: &str, id: &str) -> Vec<String> {
    value
        .get(list)
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter_map(|item| item.get(id).and_then(Value::as_str))
        .map(str::to_string)
        .collect()
}

/// Removes `state` from each item of `value[list]`, giving it by the item's `id`.
fn take_states(value: &mut Value, list: &str, id: &str) -> BTreeMap<String, Value> {
    let mut states = BTreeMap::new();
    if let Some(Value::Array(items)) = value.get_mut(list) {
        for item in items {
            let key = item.get(id).and_then(Value::as_str).map(str::to_string);
            if let (Some(key), Some(state)) = (key, take_state(item)) {
                states.insert(key, state);
            }
        }
    }
    states
}

fn take_state(value: &mut Value) -> Option<Value> {
    value.as_object_mut()?.remove(STATE)
}

/// What `wanted`, a file's `state` at `path` (`name` in its change), asks of an item whose state
/// on Play is `held`; `None` for an item Play does not hold, which it creates as a draft. `None`
/// when they agree, else the field and whether it activates. A state only Google sets is
/// refused when Play does not hold it (D6).
///
/// `INACTIVE` asks only that the item is not on sale, which a draft and Google's
/// `INACTIVE_PUBLISHED` already are: Google deactivates only an active item ("Active base plans
/// can be made inactive"; a draft can only be activated or deleted), so the item is left as it is
/// and nothing counts as a deactivation (D8). Only `ACTIVE` → `INACTIVE` deactivates.
fn state_change(
    shown: &str,
    path: &str,
    name: &str,
    wanted: &Value,
    held: Option<&Value>,
) -> Result<Option<(FieldChange, bool)>> {
    let wanted = leaf_text(wanted);
    let held = held.map(leaf_text);
    let current = held.as_deref().unwrap_or(DRAFT);
    if wanted == current || (wanted == INACTIVE && NOT_ON_SALE.contains(&current)) {
        return Ok(None);
    }
    if wanted != ACTIVE && wanted != INACTIVE {
        return Err(Error::new(
            Stage::Listing,
            format!(
                "{shown}: {path} {} cannot be set: Play holds {}",
                quoted(&wanted, 40),
                quoted(current, 40)
            ),
        )
        .with_fix("write ACTIVE or INACTIVE"));
    }
    let activate = wanted == ACTIVE;
    let field = FieldChange {
        name: name.to_string(),
        from: held,
        to: Some(wanted),
    };
    Ok(Some((field, activate)))
}

/// `file`, a file's resource of `schema`, against `held`, what Play holds of it (D6, D7).
fn compare(schema: &'static str, file: &Value, held: Option<&Value>, order: &[&str]) -> Compared {
    let (wire, _) = to_wire(schema, file, &[]);
    let base = held.cloned().unwrap_or_else(|| Value::Object(Map::new()));
    let body = merge(FieldShape::Object(schema), "", &base, &wire);
    let held_shown = held.map(|held| from_wire(schema, held));
    let mut fields = Vec::new();
    diff(
        "",
        &from_wire(schema, &body),
        held_shown.as_ref(),
        "",
        &mut fields,
    );
    let mask = mask(&fields, order);
    Compared { fields, body, mask }
}

/// The top-level fields of `fields`, in `order` and then any other by name.
fn mask(fields: &[FieldChange], order: &[&str]) -> String {
    let tops: BTreeSet<&str> = fields
        .iter()
        .filter_map(|field| field.name.split(['.', '[']).next())
        .collect();
    let mut named: Vec<&str> = order
        .iter()
        .copied()
        .filter(|top| tops.contains(top))
        .collect();
    named.extend(tops.iter().copied().filter(|top| !order.contains(top)));
    named.join(",")
}

/// The key that matches the items of the list under `key` (D6).
fn id_key(key: &str) -> Option<&'static str> {
    match key {
        "listings" => Some("languageCode"),
        // The last two are not in D6's table: lists keyed by region all the same, so a file
        // that names one region keeps Play's others (pre-flight 2).
        "regionalConfigs"
        | "regionalPricingAndAvailabilityConfigs"
        | "regionalTaxConfigs"
        | "regionalProductAgeRatingInfos" => Some("regionCode"),
        BASE_PLANS => Some(BASE_PLAN_ID),
        PURCHASE_OPTIONS => Some(PURCHASE_OPTION_ID),
        _ => None,
    }
}

fn shape_of(schema: &str, key: &str) -> FieldShape {
    SHAPES
        .iter()
        .find(|(name, _)| *name == schema)
        .and_then(|(_, fields)| fields.iter().find(|(name, _)| *name == key))
        .map_or(FieldShape::Value, |(_, shape)| *shape)
}

/// `file` written over `held`, both Google's JSON of `shape` under `key` (D7): a mapping key by
/// key, a list with an ID key item by item (Play's items the file lacks kept, the file's new ones
/// added), `phases` by position, a Money and anything else replaced. A null in the file is absent.
fn merge(shape: FieldShape, key: &str, held: &Value, file: &Value) -> Value {
    match (shape, held, file) {
        (FieldShape::Object(schema), Value::Object(old), Value::Object(new)) if schema != MONEY => {
            let mut merged = old.clone();
            for (name, value) in new.iter().filter(|(_, value)| !value.is_null()) {
                let next = old.get(name).map_or_else(
                    || value.clone(),
                    |old| merge(shape_of(schema, name), name, old, value),
                );
                merged.insert(name.clone(), next);
            }
            Value::Object(merged)
        }
        (FieldShape::Map(entry), Value::Object(old), Value::Object(new)) => {
            let mut merged = old.clone();
            for (name, value) in new.iter().filter(|(_, value)| !value.is_null()) {
                let next = old
                    .get(name)
                    .map_or_else(|| value.clone(), |old| merge(*entry, name, old, value));
                merged.insert(name.clone(), next);
            }
            Value::Object(merged)
        }
        (FieldShape::Array(element), Value::Array(old), Value::Array(new)) if key == PHASES => {
            Value::Array(
                new.iter()
                    .enumerate()
                    .map(|(position, item)| {
                        old.get(position)
                            .map_or_else(|| item.clone(), |old| merge(*element, "", old, item))
                    })
                    .collect(),
            )
        }
        (FieldShape::Array(element), Value::Array(old), Value::Array(new)) => {
            let Some(id) = id_key(key) else {
                return file.clone();
            };
            let id_of = |item: &Value| item.get(id).and_then(Value::as_str).map(str::to_string);
            let held_ids: BTreeSet<String> = old.iter().filter_map(id_of).collect();
            let mut merged: Vec<Value> = old
                .iter()
                .map(|item| {
                    let wanted = id_of(item)
                        .and_then(|name| new.iter().find(|new| id_of(new) == Some(name.clone())));
                    wanted.map_or_else(|| item.clone(), |new| merge(*element, "", item, new))
                })
                .collect();
            merged.extend(
                new.iter()
                    .filter(|item| id_of(item).is_none_or(|name| !held_ids.contains(&name)))
                    .cloned(),
            );
            Value::Array(merged)
        }
        _ => file.clone(),
    }
}

/// A leaf as a change shows it: text bare, anything else as compact JSON.
fn leaf_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_string()
    } else if key.is_empty() {
        path.to_string()
    } else {
        format!("{path}.{key}")
    }
}

/// The leaves of `new`, as files show them, that differ from `old`, at `path` under `key` (D6):
/// mappings key by key, lists with an ID key item by item, `phases` by position, anything else
/// whole.
fn diff(key: &str, new: &Value, old: Option<&Value>, path: &str, fields: &mut Vec<FieldChange>) {
    match new {
        Value::Object(map) if !map.is_empty() && old.is_none_or(Value::is_object) => {
            for (name, value) in map {
                diff(
                    name,
                    value,
                    old.and_then(|old| old.get(name)),
                    &join(path, name),
                    fields,
                );
            }
        }
        Value::Array(items)
            if old.is_none_or(Value::is_array) && (key == PHASES || id_key(key).is_some()) =>
        {
            let held = old.and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
            let id = id_key(key);
            for (position, item) in items.iter().enumerate() {
                let name = id.and_then(|id| item.get(id)?.as_str());
                let (label, before) = match (id, name) {
                    (Some(id), Some(name)) => (
                        name.to_string(),
                        held.iter()
                            .find(|old| old.get(id).and_then(Value::as_str) == Some(name)),
                    ),
                    _ => (position.to_string(), held.get(position)),
                };
                diff("", item, before, &format!("{path}[{label}]"), fields);
            }
            // Only `phases` can drop what Play holds: the file's list is sent whole.
            if id.is_none() {
                for (position, item) in held.iter().enumerate().skip(items.len()) {
                    fields.push(FieldChange {
                        name: format!("{path}[{position}]"),
                        from: Some(leaf_text(item)),
                        to: None,
                    });
                }
            }
        }
        _ if old != Some(new) => fields.push(FieldChange {
            name: path.to_string(),
            from: old.map(leaf_text),
            to: Some(leaf_text(new)),
        }),
        _ => {}
    }
}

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
                check::<OneTimeProduct>(PRODUCT, &body, "", "", &mut messages);
                list_states(
                    &body,
                    PURCHASE_OPTIONS,
                    &PURCHASE_OPTION_STATES,
                    &mut messages,
                );
            } else {
                check::<Subscription>(SUBSCRIPTION, &body, "", "", &mut messages);
                list_states(&body, BASE_PLANS, &ITEM_STATES, &mut messages);
                for (base_plan, offers) in &file.offers {
                    for (position, offer) in offers.iter().enumerate() {
                        let at = format!(
                            "{BASE_PLANS}[{base_plan}].offers[{}]",
                            label(offer, position)
                        );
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
#[path = "plan_test.rs"]
mod tests;
