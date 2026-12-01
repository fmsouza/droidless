//! Fields Google sent that the pinned discovery document does not list, for `live-check`.

use serde_json::Value;

use crate::call::FieldShape;
use crate::generated::shapes::SHAPES;

/// The names Google sent in `value`, an answer of schema `schema`, that the pin does not list,
/// sorted and without repeats.
///
/// A name is a path from the answer: `.` joins a field to its parent, `[]` follows an array's
/// elements and `{}` follows a map's values, whatever their keys: `tracks[].releases[].newThing`,
/// `listings{}.badge`. A schema the pin has no entry for, and a free-form field, hold nothing
/// unknown.
#[must_use]
pub fn unknown_fields(schema: &str, value: &Value) -> Vec<String> {
    let mut found = Vec::new();
    in_object(schema, value, "", &mut found);
    found.sort();
    found.dedup();
    found
}

fn in_object(schema: &str, value: &Value, path: &str, found: &mut Vec<String>) {
    let (Some(object), Some((_, fields))) = (
        value.as_object(),
        SHAPES.iter().find(|(name, _)| *name == schema),
    ) else {
        return;
    };
    for (key, inner) in object {
        let at = if path.is_empty() {
            key.clone()
        } else {
            format!("{path}.{key}")
        };
        match fields.iter().find(|(name, _)| name == key) {
            None => found.push(at),
            Some((_, shape)) => in_shape(shape, inner, &at, found),
        }
    }
}

fn in_shape(shape: &FieldShape, value: &Value, path: &str, found: &mut Vec<String>) {
    match shape {
        FieldShape::Value => {}
        FieldShape::Object(schema) => in_object(schema, value, path, found),
        FieldShape::Array(element) => {
            for item in value.as_array().into_iter().flatten() {
                in_shape(element, item, &format!("{path}[]"), found);
            }
        }
        FieldShape::Map(entry) => {
            for item in value.as_object().into_iter().flat_map(|map| map.values()) {
                in_shape(entry, item, &format!("{path}{{}}"), found);
            }
        }
    }
}

#[cfg(test)]
#[path = "shape_test.rs"]
mod tests;
