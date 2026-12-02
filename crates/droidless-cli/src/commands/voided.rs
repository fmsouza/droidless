//! `droidless voided list`: the purchases Google voided in the last 30 days (D15, D16).

use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{Error, Result, Stage, parse_date, quoted, rfc3339};
use droidless_play::PAGE_LIMIT;
use droidless_play::generated::purchases::voidedpurchases::{self, ListParams};
use droidless_play::redacted;
use serde_json::{Value, json};

use super::purchases::financial;
use crate::cli::VoidedList;
use crate::context::Context;

/// The most voided purchases Google gives in one page.
const PAGE_SIZE: u32 = 1000;

/// How far back Google keeps voided purchases.
const KEPT: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// The `type` of a list that holds subscription purchases too.
const WITH_SUBSCRIPTIONS: i32 = 1;

/// How much of a typed value an error shows.
const MAX_SHOWN: usize = 60;

/// What a line prints for a value Google leaves out.
const NONE: &str = "-";

/// The name Google's documentation gives a `voidedReason`.
fn reason(code: i64) -> String {
    match code {
        0 => "other".to_owned(),
        1 => "remorse".to_owned(),
        2 => "not_received".to_owned(),
        3 => "defective".to_owned(),
        4 => "accidental_purchase".to_owned(),
        5 => "fraud".to_owned(),
        6 => "friendly_fraud".to_owned(),
        7 => "chargeback".to_owned(),
        8 => "unacknowledged_purchase".to_owned(),
        other => other.to_string(),
    }
}

/// The name Google's documentation gives a `voidedSource`.
fn source(code: i64) -> String {
    match code {
        0 => "user".to_owned(),
        1 => "developer".to_owned(),
        2 => "google".to_owned(),
        other => other.to_string(),
    }
}

/// One line of the list: the order, when it was voided, why, by whom and how many.
fn line(purchase: &Value) -> String {
    let time = purchase
        .get("voidedTimeMillis")
        .and_then(Value::as_str)
        .and_then(|millis| millis.parse::<u64>().ok())
        .map_or_else(
            || NONE.to_owned(),
            |millis| rfc3339(UNIX_EPOCH + Duration::from_millis(millis)),
        );
    let named = |key: &str, name: fn(i64) -> String| {
        purchase
            .get(key)
            .and_then(Value::as_i64)
            .map_or_else(|| NONE.to_owned(), name)
    };
    let quantity = purchase
        .get("voidedQuantity")
        .and_then(Value::as_i64)
        .map_or_else(|| NONE.to_owned(), |count| count.to_string());
    format!(
        "{}  {time}  {}  {}  {quantity}",
        purchase
            .get("orderId")
            .and_then(Value::as_str)
            .unwrap_or(NONE),
        named("voidedReason", reason),
        named("voidedSource", source),
    )
}

/// `droidless voided list`.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or with a `--since` that is not a date or
/// is older than Google keeps, and in the `account` stage when Google refuses a page.
pub(crate) fn list(context: &mut Context<'_>, args: &VoidedList) -> Result<()> {
    let start_time = match &args.since {
        None => None,
        Some(text) => {
            let since = parse_date(text).ok_or_else(|| {
                Error::new(
                    Stage::Usage,
                    format!("{} is not a date", quoted(text, MAX_SHOWN)),
                )
                .with_fix("write it as YYYY-MM-DD")
            })?;
            let floor = context
                .seams
                .clock
                .now()
                .checked_sub(KEPT)
                .unwrap_or(UNIX_EPOCH);
            if since < floor {
                let day = rfc3339(floor).chars().take(10).collect::<String>();
                return Err(
                    Error::new(Stage::Usage, "Google keeps voided purchases for 30 days")
                        .with_fix(format!("pass a date after {day}")),
                );
            }
            since
                .duration_since(UNIX_EPOCH)
                .ok()
                .map(|elapsed| elapsed.as_millis().to_string())
        }
    };
    let app = context.require_app()?.to_owned();
    let params = ListParams {
        max_results: Some(PAGE_SIZE),
        start_time,
        r#type: args.subscriptions.then_some(WITH_SUBSCRIPTIONS),
        include_quantity_based_partial_refund: args.partial.then_some(true),
        ..ListParams::default()
    };
    let call = voidedpurchases::list(&app, &params)?;
    let mut found = Vec::new();
    for page in context.play()?.all(call, PAGE_LIMIT).map_err(financial)? {
        for purchase in page.voided_purchases.unwrap_or_default() {
            let value = serde_json::to_value(&purchase).map_err(|_| unreadable())?;
            found.push(redacted(value));
        }
    }
    let human = if found.is_empty() {
        "No voided purchases found.".to_owned()
    } else {
        found.iter().map(line).collect::<Vec<_>>().join("\n")
    };
    context.ui.result(
        &human,
        &json!({"packageName": app, "voidedPurchases": found}),
    )
}

/// The error for a voided purchase Play listed that cannot be written as JSON.
fn unreadable() -> Error {
    Error::new(
        Stage::Run,
        "a voided purchase Play listed could not be read as JSON",
    )
    .with_fix("report this as a bug")
}

#[cfg(test)]
#[path = "voided_test.rs"]
mod tests;
