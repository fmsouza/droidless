//! The generated `types.rs` and `shapes.rs`: one struct per schema, one `wire_enum!` per
//! enumerated property, and the shape of every property for `live-check`.

use std::collections::{BTreeMap, BTreeSet};

use droidless_core::{Error, Result, Stage};
use droidless_http::is_secret_field;

use crate::model::{Document, Kind, Property, Schema};
use crate::names::{ident, pascal, snake};
use crate::profile::Profile;

/// The formats of a `string` that stay a `String`: Google sends each of them as JSON text.
const STRING_FORMATS: &[&str] = &[
    "byte",
    "google-datetime",
    "google-duration",
    "google-fieldmask",
    "int64",
    "uint64",
];

const SECRET: &str = "droidless_core::Secret";

/// The struct of every schema and the enum of every enumerated property, sorted by name.
pub(crate) fn types_rs(doc: &Document, profile: &Profile) -> Result<String> {
    distinct_names(doc, profile)?;
    let boxed = closing_references(doc);
    let mut items = Items::default();
    for (name, schema) in &doc.schemas {
        let text = structure(doc, profile, name, schema, &boxed, &mut items)?;
        items.add(
            pascal(profile.schema_name(name)),
            format!("the schema {name}"),
            text,
        )?;
    }
    Ok(items.text())
}

/// `SHAPES`: each schema's properties by wire name and the shape of each, sorted by name; a
/// schema is named as the profile names it.
pub(crate) fn shapes_rs(doc: &Document, profile: &Profile) -> Result<String> {
    distinct_names(doc, profile)?;
    let mut used = BTreeSet::new();
    let mut rows = String::new();
    for (name, schema) in &doc.schemas {
        let mut fields = Vec::new();
        for (wire, property) in &schema.properties {
            let place = Place {
                owner: name,
                property: wire,
            };
            let shape = shape(profile, &place, property, &mut used)?;
            fields.push(format!("({wire:?}, {shape})"));
        }
        let name = profile.schema_name(name);
        rows.push_str(&format!("    ({name:?}, &[{}]),\n", fields.join(", ")));
    }
    let import = if used.is_empty() {
        "use crate::call::FieldShape;".to_string()
    } else {
        let used: Vec<&str> = used.into_iter().collect();
        format!(
            "use crate::call::FieldShape::{{self, {}}};",
            used.join(", ")
        )
    };
    Ok(format!(
        "{import}\n\n\
         /// Each schema's properties by wire name, and the shape of each, for `live-check`.\n\
         pub static SHAPES: &[(&str, &[(&str, FieldShape)])] = &[\n{rows}];\n"
    ))
}

/// Refuses two schemas that the profile gives one name.
fn distinct_names(doc: &Document, profile: &Profile) -> Result<()> {
    let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
    for wire in doc.schemas.keys() {
        let name = profile.schema_name(wire);
        if let Some(other) = seen.insert(name, wire) {
            return Err(Error::new(
                Stage::Run,
                format!("the schemas {other} and {wire} both become {name}"),
            )
            .with_fix("report this"));
        }
    }
    Ok(())
}

/// The `FieldShape` of `property`, with each variant it names added to `used`.
fn shape(
    profile: &Profile,
    place: &Place<'_>,
    property: &Property,
    used: &mut BTreeSet<&'static str>,
) -> Result<String> {
    match &property.kind {
        Kind::Reference(target) => {
            used.insert("Object");
            Ok(format!("Object({:?})", profile.schema_name(target)))
        }
        Kind::Array(items) => {
            used.insert("Array");
            Ok(format!("Array(&{})", shape(profile, place, items, used)?))
        }
        Kind::Map(values) => {
            used.insert("Map");
            Ok(format!("Map(&{})", shape(profile, place, values, used)?))
        }
        Kind::Plain {
            json_type, format, ..
        } => {
            scalar(place, json_type, format.as_deref())?;
            used.insert("Value");
            Ok("Value".to_string())
        }
    }
}

/// Where a property or a parameter is, for errors and for the name of its enum: `owner` is its
/// schema, or the id of its method.
pub(crate) struct Place<'a> {
    pub(crate) owner: &'a str,
    pub(crate) property: &'a str,
}

impl Place<'_> {
    pub(crate) fn label(&self) -> String {
        format!("{}.{}", self.owner, self.property)
    }

    /// The enum of the property of a schema, named after the schema as `profile` names it.
    fn enum_name(&self, profile: &Profile) -> String {
        format!(
            "{}{}",
            pascal(profile.schema_name(self.owner)),
            pascal(self.property)
        )
    }
}

/// The text of each item of `types.rs` by its Rust name, with where it came from, so two items
/// with one name are refused instead of written twice.
#[derive(Default)]
struct Items {
    by_name: BTreeMap<String, (String, String)>,
}

impl Items {
    fn add(&mut self, name: String, origin: String, text: String) -> Result<()> {
        if let Some((other, _)) = self.by_name.get(&name) {
            return Err(refused(format!(
                "{other} and {origin} both give the type name {name}"
            )));
        }
        self.by_name.insert(name, (origin, text));
        Ok(())
    }

    fn text(self) -> String {
        self.by_name
            .into_values()
            .map(|(_, text)| text)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn structure(
    doc: &Document,
    profile: &Profile,
    name: &str,
    schema: &Schema,
    boxed: &BTreeSet<(String, String)>,
    items: &mut Items,
) -> Result<String> {
    let mut out = String::new();
    doc_lines(&mut out, "", &schema.description, schema.deprecated, false);
    out.push_str("#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]\n");
    out.push_str(&format!(
        "pub struct {} {{\n",
        pascal(profile.schema_name(name))
    ));
    for (wire, property) in &schema.properties {
        let place = Place {
            owner: name,
            property: wire,
        };
        let field = ident(&snake(wire));
        if field == "unknown_fields" {
            return Err(refused(format!(
                "{} would be the field unknown_fields, which every generated struct keeps for the fields the pin does not list",
                place.label()
            )));
        }
        let closes_cycle = boxed.contains(&(name.to_string(), wire.clone()));
        let (rust_type, serialize_with) =
            field_type(doc, profile, &place, property, closes_cycle, items)?;
        doc_lines(
            &mut out,
            "    ",
            &property.description,
            property.deprecated,
            property.read_only,
        );
        let serialize_with = serialize_with
            .map(|function| format!(", serialize_with = \"{function}\""))
            .unwrap_or_default();
        out.push_str(&format!(
            "    #[serde(rename = {wire:?}, skip_serializing_if = \"Option::is_none\"{serialize_with})]\n"
        ));
        out.push_str(&format!("    pub {field}: Option<{rust_type}>,\n"));
    }
    out.push_str("    /// Fields Google sent that the pin does not list.\n");
    out.push_str("    #[serde(flatten)]\n");
    out.push_str(
        "    pub unknown_fields: std::collections::BTreeMap<String, serde_json::Value>,\n",
    );
    out.push_str("}\n");
    Ok(out)
}

/// The first paragraph of `description` on one line, then the notes; never a line without text.
pub(crate) fn doc_lines(
    out: &mut String,
    indent: &str,
    description: &str,
    deprecated: bool,
    read_only: bool,
) {
    let mut words: Vec<&str> = Vec::new();
    for line in description.lines() {
        if line.trim().is_empty() {
            if words.is_empty() {
                continue;
            }
            break;
        }
        words.extend(line.split_whitespace());
    }
    if !words.is_empty() {
        out.push_str(&format!("{indent}/// {}\n", words.join(" ")));
    }
    if deprecated {
        out.push_str(&format!("{indent}/// Deprecated by Google.\n"));
    }
    if read_only {
        out.push_str(&format!("{indent}/// Set by Google; not sent.\n"));
    }
}

/// The type inside the field's `Option`, and the function that serializes it when it is a secret.
fn field_type(
    doc: &Document,
    profile: &Profile,
    place: &Place<'_>,
    property: &Property,
    closes_cycle: bool,
    items: &mut Items,
) -> Result<(String, Option<&'static str>)> {
    if is_secret_field(place.property) {
        return secret_type(place, property);
    }
    Ok((
        value_type(doc, profile, place, property, closes_cycle, items)?,
        None,
    ))
}

/// A secret-named property: a string is a `Secret`, a list of strings a list of them, a boolean
/// or a number keeps its type, and anything else is refused.
fn secret_type(place: &Place<'_>, property: &Property) -> Result<(String, Option<&'static str>)> {
    let not_held = || {
        Error::new(
            Stage::Run,
            format!(
                "{} is named like a secret but is neither a string, a list of strings, a boolean nor a number",
                place.label()
            ),
        )
        .with_fix("teach droidless-play-gen to hold it as a Secret, or pin a document it can generate")
    };
    match &property.kind {
        Kind::Plain {
            json_type, format, ..
        } => {
            let rust_type = scalar(place, json_type, format.as_deref())?;
            match json_type.as_str() {
                "string" => Ok((SECRET.to_string(), Some("crate::wire::reveal"))),
                "boolean" | "integer" | "number" => Ok((rust_type.to_string(), None)),
                _ => Err(not_held()),
            }
        }
        Kind::Array(items) => match &items.kind {
            Kind::Plain {
                json_type, format, ..
            } if json_type == "string" => {
                scalar(place, json_type, format.as_deref())?;
                Ok((format!("Vec<{SECRET}>"), Some("crate::wire::reveal_all")))
            }
            _ => Err(not_held()),
        },
        Kind::Reference(_) | Kind::Map(_) => Err(not_held()),
    }
}

fn value_type(
    doc: &Document,
    profile: &Profile,
    place: &Place<'_>,
    property: &Property,
    closes_cycle: bool,
    items: &mut Items,
) -> Result<String> {
    match &property.kind {
        Kind::Reference(target) => {
            if !doc.schemas.contains_key(target) {
                return Err(refused(format!(
                    "{} refers to the schema {target}, which the document does not have",
                    place.label()
                )));
            }
            let name = pascal(profile.schema_name(target));
            Ok(if closes_cycle {
                format!("Box<{name}>")
            } else {
                name
            })
        }
        Kind::Array(inner) => Ok(format!(
            "Vec<{}>",
            value_type(doc, profile, place, inner, false, items)?
        )),
        Kind::Map(inner) => Ok(format!(
            "std::collections::BTreeMap<String, {}>",
            value_type(doc, profile, place, inner, false, items)?
        )),
        Kind::Plain {
            json_type,
            format,
            values,
        } => {
            let rust_type = scalar(place, json_type, format.as_deref())?;
            if values.is_empty() {
                return Ok(rust_type.to_string());
            }
            if json_type != "string" {
                return Err(refused(format!(
                    "{} lists values of the type {json_type}, where droidless-play-gen reads only strings",
                    place.label()
                )));
            }
            let name = place.enum_name(profile);
            let text = wire_enum(place, &name, values)?;
            items.add(
                name.clone(),
                format!("the values of {}", place.label()),
                text,
            )?;
            Ok(name)
        }
    }
}

/// The Rust type of a JSON type and format that is neither a reference, an array nor a map.
pub(crate) fn scalar(
    place: &Place<'_>,
    json_type: &str,
    format: Option<&str>,
) -> Result<&'static str> {
    match (json_type, format) {
        ("string", None) => Ok("String"),
        ("string", Some(format)) if STRING_FORMATS.contains(&format) => Ok("String"),
        ("integer", Some("int32")) => Ok("i32"),
        ("integer", Some("uint32")) => Ok("u32"),
        ("number", Some("double")) => Ok("f64"),
        ("number", Some("float")) => Ok("f32"),
        ("boolean", None) => Ok("bool"),
        ("any", None) => Ok("serde_json::Value"),
        ("object", None) => Err(refused(format!(
            "{} is an object with no schema of its own",
            place.label()
        ))),
        (json_type, Some(format)) => Err(refused(format!(
            "{} has the type {json_type} with the format {format}, which droidless-play-gen does not know",
            place.label()
        ))),
        (json_type, None) => Err(refused(format!(
            "{} has the type {json_type}, which droidless-play-gen does not know without a format",
            place.label()
        ))),
    }
}

/// `crate::wire_enum!(Name { Variant = "value", … });`, the values in the document's order.
pub(crate) fn wire_enum(place: &Place<'_>, name: &str, values: &[String]) -> Result<String> {
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    let mut variants = Vec::new();
    for value in values {
        let variant = pascal(value);
        if variant.is_empty() {
            return Err(refused(format!(
                "the value {value:?} of {} gives no variant name",
                place.label()
            )));
        }
        if variant == "Unlisted" {
            return Err(refused(format!(
                "the value {value} of {} gives the variant Unlisted, which wire_enum! keeps for the values the pin does not list",
                place.label()
            )));
        }
        if let Some(other) = seen.insert(variant.clone(), value) {
            return Err(refused(format!(
                "the values {other} and {value} of {} both give the variant {variant}",
                place.label()
            )));
        }
        variants.push(format!("{variant} = {value:?}"));
    }
    Ok(format!(
        "crate::wire_enum!({name} {{ {} }});\n",
        variants.join(", ")
    ))
}

/// The direct references (not through a list or a map) that close a cycle of schemas: each one
/// a depth-first walk in name order finds pointing back at a schema it is still inside. Boxing
/// them gives every struct a finite size.
fn closing_references(doc: &Document) -> BTreeSet<(String, String)> {
    let mut finished = BTreeSet::new();
    let mut boxed = BTreeSet::new();
    for name in doc.schemas.keys() {
        if !finished.contains(name.as_str()) {
            let mut inside = BTreeSet::new();
            walk(doc, name, &mut inside, &mut finished, &mut boxed);
        }
    }
    boxed
}

fn walk<'a>(
    doc: &'a Document,
    name: &'a str,
    inside: &mut BTreeSet<&'a str>,
    finished: &mut BTreeSet<&'a str>,
    boxed: &mut BTreeSet<(String, String)>,
) {
    inside.insert(name);
    if let Some(schema) = doc.schemas.get(name) {
        for (wire, property) in &schema.properties {
            let Kind::Reference(target) = &property.kind else {
                continue;
            };
            if inside.contains(target.as_str()) {
                boxed.insert((name.to_string(), wire.clone()));
            } else if !finished.contains(target.as_str()) {
                walk(doc, target, inside, finished, boxed);
            }
        }
    }
    inside.remove(name);
    finished.insert(name);
}

/// A document the generator cannot turn into Rust.
pub(crate) fn refused(cause: String) -> Error {
    Error::new(Stage::Run, cause)
        .with_fix("teach droidless-play-gen to generate it, or pin a document it can generate")
}

#[cfg(test)]
#[path = "types_test.rs"]
mod tests;
