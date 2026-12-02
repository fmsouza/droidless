//! Whether Google's live discovery document differs from the pinned copy, and a Markdown summary
//! of how, naming the document. The `revision` and `etag` change on every publication, so they
//! are ignored.

use std::collections::BTreeSet;
use std::path::Path;

use droidless_core::{Error, Random, Result, Stage, fs};
use serde_json::{Map, Value};

const NEXT_STEP: &str =
    "Run just pin-api, review the diff of api/ and the generated code, and open a pull request.";

/// Compares the documents at `pinned` and `live`; when they differ, writes the summary to
/// `summary` and returns `true`.
pub(crate) fn compare_files(
    pinned: &Path,
    live: &Path,
    summary: &Path,
    random: &dyn Random,
) -> Result<bool> {
    let pinned = read(pinned)?;
    let live = read(live)?;
    match drift(&pinned, &live) {
        None => Ok(false),
        Some(text) => {
            fs::write_atomic(summary, text.as_bytes(), random)?;
            Ok(true)
        }
    }
}

fn read(path: &Path) -> Result<Value> {
    serde_json::from_slice(&fs::read(path)?).map_err(|error| {
        Error::new(
            Stage::Run,
            format!(
                "{} is not JSON (line {}, column {})",
                path.display(),
                error.line(),
                error.column()
            ),
        )
        .with_fix("fetch the document again")
    })
}

/// The Markdown summary of how `live` differs from `pinned`, or `None` when it does not, the
/// revision and etag aside.
fn drift(pinned: &Value, live: &Value) -> Option<String> {
    if strip(pinned) == strip(live) {
        return None;
    }
    let (old_methods, new_methods) = (method_ids(pinned), method_ids(live));
    let (old_schemas, new_schemas) = (schemas(pinned), schemas(live));
    let mut text = format!(
        "The Play API discovery document changed.\n\n- Document: `{}` `{}`\n- Pinned revision: `{}`\n- Live revision: `{}`\n",
        field(pinned, "name"),
        field(pinned, "version"),
        revision(pinned),
        revision(live)
    );
    list(
        &mut text,
        "Methods added",
        new_methods.difference(&old_methods).map(code),
    );
    list(
        &mut text,
        "Methods removed",
        old_methods.difference(&new_methods).map(code),
    );
    let old_names: BTreeSet<&String> = old_schemas.keys().collect();
    let new_names: BTreeSet<&String> = new_schemas.keys().collect();
    list(
        &mut text,
        "Schemas added",
        new_names.difference(&old_names).map(code),
    );
    list(
        &mut text,
        "Schemas removed",
        old_names.difference(&new_names).map(code),
    );
    let changed: Vec<String> = new_schemas
        .iter()
        .filter_map(|(name, new)| {
            let old = old_schemas.get(name)?;
            (old != new).then(|| format!("`{name}`: {}", property_changes(old, new)))
        })
        .collect();
    list(&mut text, "Schemas changed", changed.iter());
    text.push_str(&format!("\n{NEXT_STEP}\n"));
    Some(text)
}

fn code<T: std::fmt::Display>(item: T) -> String {
    format!("`{item}`")
}

fn strip(document: &Value) -> Value {
    let mut copy = document.clone();
    if let Some(object) = copy.as_object_mut() {
        object.remove("revision");
        object.remove("etag");
    }
    copy
}

fn revision(document: &Value) -> &str {
    field(document, "revision")
}

/// The top-level text `key` of `document`, or `unknown`.
fn field<'a>(document: &'a Value, key: &str) -> &'a str {
    document
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("unknown")
}

fn list<T: std::fmt::Display>(text: &mut String, title: &str, items: impl Iterator<Item = T>) {
    let items: Vec<T> = items.collect();
    if items.is_empty() {
        return;
    }
    text.push_str(&format!("\n{title}:\n\n"));
    for item in items {
        text.push_str(&format!("- {item}\n"));
    }
}

fn schemas(document: &Value) -> Map<String, Value> {
    document
        .get("schemas")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// Every method `id`, found at any depth of `resources`.
fn method_ids(document: &Value) -> BTreeSet<String> {
    fn walk(value: &Value, ids: &mut BTreeSet<String>) {
        let Some(object) = value.as_object() else {
            return;
        };
        if let Some(methods) = object.get("methods").and_then(Value::as_object) {
            ids.extend(
                methods
                    .values()
                    .filter_map(|method| method.get("id").and_then(Value::as_str))
                    .map(str::to_owned),
            );
        }
        if let Some(resources) = object.get("resources").and_then(Value::as_object) {
            resources.values().for_each(|resource| walk(resource, ids));
        }
    }
    let mut ids = BTreeSet::new();
    walk(document, &mut ids);
    ids
}

/// `+new, -old, ~changed` for the properties of one schema; `~changed` also stands for a change
/// outside the properties.
fn property_changes(old: &Value, new: &Value) -> String {
    let properties = |schema: &Value| {
        schema
            .get("properties")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    };
    let (old_properties, new_properties) = (properties(old), properties(new));
    let mut parts: Vec<String> = Vec::new();
    parts.extend(
        new_properties
            .keys()
            .filter(|key| !old_properties.contains_key(*key))
            .map(|key| format!("+{key}")),
    );
    parts.extend(
        old_properties
            .keys()
            .filter(|key| !new_properties.contains_key(*key))
            .map(|key| format!("-{key}")),
    );
    parts.extend(
        new_properties
            .iter()
            .filter(|(key, value)| {
                old_properties
                    .get(*key)
                    .is_some_and(|before| before != *value)
            })
            .map(|(key, _)| format!("~{key}")),
    );
    if parts.is_empty() {
        parts.push("~schema".to_owned());
    }
    parts.join(", ")
}

#[cfg(test)]
#[path = "drift_test.rs"]
mod tests;
