//! `droidless offers …`: the offers of a subscription's base plans, read and changed on Play at
//! once.

use droidless_core::{Error, Result, Stage};
use droidless_manifest::Part;
use droidless_play::PAGE_LIMIT;
use droidless_play::generated::monetization::subscriptions::base_plans::offers;
use droidless_play::types::{ActivateSubscriptionOfferRequest, DeactivateSubscriptionOfferRequest};
use serde_json::{Value, json};

use super::catalog::{self, Action, Change, Kind, Listed, Place};
use crate::cli::{OfferChange, OfferTarget, OffersList};
use crate::context::Context;

/// The most offers Google gives in one page of a list.
const PAGE_SIZE: i32 = 1000;

/// One line of a list: the subscription, the base plan, the offer and its state.
fn line(offer: &Value) -> String {
    format!(
        "{}  {}  {}  {}",
        catalog::text(offer, "productId"),
        catalog::text(offer, "basePlanId"),
        catalog::text(offer, "offerId"),
        catalog::state(offer)
    )
}

/// `droidless offers list`: the offers of a subscription, of one base plan or of every one.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, subscription ID or base plan ID, and in
/// the `account` stage when Google refuses a page.
pub(crate) fn list(context: &mut Context<'_>, args: &OffersList) -> Result<()> {
    let subscription = catalog::check(Kind::Subscription, &args.subscription)?;
    let base_plan = catalog::check_base_plan_or_every(&args.base_plan)?;
    let app = context.require_app()?.to_owned();
    let params = offers::ListParams {
        page_size: Some(PAGE_SIZE),
        ..offers::ListParams::default()
    };
    let call = offers::list(&app, subscription, base_plan, &params)?;
    let mut found = Vec::new();
    for page in context.play()?.all(call, PAGE_LIMIT)? {
        for offer in page.subscription_offers.unwrap_or_default() {
            found.push(serde_json::to_value(&offer).map_err(|_| {
                Error::new(Stage::Run, "an offer Play listed could not be read as JSON")
                    .with_fix("report this as a bug")
            })?);
        }
    }
    let human = if found.is_empty() {
        "No offers found.".to_owned()
    } else {
        found.iter().map(line).collect::<Vec<_>>().join("\n")
    };
    context
        .ui
        .result(&human, &json!({"packageName": app, "offers": found}))
}

/// The three IDs of an offer, checked: the subscription, the base plan and the offer.
fn ids(target: &OfferTarget) -> Result<(&str, &str, &str)> {
    Ok((
        catalog::check(Kind::Subscription, &target.subscription)?,
        catalog::check(Kind::BasePlan, &target.base_plan)?,
        catalog::check(Kind::Offer, &target.offer)?,
    ))
}

/// `droidless offers show`: one offer as Google sends it.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or ID, and in the `account` stage when
/// Google refuses the read or has no such offer.
pub(crate) fn show(context: &mut Context<'_>, args: &OfferTarget) -> Result<()> {
    let (subscription, base_plan, offer) = ids(args)?;
    let app = context.require_app()?.to_owned();
    let found = context
        .play()?
        .call_value(offers::get(&app, subscription, base_plan, offer)?)?;
    context
        .ui
        .result(&line(&found), &json!({"packageName": app, "offer": found}))
}

/// What `offers activate`, `deactivate` and `delete` do to an offer. Deactivating and deleting ask
/// first; nothing is sent under `--dry-run`.
fn change(context: &mut Context<'_>, args: &OfferChange, action: Action) -> Result<()> {
    let (subscription, base_plan, offer) = ids(&args.target)?;
    let app = context.require_app()?.to_owned();
    let (package, product, plan, id) = (
        Some(app.clone()),
        Some(subscription.to_owned()),
        Some(base_plan.to_owned()),
        Some(offer.to_owned()),
    );
    let at = format!("offer {offer} of base plan {base_plan} of {subscription}");
    let listed = Listed {
        part: Part::Subscriptions,
        product: subscription.to_owned(),
        place: Place::Offers(base_plan.to_owned()),
        id: offer.to_owned(),
    };
    let dry_run = args.dry.dry_run;
    match action {
        Action::Activate => {
            let body = ActivateSubscriptionOfferRequest {
                package_name: package,
                product_id: product,
                base_plan_id: plan,
                offer_id: id,
                ..ActivateSubscriptionOfferRequest::default()
            };
            let call = offers::activate(&app, subscription, base_plan, offer, &body)?;
            let question = None;
            let change = Change {
                action,
                subject: at,
                question,
                dry_run,
                listed: Some(listed),
                call,
            };
            catalog::apply(context, &app, change)
        }
        Action::Deactivate => {
            let body = DeactivateSubscriptionOfferRequest {
                package_name: package,
                product_id: product,
                base_plan_id: plan,
                offer_id: id,
                ..DeactivateSubscriptionOfferRequest::default()
            };
            let call = offers::deactivate(&app, subscription, base_plan, offer, &body)?;
            let question = Some(format!(
                "Deactivate {at}? New subscribers then cannot get it."
            ));
            let change = Change {
                action,
                subject: at,
                question,
                dry_run,
                listed: Some(listed),
                call,
            };
            catalog::apply(context, &app, change)
        }
        Action::Delete => {
            let call = offers::delete(&app, subscription, base_plan, offer)?;
            let question = Some(format!("Delete {at}? It cannot be undone."));
            let change = Change {
                action,
                subject: at,
                question,
                dry_run,
                listed: None,
                call,
            };
            catalog::apply(context, &app, change)
        }
    }
}

/// `droidless offers activate`: makes an offer available to new subscribers.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or ID, and in the `account` stage when
/// Google refuses the call.
pub(crate) fn activate(context: &mut Context<'_>, args: &OfferChange) -> Result<()> {
    change(context, args, Action::Activate)
}

/// `droidless offers deactivate`: makes an offer unavailable to new subscribers, after a question.
///
/// # Errors
///
/// Fails as `activate` does, and in the `input` stage when the question cannot be asked.
pub(crate) fn deactivate(context: &mut Context<'_>, args: &OfferChange) -> Result<()> {
    change(context, args, Action::Deactivate)
}

/// `droidless offers delete`: deletes an offer, after a question. Google allows it only for an
/// offer that was never published, and says so otherwise.
///
/// # Errors
///
/// Fails as `deactivate` does.
pub(crate) fn delete(context: &mut Context<'_>, args: &OfferChange) -> Result<()> {
    change(context, args, Action::Delete)
}

#[cfg(test)]
#[path = "offers_test.rs"]
mod tests;
