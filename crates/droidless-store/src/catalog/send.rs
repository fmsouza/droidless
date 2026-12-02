//! Sending the catalog's steps outside the edit, each body typed by Google's schema first (D7).

use droidless_core::{Error, Result, Stage, unquoted_reason};
use droidless_manifest::{PRODUCTS_DIR, SUBSCRIPTIONS_DIR};
use droidless_play::Play;
use droidless_play::generated::monetization::onetimeproducts::{self, purchase_options};
use droidless_play::generated::monetization::subscriptions;
use droidless_play::generated::monetization::subscriptions::base_plans::{self, offers};
use droidless_play::types::{
    ActivateBasePlanRequest, ActivatePurchaseOptionRequest, ActivateSubscriptionOfferRequest,
    BatchUpdatePurchaseOptionStatesRequest, DeactivateBasePlanRequest,
    DeactivatePurchaseOptionRequest, DeactivateSubscriptionOfferRequest, OneTimeProduct,
    Subscription, SubscriptionOffer, UpdatePurchaseOptionStateRequest,
};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::catalog::CatalogStep;
use crate::catalog::plan::{OFFER, PRODUCT, SUBSCRIPTION};

/// A patch body as the generated type it is sent as.
enum Typed {
    Product(Box<OneTimeProduct>),
    Subscription(Box<Subscription>),
    Offer(Box<SubscriptionOffer>),
    /// A step that sends no resource.
    None,
}

/// `body`, the file `file` (under `play/`) merged over Play's, as Google's `schema`.
fn typed<T: DeserializeOwned>(body: &Value, schema: &str, file: &str) -> Result<T> {
    serde_json::from_value(body.clone()).map_err(|error| {
        Error::new(
            Stage::Listing,
            format!(
                "{}/{file} does not fit Google's {schema}: {}",
                droidless_manifest::PLAY_DIR,
                unquoted_reason(&error.to_string())
            ),
        )
        .with_fix("fix the file")
    })
}

fn type_step(step: &CatalogStep) -> Result<Typed> {
    Ok(match step {
        CatalogStep::PatchProduct { id, body, .. } => Typed::Product(Box::new(typed(
            body,
            PRODUCT,
            &format!("{PRODUCTS_DIR}/{id}.yml"),
        )?)),
        CatalogStep::PatchSubscription { id, body, .. } => Typed::Subscription(Box::new(typed(
            body,
            SUBSCRIPTION,
            &format!("{SUBSCRIPTIONS_DIR}/{id}.yml"),
        )?)),
        CatalogStep::PatchOffer {
            subscription, body, ..
        } => Typed::Offer(Box::new(typed(
            body,
            OFFER,
            &format!("{SUBSCRIPTIONS_DIR}/{subscription}.yml"),
        )?)),
        _ => Typed::None,
    })
}

/// Types every patch body of `steps` as the generated type it is sent as, so a file that does
/// not fit Google's schema is refused before anything is sent.
///
/// # Errors
///
/// Fails in the `listing` stage with `play/<file> does not fit Google's <Schema>: <reason>`,
/// the reason without the value.
pub(crate) fn check_bodies(steps: &[CatalogStep]) -> Result<()> {
    for step in steps {
        type_step(step)?;
    }
    Ok(())
}

/// Sends `steps` in their order, each body typed first, and gives how many were sent (D7).
/// `latencyTolerance` is left to Google's default.
///
/// # Errors
///
/// Fails as [`check_bodies`] does before any request, and with Google's refusal of a request;
/// after `n > 0` requests went through, the cause says `after <n> catalog change(s) were sent`
/// (pre-flight 21).
pub(crate) fn send_catalog(play: &Play, package: &str, steps: &[CatalogStep]) -> Result<usize> {
    let typed: Vec<Typed> = steps.iter().map(type_step).collect::<Result<_>>()?;
    let mut sent = 0_usize;
    for (step, body) in steps.iter().zip(typed) {
        send_one(play, package, step, body).map_err(|error| after(error, sent))?;
        sent = sent.saturating_add(1);
    }
    Ok(sent)
}

/// `error` with its cause saying how many catalog changes went through before it.
fn after(error: Error, sent: usize) -> Error {
    if sent == 0 {
        return error;
    }
    let mut again = Error::new(
        error.stage(),
        format!(
            "{}, after {sent} catalog change(s) were sent",
            error.cause()
        ),
    );
    if let Some(fix) = error.fix() {
        again = again.with_fix(fix);
    }
    if let Some(status) = error.status() {
        again = again.with_status(status);
    }
    again
}

fn not_typed() -> Error {
    Error::new(Stage::Run, "a catalog step lost its body").with_fix("report this as a bug")
}

fn send_one(play: &Play, package: &str, step: &CatalogStep, body: Typed) -> Result<()> {
    match step {
        CatalogStep::PatchProduct {
            id,
            mask,
            regions_version,
            ..
        } => {
            let Typed::Product(body) = body else {
                return Err(not_typed());
            };
            let params = onetimeproducts::PatchParams {
                allow_missing: Some(true),
                latency_tolerance: None,
                regions_version_version: Some(regions_version.clone()),
                update_mask: mask.clone(),
            };
            play.call(onetimeproducts::patch(package, id, &body, &params)?)?;
        }
        CatalogStep::ProductStates {
            id,
            activate,
            deactivate,
        } => {
            let ids = |option: &String| (package.to_string(), id.clone(), option.clone());
            let requests = activate
                .iter()
                .map(|option| {
                    let (package_name, product_id, purchase_option_id) = ids(option);
                    UpdatePurchaseOptionStateRequest {
                        activate_purchase_option_request: Some(ActivatePurchaseOptionRequest {
                            package_name: Some(package_name),
                            product_id: Some(product_id),
                            purchase_option_id: Some(purchase_option_id),
                            ..ActivatePurchaseOptionRequest::default()
                        }),
                        ..UpdatePurchaseOptionStateRequest::default()
                    }
                })
                .chain(deactivate.iter().map(|option| {
                    let (package_name, product_id, purchase_option_id) = ids(option);
                    UpdatePurchaseOptionStateRequest {
                        deactivate_purchase_option_request: Some(DeactivatePurchaseOptionRequest {
                            package_name: Some(package_name),
                            product_id: Some(product_id),
                            purchase_option_id: Some(purchase_option_id),
                            ..DeactivatePurchaseOptionRequest::default()
                        }),
                        ..UpdatePurchaseOptionStateRequest::default()
                    }
                }))
                .collect();
            let body = BatchUpdatePurchaseOptionStatesRequest {
                requests: Some(requests),
                ..BatchUpdatePurchaseOptionStatesRequest::default()
            };
            play.call(purchase_options::batch_update_states(package, id, &body)?)?;
        }
        CatalogStep::PatchSubscription {
            id,
            mask,
            regions_version,
            ..
        } => {
            let Typed::Subscription(body) = body else {
                return Err(not_typed());
            };
            let params = subscriptions::PatchParams {
                allow_missing: Some(true),
                latency_tolerance: None,
                regions_version_version: Some(regions_version.clone()),
                update_mask: mask.clone(),
            };
            play.call(subscriptions::patch(package, id, &body, &params)?)?;
        }
        CatalogStep::PatchOffer {
            subscription,
            base_plan,
            offer,
            mask,
            regions_version,
            ..
        } => {
            let Typed::Offer(body) = body else {
                return Err(not_typed());
            };
            let params = offers::PatchParams {
                allow_missing: Some(true),
                latency_tolerance: None,
                regions_version_version: Some(regions_version.clone()),
                update_mask: mask.clone(),
            };
            play.call(offers::patch(
                package,
                subscription,
                base_plan,
                offer,
                &body,
                &params,
            )?)?;
        }
        CatalogStep::BasePlanState {
            subscription,
            base_plan,
            activate,
        } => {
            let (package_name, product_id, base_plan_id) = (
                Some(package.to_string()),
                Some(subscription.clone()),
                Some(base_plan.clone()),
            );
            if *activate {
                let body = ActivateBasePlanRequest {
                    package_name,
                    product_id,
                    base_plan_id,
                    ..ActivateBasePlanRequest::default()
                };
                play.call(base_plans::activate(
                    package,
                    subscription,
                    base_plan,
                    &body,
                )?)?;
            } else {
                let body = DeactivateBasePlanRequest {
                    package_name,
                    product_id,
                    base_plan_id,
                    ..DeactivateBasePlanRequest::default()
                };
                play.call(base_plans::deactivate(
                    package,
                    subscription,
                    base_plan,
                    &body,
                )?)?;
            }
        }
        CatalogStep::OfferState {
            subscription,
            base_plan,
            offer,
            activate,
        } => {
            let (package_name, product_id, base_plan_id, offer_id) = (
                Some(package.to_string()),
                Some(subscription.clone()),
                Some(base_plan.clone()),
                Some(offer.clone()),
            );
            if *activate {
                let body = ActivateSubscriptionOfferRequest {
                    package_name,
                    product_id,
                    base_plan_id,
                    offer_id,
                    ..ActivateSubscriptionOfferRequest::default()
                };
                play.call(offers::activate(
                    package,
                    subscription,
                    base_plan,
                    offer,
                    &body,
                )?)?;
            } else {
                let body = DeactivateSubscriptionOfferRequest {
                    package_name,
                    product_id,
                    base_plan_id,
                    offer_id,
                    ..DeactivateSubscriptionOfferRequest::default()
                };
                play.call(offers::deactivate(
                    package,
                    subscription,
                    base_plan,
                    offer,
                    &body,
                )?)?;
            }
        }
        CatalogStep::DeleteOffer {
            subscription,
            base_plan,
            offer,
        } => {
            play.call(offers::delete(package, subscription, base_plan, offer)?)?;
        }
        CatalogStep::DeleteBasePlan {
            subscription,
            base_plan,
        } => {
            play.call(base_plans::delete(package, subscription, base_plan)?)?;
        }
        CatalogStep::DeleteSubscription { id } => {
            play.call(subscriptions::delete(package, id)?)?;
        }
        CatalogStep::DeleteProduct { id } => {
            let params = onetimeproducts::DeleteParams::default();
            play.call(onetimeproducts::delete(package, id, &params)?)?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "send_test.rs"]
mod tests;
