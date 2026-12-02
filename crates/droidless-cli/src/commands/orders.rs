//! `droidless orders …`: the orders of an app, read and refunded (D13, D15).

use droidless_core::{Error, Result, Stage, quoted};
use droidless_play::generated::orders::{self, BatchgetParams, RefundParams};
use droidless_play::{money_text, redacted};
use serde_json::{Value, json};

use super::purchases::financial;
use crate::cli::{OrderIds, OrderRefund};
use crate::context::Context;

/// The most orders Google reads in one request.
const MAX_ORDERS: usize = 1000;

/// The longest order ID.
const MAX_ID: usize = 100;

/// How much of a typed ID an error shows.
const MAX_SHOWN: usize = 60;

/// What a line prints for a value Google leaves out.
const NONE: &str = "-";

/// `id` when it can be an order ID, so no path of a call is built from anything else.
fn check(id: &str) -> Result<&str> {
    let fits = !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'));
    if fits {
        return Ok(id);
    }
    Err(Error::new(
        Stage::Usage,
        format!("{} is not an order ID", quoted(id, MAX_SHOWN)),
    )
    .with_fix("pass an ID such as GPA.1234-5678-9012-34567"))
}

/// `droidless orders show`: orders as Google sends them, one by `orders.get` and more by
/// `orders.batchget`.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, with an ID that is not an order ID or
/// with more than 1000 of them, and in the `account` stage when Google refuses the read.
pub(crate) fn show(context: &mut Context<'_>, args: &OrderIds) -> Result<()> {
    let mut ids: Vec<&str> = Vec::new();
    for id in &args.ids {
        let id = check(id)?;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    if ids.len() > MAX_ORDERS {
        return Err(Error::new(
            Stage::Usage,
            format!("{} order IDs are more than Google reads at once", ids.len()),
        )
        .with_fix("pass at most 1000 order IDs to one command"));
    }
    let app = context.require_app()?.to_owned();
    let play = context.play()?;
    let found: Vec<Value> = if let [id] = ids.as_slice() {
        vec![play.call_value(orders::get(&app, id)?).map_err(financial)?]
    } else {
        let params = BatchgetParams {
            order_ids: Some(ids.iter().map(|id| (*id).to_owned()).collect()),
        };
        let answer = play
            .call_value(orders::batchget(&app, &params)?)
            .map_err(financial)?;
        match answer.get("orders") {
            Some(Value::Array(list)) => list.clone(),
            _ => Vec::new(),
        }
    };
    let found: Vec<Value> = found.into_iter().map(redacted).collect();
    let returned: Vec<&str> = found
        .iter()
        .filter_map(|order| order.get("orderId").and_then(Value::as_str))
        .collect();
    let missing: Vec<&str> = ids
        .iter()
        .copied()
        .filter(|id| !returned.contains(id))
        .collect();
    if !found.is_empty() && !missing.is_empty() {
        context.ui.message(&format!(
            "Google returned no order for {}.",
            missing.join(", ")
        ));
    }
    let human = if found.is_empty() {
        "No orders found.".to_owned()
    } else {
        found
            .iter()
            .map(|order| format!("{order:#}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    context
        .ui
        .result(&human, &json!({"packageName": app, "orders": found}))
}

/// `droidless orders refund`: asks first. Under `--dry-run` it reads the order and shows its
/// total and state.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or order ID, in the `input` stage when
/// the question cannot be asked, and in the `account` stage when Google refuses a call.
pub(crate) fn refund(context: &mut Context<'_>, args: &OrderRefund) -> Result<()> {
    let id = check(&args.id)?;
    let app = context.require_app()?.to_owned();
    let revoked = if args.revoke {
        " and revoke the purchased item"
    } else {
        ""
    };
    if args.dry.dry_run {
        let order = redacted(
            context
                .play()?
                .call_value(orders::get(&app, id)?)
                .map_err(financial)?,
        );
        let text = |key: &str| order.get(key).and_then(Value::as_str).map(str::to_owned);
        let total = order
            .get("total")
            .and_then(money_text)
            .unwrap_or_else(|| NONE.to_owned());
        let state = text("state").unwrap_or_else(|| NONE.to_owned());
        return context.ui.result(
            &format!("Would refund order {id}: {total}, {state}."),
            &json!({
                "packageName": app,
                "orderId": id,
                "action": "refund",
                "revoke": args.revoke,
                "changed": false,
                "dryRun": true,
                "total": total,
                "state": state,
                "order": order,
            }),
        );
    }
    let question = format!("Refund order {id}{revoked}? This cannot be undone.");
    let done = context.confirm(&question)?;
    if done {
        let params = RefundParams {
            revoke: args.revoke.then_some(true),
        };
        context
            .play()?
            .call_value(orders::refund(&app, id, &params)?)
            .map_err(financial)?;
    }
    let human = if done {
        format!(
            "Refunded order {id}{}.",
            if args.revoke {
                " and revoked the purchased item"
            } else {
                ""
            }
        )
    } else {
        format!("Kept order {id}.")
    };
    context.ui.result(
        &human,
        &json!({
            "packageName": app,
            "orderId": id,
            "action": "refund",
            "revoke": args.revoke,
            "changed": done,
            "dryRun": false,
        }),
    )
}

#[cfg(test)]
#[path = "orders_test.rs"]
mod tests;
