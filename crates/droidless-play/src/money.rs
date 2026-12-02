//! Prices as text and catalog files against the pinned schemas: Google's `Money` as `4.99 USD`,
//! a file's value as Google's wire JSON and back, and a purchase token left out of what is shown.

use serde_json::{Map, Value};

use crate::call::FieldShape;
use crate::generated::shapes::SHAPES;

/// The schema whose values a file holds as text.
const MONEY: &str = "Money";
const MONEY_KEYS: [&str; 3] = ["currencyCode", "units", "nanos"];
const MAX_UNITS_DIGITS: usize = 18;
const MAX_DECIMALS: usize = 9;

/// A key or value of a catalog file that does not fit the schema, at its path in M3's form
/// (`basePlans[].regionalConfigs[].price`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeProblem {
    pub path: String,
    pub reason: String,
}

/// `4.99 USD` as Google's Money: `{"currencyCode":"USD","units":"4","nanos":990000000}`, with
/// `nanos` left out when the amount is whole. The text is
/// `^(0|[1-9][0-9]{0,17})(\.[0-9]{1,9})? [A-Z]{3}$`; the error is the reason, unworded.
pub fn parse_money(text: &str) -> std::result::Result<Value, String> {
    let (amount, code) = text
        .split_once(' ')
        .ok_or_else(|| "no currency code".to_string())?;
    if code.len() != 3 || !code.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err("the currency code is not three upper-case letters".to_string());
    }
    let (units, fraction) = match amount.split_once('.') {
        Some((units, fraction)) => (units, Some(fraction)),
        None => (amount, None),
    };
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if !digits(units)
        || units.len() > MAX_UNITS_DIGITS
        || (units.len() > 1 && units.starts_with('0'))
    {
        return Err("the amount is not a plain decimal".to_string());
    }
    let mut money = Map::new();
    money.insert("currencyCode".to_string(), Value::from(code));
    money.insert("units".to_string(), Value::from(units));
    if let Some(fraction) = fraction {
        if !digits(fraction) {
            return Err("the decimals are not digits".to_string());
        }
        if fraction.len() > MAX_DECIMALS {
            return Err("the amount has more than nine decimals".to_string());
        }
        let nanos: u32 = format!("{fraction:0<9}")
            .parse()
            .map_err(|_| "the decimals are not a number".to_string())?;
        if nanos != 0 {
            money.insert("nanos".to_string(), Value::from(nanos));
        }
    }
    Ok(Value::Object(money))
}

/// Google's Money (`units` a string or a number, `nanos` absent as 0) as `4.99 USD`: the shortest
/// decimal with at least two decimals when there is a fraction, none when the amount is whole.
/// `None` when the value is not a Money droidless writes: a negative amount, a lower-case code,
/// nanos outside 0..1e9.
#[must_use]
pub fn money_text(value: &Value) -> Option<String> {
    let object = value.as_object()?;
    let code = object.get("currencyCode")?.as_str()?;
    if code.len() != 3 || !code.bytes().all(|b| b.is_ascii_uppercase()) {
        return None;
    }
    let units = match object.get("units") {
        None => "0".to_string(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.as_u64()?.to_string(),
        Some(_) => return None,
    };
    if units.is_empty()
        || units.len() > MAX_UNITS_DIGITS
        || !units.bytes().all(|b| b.is_ascii_digit())
        || (units.len() > 1 && units.starts_with('0'))
    {
        return None;
    }
    let nanos = match object.get("nanos") {
        None => 0,
        Some(number) => number.as_u64().filter(|n| *n < 1_000_000_000)?,
    };
    if nanos == 0 {
        return Some(format!("{units} {code}"));
    }
    let decimals = format!("{nanos:09}");
    let decimals = decimals.trim_end_matches('0');
    let decimals = format!("{decimals:0<2}");
    Some(format!("{units}.{decimals} {code}"))
}

/// A file's value as Google's wire JSON for `schema`: price text becomes Money where the schema
/// says Money (a Money written out is kept). A key the schema lacks, and a value of the wrong
/// kind for an object or a list, is a problem; the key of an unknown field is left out of the
/// result. `extra` names the keys droidless adds at the top (`regionsVersion`), which are left
/// out and are not problems. A schema the pin does not list is passed through.
#[must_use]
pub fn to_wire(schema: &str, value: &Value, extra: &[&str]) -> (Value, Vec<ShapeProblem>) {
    let mut problems = Vec::new();
    let wire = wire_object(schema, value, "", extra, &mut problems);
    (wire, problems)
}

/// Google's JSON as a file holds it: Money as `4.99 USD`; nothing else changes.
#[must_use]
pub fn from_wire(schema: &str, value: &Value) -> Value {
    file_object(schema, value)
}

/// `value` with every string under a secret-named key, at any depth, replaced by `<redacted>`:
/// the purchase tokens of an order, a purchase or a voided purchase.
#[must_use]
pub fn redacted(mut value: Value) -> Value {
    droidless_http::redact_where(&mut value, droidless_http::is_secret_field);
    value
}

fn fields_of(schema: &str) -> Option<&'static [(&'static str, FieldShape)]> {
    SHAPES
        .iter()
        .find(|(name, _)| *name == schema)
        .map(|(_, fields)| *fields)
}

fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_string()
    } else {
        format!("{path}.{key}")
    }
}

fn problem(problems: &mut Vec<ShapeProblem>, path: &str, reason: &str) {
    problems.push(ShapeProblem {
        path: path.to_string(),
        reason: reason.to_string(),
    });
}

fn wire_object(
    schema: &str,
    value: &Value,
    path: &str,
    extra: &[&str],
    problems: &mut Vec<ShapeProblem>,
) -> Value {
    if schema == MONEY {
        return wire_money(value, path, problems);
    }
    let Some(fields) = fields_of(schema) else {
        return value.clone();
    };
    let Some(object) = value.as_object() else {
        problem(problems, path, "should be a mapping");
        return value.clone();
    };
    let mut wire = Map::new();
    for (key, inner) in object {
        if extra.contains(&key.as_str()) {
            continue;
        }
        let at = join(path, key);
        match fields.iter().find(|(name, _)| name == key) {
            None => problem(problems, &at, &format!("is not a field of {schema}")),
            Some((_, shape)) => {
                wire.insert(key.clone(), wire_shape(shape, inner, &at, problems));
            }
        }
    }
    Value::Object(wire)
}

fn wire_shape(
    shape: &FieldShape,
    value: &Value,
    path: &str,
    problems: &mut Vec<ShapeProblem>,
) -> Value {
    match shape {
        FieldShape::Value => value.clone(),
        FieldShape::Object(schema) => wire_object(schema, value, path, &[], problems),
        FieldShape::Array(element) => match value.as_array() {
            Some(items) => Value::Array(
                items
                    .iter()
                    .map(|item| wire_shape(element, item, &format!("{path}[]"), problems))
                    .collect(),
            ),
            None => {
                problem(problems, path, "should be a list");
                value.clone()
            }
        },
        FieldShape::Map(entry) => match value.as_object() {
            Some(map) => Value::Object(
                map.iter()
                    .map(|(key, item)| {
                        (
                            key.clone(),
                            wire_shape(entry, item, &format!("{path}{{}}"), problems),
                        )
                    })
                    .collect(),
            ),
            None => {
                problem(problems, path, "should be a mapping");
                value.clone()
            }
        },
    }
}

fn wire_money(value: &Value, path: &str, problems: &mut Vec<ShapeProblem>) -> Value {
    let parsed = match value {
        Value::String(text) => parse_money(text).ok(),
        // Written in full.
        Value::Object(object) => {
            for key in object
                .keys()
                .filter(|key| !MONEY_KEYS.contains(&key.as_str()))
            {
                problem(problems, &join(path, key), "is not a field of Money");
            }
            // The canonical form: `units` a string, `nanos` absent when 0.
            money_text(value).and_then(|text| parse_money(&text).ok())
        }
        _ => None,
    };
    parsed.unwrap_or_else(|| {
        problem(
            problems,
            path,
            "is not a price droidless reads — write it as 4.99 USD",
        );
        value.clone()
    })
}

// A Money `money_text` refuses (a negative amount, 19-digit units) stays an object here, and a
// later `to_wire` flags it as not a price: Play's own odd value is reported, not rewritten.
fn file_object(schema: &str, value: &Value) -> Value {
    if schema == MONEY {
        return money_text(value).map_or_else(|| value.clone(), Value::String);
    }
    let (Some(fields), Some(object)) = (fields_of(schema), value.as_object()) else {
        return value.clone();
    };
    Value::Object(
        object
            .iter()
            .map(|(key, inner)| {
                let shown = match fields.iter().find(|(name, _)| name == key) {
                    Some((_, shape)) => file_shape(shape, inner),
                    None => inner.clone(),
                };
                (key.clone(), shown)
            })
            .collect(),
    )
}

fn file_shape(shape: &FieldShape, value: &Value) -> Value {
    match (shape, value) {
        (FieldShape::Object(schema), _) => file_object(schema, value),
        (FieldShape::Array(element), Value::Array(items)) => {
            Value::Array(items.iter().map(|item| file_shape(element, item)).collect())
        }
        (FieldShape::Map(entry), Value::Object(map)) => Value::Object(
            map.iter()
                .map(|(key, item)| (key.clone(), file_shape(entry, item)))
                .collect(),
        ),
        _ => value.clone(),
    }
}

#[cfg(test)]
#[path = "money_test.rs"]
mod tests;
