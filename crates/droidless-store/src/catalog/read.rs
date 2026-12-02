//! Play's side of the catalog, as Google's JSON.

use std::collections::BTreeMap;

use droidless_core::{Error, Result, Stage};
use droidless_manifest::{Part, Parts, PlayDir};
use droidless_play::generated::monetization::subscriptions::base_plans::offers;
use droidless_play::generated::monetization::{onetimeproducts, subscriptions};
use droidless_play::{PAGE_LIMIT, Play};
use serde::Serialize;
use serde_json::Value;

/// The most items Google gives in one page of a list.
const PAGE_SIZE: i32 = 1000;
/// The base plan ID that stands for every base plan of a subscription.
const EVERY_BASE_PLAN: &str = "-";

/// What Play holds of the catalog, as Google's JSON.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    /// Google's `OneTimeProduct` by `productId`.
    pub products: BTreeMap<String, Value>,
    /// Google's `Subscription` by `productId`.
    pub subscriptions: BTreeMap<String, Value>,
    /// Google's `SubscriptionOffer` by `(productId, basePlanId)`, in the order Play lists them.
    pub offers: BTreeMap<(String, String), Vec<Value>>,
}

/// An item Play listed as its JSON, which keeps the fields the pin does not list.
fn as_json(item: &impl Serialize) -> Result<Value> {
    serde_json::to_value(item).map_err(|_| {
        Error::new(Stage::Run, "an item Play listed could not be read as JSON")
            .with_fix("report this as a bug")
    })
}

/// The text of `key` in `item`, which Play lists as a `kind`.
fn id_of(item: &Value, key: &str, kind: &str) -> Result<String> {
    item.get(key)
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .ok_or_else(|| {
            Error::new(
                Stage::Account,
                format!("Play listed a {kind} without {key}"),
            )
            .with_fix("run droidless live-check, and report it")
        })
}

/// Reads the catalog parts `parts` reads of `local` (D6): `onetimeproducts.list` for products,
/// `subscriptions.list` for subscriptions and then the offers of every base plan of each
/// subscription. Every list asks for 1000 items a page and follows its pages up to
/// [`PAGE_LIMIT`].
///
/// # Errors
///
/// Fails in the `account` stage when Google refuses a read or lists an item without its ID.
pub fn read_catalog(play: &Play, package: &str, parts: &Parts, local: &PlayDir) -> Result<Catalog> {
    let mut catalog = Catalog::default();
    if parts.reads(Part::Products, local) {
        let params = onetimeproducts::ListParams {
            page_size: Some(PAGE_SIZE),
            ..onetimeproducts::ListParams::default()
        };
        for page in play.all(onetimeproducts::list(package, &params)?, PAGE_LIMIT)? {
            for product in page.one_time_products.unwrap_or_default() {
                let product = as_json(&product)?;
                let id = id_of(&product, "productId", "one-time product")?;
                catalog.products.insert(id, product);
            }
        }
    }
    if parts.reads(Part::Subscriptions, local) {
        let params = subscriptions::ListParams {
            page_size: Some(PAGE_SIZE),
            ..subscriptions::ListParams::default()
        };
        for page in play.all(subscriptions::list(package, &params)?, PAGE_LIMIT)? {
            for subscription in page.subscriptions.unwrap_or_default() {
                let subscription = as_json(&subscription)?;
                let id = id_of(&subscription, "productId", "subscription")?;
                catalog.subscriptions.insert(id, subscription);
            }
        }
        let params = offers::ListParams {
            page_size: Some(PAGE_SIZE),
            ..offers::ListParams::default()
        };
        for id in catalog.subscriptions.keys() {
            let call = offers::list(package, id, EVERY_BASE_PLAN, &params)?;
            for page in play.all(call, PAGE_LIMIT)? {
                for offer in page.subscription_offers.unwrap_or_default() {
                    let offer = as_json(&offer)?;
                    let base_plan = id_of(&offer, "basePlanId", "subscription offer")?;
                    catalog
                        .offers
                        .entry((id.clone(), base_plan))
                        .or_default()
                        .push(offer);
                }
            }
        }
    }
    Ok(catalog)
}

#[cfg(test)]
#[path = "read_test.rs"]
mod tests;
