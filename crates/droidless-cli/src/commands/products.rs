//! `droidless products …`: the one-time products of an app, read and changed on Play at once.

use droidless_core::{Error, Result, Stage};
use droidless_manifest::Part;
use droidless_play::PAGE_LIMIT;
use droidless_play::generated::monetization::onetimeproducts::{self, purchase_options};
use droidless_play::types::{
    ActivatePurchaseOptionRequest, BatchUpdatePurchaseOptionStatesRequest,
    DeactivatePurchaseOptionRequest, UpdatePurchaseOptionStateRequest,
};
use serde_json::{Value, json};

use super::catalog::{self, Action, Change, Kind, Listed, Place};
use crate::cli::{ProductDelete, ProductId, ProductOptionChange};
use crate::context::Context;

/// The most products Google gives in one page of a list.
const PAGE_SIZE: i32 = 1000;

/// One line of a list: the product, its title and the states of its purchase options.
fn line(product: &Value) -> String {
    format!(
        "{}  {}  {}",
        catalog::text(product, "productId"),
        catalog::title(product),
        catalog::states(product, "purchaseOptions", "purchaseOptionId")
    )
}

/// `droidless products list`: every one-time product of the app.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, and in the `account` stage when Google
/// refuses a page.
pub(crate) fn list(context: &mut Context<'_>) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let params = onetimeproducts::ListParams {
        page_size: Some(PAGE_SIZE),
        ..onetimeproducts::ListParams::default()
    };
    let call = onetimeproducts::list(&app, &params)?;
    let mut found = Vec::new();
    for page in context.play()?.all(call, PAGE_LIMIT)? {
        for product in page.one_time_products.unwrap_or_default() {
            found.push(serde_json::to_value(&product).map_err(|_| unreadable())?);
        }
    }
    let human = if found.is_empty() {
        "No one-time products found.".to_owned()
    } else {
        found.iter().map(line).collect::<Vec<_>>().join("\n")
    };
    context
        .ui
        .result(&human, &json!({"packageName": app, "products": found}))
}

/// The error for a product Play listed that cannot be written as JSON.
fn unreadable() -> Error {
    Error::new(
        Stage::Run,
        "a product Play listed could not be read as JSON",
    )
    .with_fix("report this as a bug")
}

/// `droidless products show`: one one-time product as Google sends it.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or product ID, and in the `account` stage
/// when Google refuses the read or has no such product.
pub(crate) fn show(context: &mut Context<'_>, args: &ProductId) -> Result<()> {
    let id = catalog::check(Kind::Product, &args.id)?;
    let app = context.require_app()?.to_owned();
    let product = context
        .play()?
        .call_value(onetimeproducts::get(&app, id)?)?;
    context.ui.result(
        &line(&product),
        &json!({"packageName": app, "product": product}),
    )
}

/// `droidless products activate` and `deactivate`: one purchase option's state, through one
/// batch state update. Deactivating asks first; nothing is sent under `--dry-run`.
fn set_state(context: &mut Context<'_>, args: &ProductOptionChange, action: Action) -> Result<()> {
    let id = catalog::check(Kind::Product, &args.product.id)?;
    let option = catalog::check(Kind::PurchaseOption, &args.option)?;
    let app = context.require_app()?.to_owned();
    let (package, product, purchase_option) = (
        Some(app.clone()),
        Some(id.to_owned()),
        Some(option.to_owned()),
    );
    let request = if action == Action::Activate {
        UpdatePurchaseOptionStateRequest {
            activate_purchase_option_request: Some(ActivatePurchaseOptionRequest {
                package_name: package,
                product_id: product,
                purchase_option_id: purchase_option,
                ..ActivatePurchaseOptionRequest::default()
            }),
            ..UpdatePurchaseOptionStateRequest::default()
        }
    } else {
        UpdatePurchaseOptionStateRequest {
            deactivate_purchase_option_request: Some(DeactivatePurchaseOptionRequest {
                package_name: package,
                product_id: product,
                purchase_option_id: purchase_option,
                ..DeactivatePurchaseOptionRequest::default()
            }),
            ..UpdatePurchaseOptionStateRequest::default()
        }
    };
    let body = BatchUpdatePurchaseOptionStatesRequest {
        requests: Some(vec![request]),
        ..BatchUpdatePurchaseOptionStatesRequest::default()
    };
    let question = (action == Action::Deactivate).then(|| {
        format!("Deactivate purchase option {option} of {id}? New buyers then cannot buy it.")
    });
    let call = purchase_options::batch_update_states(&app, id, &body)?;
    let change = Change {
        action,
        subject: format!("purchase option {option} of {id}"),
        question,
        dry_run: args.dry.dry_run,
        listed: Some(Listed {
            part: Part::Products,
            product: id.to_owned(),
            place: Place::Array {
                key: "purchaseOptions",
                id_key: "purchaseOptionId",
            },
            id: option.to_owned(),
        }),
        call,
    };
    catalog::apply(context, &app, change)
}

/// `droidless products activate`: makes a purchase option available to buyers.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, product ID or purchase option ID, and in
/// the `account` stage when Google refuses the update.
pub(crate) fn activate(context: &mut Context<'_>, args: &ProductOptionChange) -> Result<()> {
    set_state(context, args, Action::Activate)
}

/// `droidless products deactivate`: makes a purchase option unavailable to new buyers, after a
/// question.
///
/// # Errors
///
/// Fails as `activate` does, and in the `input` stage when the question cannot be asked.
pub(crate) fn deactivate(context: &mut Context<'_>, args: &ProductOptionChange) -> Result<()> {
    set_state(context, args, Action::Deactivate)
}

/// `droidless products delete`: deletes a one-time product, after a question.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or product ID, in the `input` stage when the
/// question cannot be asked, and in the `account` stage when Google refuses the deletion.
pub(crate) fn delete(context: &mut Context<'_>, args: &ProductDelete) -> Result<()> {
    let id = catalog::check(Kind::Product, &args.product.id)?;
    let app = context.require_app()?.to_owned();
    let call = onetimeproducts::delete(&app, id, &onetimeproducts::DeleteParams::default())?;
    let change = Change {
        action: Action::Delete,
        subject: format!("one-time product {id}"),
        question: Some(format!(
            "Delete one-time product {id}? It cannot be undone."
        )),
        dry_run: args.dry.dry_run,
        listed: None,
        call,
    };
    catalog::apply(context, &app, change)
}

#[cfg(test)]
#[path = "products_test.rs"]
mod tests;
