//! `droidless subscriptions …`: the subscriptions of an app and their base plans, read and
//! changed on Play at once.

use droidless_core::{Error, Result, Stage};
use droidless_manifest::Part;
use droidless_play::PAGE_LIMIT;
use droidless_play::generated::monetization::subscriptions::{self, base_plans};
use droidless_play::types::{ActivateBasePlanRequest, DeactivateBasePlanRequest};
use serde_json::{Value, json};

use super::catalog::{self, Action, Change, Kind, Listed, Place};
use crate::cli::{BasePlanChange, SubscriptionDelete, SubscriptionId};
use crate::context::Context;

/// The most subscriptions Google gives in one page of a list.
const PAGE_SIZE: i32 = 1000;

/// One line of a list: the subscription, its title and the states of its base plans.
fn line(subscription: &Value) -> String {
    format!(
        "{}  {}  {}",
        catalog::text(subscription, "productId"),
        catalog::title(subscription),
        catalog::states(subscription, "basePlans", "basePlanId")
    )
}

/// `droidless subscriptions list`: every subscription of the app.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, and in the `account` stage when Google
/// refuses a page.
pub(crate) fn list(context: &mut Context<'_>) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let params = subscriptions::ListParams {
        page_size: Some(PAGE_SIZE),
        ..subscriptions::ListParams::default()
    };
    let call = subscriptions::list(&app, &params)?;
    let mut found = Vec::new();
    for page in context.play()?.all(call, PAGE_LIMIT)? {
        for subscription in page.subscriptions.unwrap_or_default() {
            found.push(serde_json::to_value(&subscription).map_err(|_| unreadable())?);
        }
    }
    let human = if found.is_empty() {
        "No subscriptions found.".to_owned()
    } else {
        found.iter().map(line).collect::<Vec<_>>().join("\n")
    };
    context
        .ui
        .result(&human, &json!({"packageName": app, "subscriptions": found}))
}

/// The error for a subscription Play listed that cannot be written as JSON.
fn unreadable() -> Error {
    Error::new(
        Stage::Run,
        "a subscription Play listed could not be read as JSON",
    )
    .with_fix("report this as a bug")
}

/// `droidless subscriptions show`: one subscription as Google sends it.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or subscription ID, and in the `account`
/// stage when Google refuses the read or has no such subscription.
pub(crate) fn show(context: &mut Context<'_>, args: &SubscriptionId) -> Result<()> {
    let id = catalog::check(Kind::Subscription, &args.id)?;
    let app = context.require_app()?.to_owned();
    let subscription = context.play()?.call_value(subscriptions::get(&app, id)?)?;
    context.ui.result(
        &line(&subscription),
        &json!({"packageName": app, "subscription": subscription}),
    )
}

/// `droidless subscriptions activate` and `deactivate`: one base plan's state. Deactivating asks
/// first; nothing is sent under `--dry-run`.
fn set_state(context: &mut Context<'_>, args: &BasePlanChange, action: Action) -> Result<()> {
    let id = catalog::check(Kind::Subscription, &args.subscription.id)?;
    let base_plan = catalog::check(Kind::BasePlan, &args.base_plan)?;
    let app = context.require_app()?.to_owned();
    let (package, product, plan) = (
        Some(app.clone()),
        Some(id.to_owned()),
        Some(base_plan.to_owned()),
    );
    let call = if action == Action::Activate {
        let body = ActivateBasePlanRequest {
            package_name: package,
            product_id: product,
            base_plan_id: plan,
            ..ActivateBasePlanRequest::default()
        };
        base_plans::activate(&app, id, base_plan, &body)?
    } else {
        let body = DeactivateBasePlanRequest {
            package_name: package,
            product_id: product,
            base_plan_id: plan,
            ..DeactivateBasePlanRequest::default()
        };
        base_plans::deactivate(&app, id, base_plan, &body)?
    };
    let question = (action == Action::Deactivate).then(|| {
        format!("Deactivate base plan {base_plan} of {id}? New subscribers then cannot buy it.")
    });
    let change = Change {
        action,
        subject: format!("base plan {base_plan} of {id}"),
        question,
        dry_run: args.dry.dry_run,
        listed: Some(Listed {
            part: Part::Subscriptions,
            product: id.to_owned(),
            place: Place::Array {
                key: "basePlans",
                id_key: "basePlanId",
            },
            id: base_plan.to_owned(),
        }),
        call,
    };
    catalog::apply(context, &app, change)
}

/// `droidless subscriptions activate`: makes a base plan available to new subscribers.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, subscription ID or base plan ID, and in
/// the `account` stage when Google refuses the call.
pub(crate) fn activate(context: &mut Context<'_>, args: &BasePlanChange) -> Result<()> {
    set_state(context, args, Action::Activate)
}

/// `droidless subscriptions deactivate`: makes a base plan unavailable to new subscribers, after a
/// question.
///
/// # Errors
///
/// Fails as `activate` does, and in the `input` stage when the question cannot be asked.
pub(crate) fn deactivate(context: &mut Context<'_>, args: &BasePlanChange) -> Result<()> {
    set_state(context, args, Action::Deactivate)
}

/// `droidless subscriptions delete`: deletes a subscription, after a question. Google allows it
/// only when no base plan was ever published, and says so otherwise.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or subscription ID, in the `input` stage
/// when the question cannot be asked, and in the `account` stage when Google refuses the deletion.
pub(crate) fn delete(context: &mut Context<'_>, args: &SubscriptionDelete) -> Result<()> {
    let id = catalog::check(Kind::Subscription, &args.subscription.id)?;
    let app = context.require_app()?.to_owned();
    let call = subscriptions::delete(&app, id)?;
    let change = Change {
        action: Action::Delete,
        subject: format!("subscription {id}"),
        question: Some(format!(
            "Delete subscription {id}? Google allows it only if no base plan was ever published, and it cannot be undone."
        )),
        dry_run: args.dry.dry_run,
        listed: None,
        call,
    };
    catalog::apply(context, &app, change)
}

#[cfg(test)]
#[path = "subscriptions_test.rs"]
mod tests;
