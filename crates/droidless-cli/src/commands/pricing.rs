//! `droidless pricing …`: what Google works out about prices.

use droidless_core::{Error, Result, Stage, quoted};
use droidless_play::generated::monetization;
use droidless_play::types::{ConvertRegionPricesRequest, Money};
use droidless_play::{money_text, parse_money};
use serde_json::{Value, json};

use crate::cli::PricingConvert;
use crate::context::Context;

/// How much of a typed price an error shows.
const MAX_SHOWN: usize = 60;

/// What a line prints for a price Google leaves out.
const NONE: &str = "-";

/// `value` as price text, or `-`.
fn price(value: Option<&Value>) -> String {
    value
        .and_then(money_text)
        .unwrap_or_else(|| NONE.to_owned())
}

/// The lines of Google's conversion: one for each region, the prices of the other regions, and
/// the version of the regions.
fn lines(conversion: &Value) -> String {
    let mut lines: Vec<String> = conversion
        .get("convertedRegionPrices")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .map(|(region, converted)| {
            format!(
                "{region}  {}  (tax {})",
                price(converted.get("price")),
                price(converted.get("taxAmount"))
            )
        })
        .collect();
    if let Some(other) = conversion.get("convertedOtherRegionsPrice") {
        lines.push(format!(
            "other regions  {}  {}",
            price(other.get("usdPrice")),
            price(other.get("eurPrice"))
        ));
    }
    if lines.is_empty() {
        return "Google converted no regions.".to_owned();
    }
    let version = conversion
        .get("regionVersion")
        .and_then(|version| version.get("version"))
        .and_then(Value::as_str)
        .unwrap_or(NONE);
    lines.push(format!("regions version {version}"));
    lines.join("\n")
}

/// `droidless pricing convert`: one `convertRegionPrices` call for the price, which is tax
/// exclusive, and what it is in each region.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or with a price that is not
/// `<amount> <CURRENCY>`, and in the `account` stage when Google refuses the call.
pub(crate) fn convert(context: &mut Context<'_>, args: &PricingConvert) -> Result<()> {
    let text = format!("{} {}", args.amount, args.currency);
    let wire = parse_money(&text).map_err(|_| not_a_price(&text))?;
    let money: Money = serde_json::from_value(wire).map_err(|_| not_a_price(&text))?;
    let app = context.require_app()?.to_owned();
    let body = ConvertRegionPricesRequest {
        price: Some(money),
        product_tax_category_code: args.tax_category.clone(),
        ..ConvertRegionPricesRequest::default()
    };
    let conversion = context
        .play()?
        .call_value(monetization::convert_region_prices(&app, &body)?)?;
    context.ui.result(
        &lines(&conversion),
        &json!({"packageName": app, "conversion": conversion}),
    )
}

/// The refusal of a price droidless cannot read.
fn not_a_price(text: &str) -> Error {
    Error::new(
        Stage::Usage,
        format!("{} is not a price", quoted(text, MAX_SHOWN)),
    )
    .with_fix("write it as 4.99 USD")
}

#[cfg(test)]
#[path = "pricing_test.rs"]
mod tests;
