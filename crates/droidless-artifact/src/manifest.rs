//! The manifest of a bundle module: aapt2's `XmlNode`, read for what a release needs. The
//! elements it keeps, and what a release reads of them, are shared with the binary XML of an APK
//! (`axml.rs`).

use droidless_core::quoted;

use crate::wire::{Value, fields};

/// An attribute the manifest may or may not set, and may set as a reference.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum Attr<T> {
    Absent,
    Value(T),
    Unresolved(String),
}

/// An SDK level, or the codename of a preview.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub enum Sdk {
    Level(u32),
    Preview(String),
}

/// What a release needs of a manifest.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub package: String,
    pub version_code: Attr<u32>,
    pub version_name: Attr<String>,
    pub min_sdk: Attr<Sdk>,
    pub target_sdk: Attr<Sdk>,
    pub debuggable: bool,
    pub permissions: Vec<String>,
}

/// The most elements the manifest may nest.
pub(crate) const MAX_DEPTH: usize = 64;
/// The namespace of the attributes the manifest is read for.
const ANDROID: &str = "http://schemas.android.com/apk/res/android";

/// The attributes, by name and by the resource id aapt2 keeps beside it.
const VERSION_CODE: (&str, u32) = ("versionCode", 0x0101_021b);
const VERSION_NAME: (&str, u32) = ("versionName", 0x0101_021c);
const MIN_SDK: (&str, u32) = ("minSdkVersion", 0x0101_020c);
const TARGET_SDK: (&str, u32) = ("targetSdkVersion", 0x0101_0270);
const DEBUGGABLE: (&str, u32) = ("debuggable", 0x0101_000f);
const NAME: (&str, u32) = ("name", 0x0101_0003);

/// The most `uses-permission` and `uses-permission-sdk-23` elements a manifest may hold.
const MAX_PERMISSIONS: usize = 10_000;
/// The elements of the root that are read; the first `uses-sdk` and the first `application`, and
/// every permission.
const READ_CHILDREN: [&str; 4] = [
    "uses-sdk",
    "application",
    "uses-permission",
    "uses-permission-sdk-23",
];

/// How much of an element is kept while it is walked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    /// The root: its attributes, and the children that are read.
    Root,
    /// A child of the root, not yet known to be one that is read.
    Candidate,
    /// A child of the root that is read: its attributes.
    Child,
    /// Everything else: walked for the depth and the wire format, and dropped.
    Skipped,
}

type Parsed<T> = core::result::Result<T, String>;

/// What an attribute holds.
#[derive(Debug, Clone)]
pub(crate) enum Content {
    Int(i64),
    Bool(bool),
    Text(String),
    /// A resource reference: its name, or its id in hex.
    Reference(String),
}

/// An attribute: its namespace URI, its name (empty when only its resource id says which it is),
/// its value text and its compiled value.
#[derive(Debug, Default)]
pub(crate) struct Attribute {
    pub(crate) namespace: String,
    pub(crate) name: String,
    pub(crate) text: String,
    pub(crate) resource_id: u32,
    pub(crate) item: Option<Content>,
}

/// An element, holding only what is read of it.
#[derive(Debug, Default)]
pub(crate) struct Element {
    pub(crate) name: String,
    pub(crate) attributes: Vec<Attribute>,
    pub(crate) children: Vec<Element>,
}

/// The manifest in `bytes`, or why it cannot be read.
pub(crate) fn read_manifest(bytes: &[u8]) -> core::result::Result<Manifest, String> {
    let root = node(bytes, 1, Level::Root)?.ok_or("the manifest has no root element")?;
    manifest_of(&root)
}

/// What a release needs of the manifest whose root element is `root`.
pub(crate) fn manifest_of(root: &Element) -> core::result::Result<Manifest, String> {
    if root.name != "manifest" {
        return Err(format!(
            "the root element is `{}`, not `manifest`",
            quoted(&root.name, 64)
        ));
    }
    let package = root
        .attributes
        .iter()
        .find(|attribute| attribute.namespace.is_empty() && attribute.name == "package")
        .map(content)
        .and_then(|content| match content {
            Content::Text(text) if !text.is_empty() => Some(text),
            _ => None,
        })
        .ok_or("the manifest has no package attribute")?;
    let uses_sdk = root.children.iter().find(|child| child.name == "uses-sdk");
    let debuggable = root
        .children
        .iter()
        .find(|child| child.name == "application")
        .and_then(|application| attribute(application, DEBUGGABLE))
        .is_some_and(|attribute| match content(attribute) {
            Content::Bool(value) => value,
            Content::Int(value) => value != 0,
            Content::Text(text) => text == "true",
            Content::Reference(_) => false,
        });
    let permissions = root
        .children
        .iter()
        .filter(|child| child.name == "uses-permission" || child.name == "uses-permission-sdk-23")
        .filter_map(|child| attribute(child, NAME))
        .filter_map(|attribute| match content(attribute) {
            Content::Text(text) => Some(text),
            _ => None,
        })
        .collect();
    Ok(Manifest {
        package,
        version_code: typed(root, VERSION_CODE, number)?,
        version_name: typed(root, VERSION_NAME, text)?,
        min_sdk: match uses_sdk {
            Some(element) => typed(element, MIN_SDK, sdk)?,
            None => Attr::Absent,
        },
        target_sdk: match uses_sdk {
            Some(element) => typed(element, TARGET_SDK, sdk)?,
            None => Attr::Absent,
        },
        debuggable,
        permissions,
    })
}

/// The attribute of `element` called `android:<name>`, or with that resource id and no name.
fn attribute<'a>(element: &'a Element, (name, id): (&str, u32)) -> Option<&'a Attribute> {
    element.attributes.iter().find(|attribute| {
        (attribute.namespace == ANDROID && attribute.name == name)
            || (attribute.name.is_empty() && attribute.resource_id == id)
    })
}

/// What the attribute holds: its compiled item, else its value text (D3).
fn content(attribute: &Attribute) -> Content {
    attribute
        .item
        .clone()
        .unwrap_or_else(|| Content::Text(attribute.text.clone()))
}

/// The attribute read as a `T`: absent, a value, or a reference left unresolved.
fn typed<T>(
    element: &Element,
    which: (&str, u32),
    read: fn(Content) -> Parsed<T>,
) -> Parsed<Attr<T>> {
    let Some(found) = attribute(element, which) else {
        return Ok(Attr::Absent);
    };
    match content(found) {
        Content::Reference(name) => Ok(Attr::Unresolved(name)),
        other => read(other)
            .map(Attr::Value)
            .map_err(|cause| format!("android:{} {cause}", which.0)),
    }
}

fn number(content: Content) -> Parsed<u32> {
    let value = match content {
        Content::Int(value) => Some(value),
        Content::Text(text) => parse_number(&text),
        Content::Bool(_) | Content::Reference(_) => None,
    };
    value
        .and_then(|value| u32::try_from(value).ok())
        .ok_or_else(|| "is not a number".to_owned())
}

fn text(content: Content) -> Parsed<String> {
    match content {
        Content::Text(text) => Ok(text),
        Content::Int(value) => Ok(value.to_string()),
        Content::Bool(value) => Ok(value.to_string()),
        Content::Reference(_) => Err("is not text".to_owned()),
    }
}

fn sdk(content: Content) -> Parsed<Sdk> {
    match content {
        Content::Text(text) => match parse_number(&text).and_then(|n| u32::try_from(n).ok()) {
            Some(level) => Ok(Sdk::Level(level)),
            None if text.is_empty() => Err("is empty".to_owned()),
            None => Ok(Sdk::Preview(text)),
        },
        other => number(other).map(Sdk::Level),
    }
}

/// A decimal or `0x` hexadecimal number.
fn parse_number(text: &str) -> Option<i64> {
    let text = text.trim();
    match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => i64::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

/// An `XmlNode`: its element, or `None` for a text node.
fn node(bytes: &[u8], depth: usize, level: Level) -> Parsed<Option<Element>> {
    let mut found = None;
    for field in fields(bytes) {
        if let (1, Value::Bytes(element)) = field? {
            found = Some(self::element(element, depth, level)?);
        }
    }
    Ok(found)
}

/// An `XmlElement`, nested `depth` deep (the root is 1). Only what `level` says is kept: the
/// attributes the manifest is read for (the first of each), and, of the root, the children it
/// reads. The rest is walked and dropped, so what is held is bounded by what is read.
fn element(bytes: &[u8], depth: usize, level: Level) -> Parsed<Element> {
    if depth > MAX_DEPTH {
        return Err(format!(
            "the manifest nests elements deeper than {MAX_DEPTH} levels"
        ));
    }
    let mut element = Element::default();
    for field in fields(bytes) {
        if let (3, Value::Bytes(name)) = field? {
            element.name = string(name)?;
        }
    }
    let level = match level {
        Level::Candidate if READ_CHILDREN.contains(&element.name.as_str()) => Level::Child,
        Level::Candidate => Level::Skipped,
        other => other,
    };
    let child_level = if level == Level::Root {
        Level::Candidate
    } else {
        Level::Skipped
    };
    let mut selected = Selected::default();
    let mut permissions = 0usize;
    for field in fields(bytes) {
        match field? {
            (4, Value::Bytes(attribute)) => {
                let attribute = self::attribute_of(attribute)?;
                if level != Level::Skipped {
                    selected.keep(&mut element, attribute);
                }
            }
            (5, Value::Bytes(child)) => {
                let Some(child) = node(child, depth + 1, child_level)? else {
                    continue;
                };
                if level == Level::Root {
                    adopt(&mut element, child, &mut permissions)?;
                }
            }
            _ => {}
        }
    }
    Ok(element)
}

/// Whether an element called `name`, a child of the root, is one that is read.
pub(crate) fn is_read_child(name: &str) -> bool {
    READ_CHILDREN.contains(&name)
}

/// Adds `child` to `root` when the root keeps it, counting the permissions kept so far in
/// `permissions`.
pub(crate) fn adopt(root: &mut Element, child: Element, permissions: &mut usize) -> Parsed<()> {
    if !keeps(root, &child) {
        return Ok(());
    }
    if child.name.starts_with("uses-permission") {
        *permissions += 1;
        if *permissions > MAX_PERMISSIONS {
            return Err(format!(
                "the manifest has more than {MAX_PERMISSIONS} permissions"
            ));
        }
    }
    root.children.push(child);
    Ok(())
}

/// The attributes an element has kept: the first of each that is read.
#[derive(Debug, Default)]
pub(crate) struct Selected([bool; SELECTORS]);

impl Selected {
    /// Adds `attribute` to `element` when it is one that is read and the first of its kind.
    pub(crate) fn keep(&mut self, element: &mut Element, attribute: Attribute) {
        if let Some(which) = selector(&attribute)
            && let Some(was) = self.0.get_mut(which)
            && !*was
        {
            *was = true;
            element.attributes.push(attribute);
        }
    }
}

/// Whether the root, holding `root` so far, keeps `child`: a child that is read, and for
/// `uses-sdk` and `application`, the first of its name.
fn keeps(root: &Element, child: &Element) -> bool {
    if !READ_CHILDREN.contains(&child.name.as_str()) {
        return false;
    }
    child.name.starts_with("uses-permission") || !root.children.iter().any(|c| c.name == child.name)
}

/// How many attributes are read, so how many an element may keep.
const SELECTORS: usize = 7;

/// Which of the attributes read this one is: `package`, or one of the six by name or resource id.
fn selector(attribute: &Attribute) -> Option<usize> {
    if attribute.namespace.is_empty() && attribute.name == "package" {
        return Some(0);
    }
    [
        VERSION_CODE,
        VERSION_NAME,
        MIN_SDK,
        TARGET_SDK,
        DEBUGGABLE,
        NAME,
    ]
    .iter()
    .position(|(name, id)| {
        (attribute.namespace == ANDROID && attribute.name == *name)
            || (attribute.name.is_empty() && attribute.resource_id == *id)
    })
    .map(|index| index + 1)
}

/// An `XmlAttribute`.
fn attribute_of(bytes: &[u8]) -> Parsed<Attribute> {
    let mut attribute = Attribute::default();
    for field in fields(bytes) {
        match field? {
            (1, Value::Bytes(namespace)) => attribute.namespace = string(namespace)?,
            (2, Value::Bytes(name)) => attribute.name = string(name)?,
            (3, Value::Bytes(text)) => attribute.text = string(text)?,
            (5, Value::Varint(id)) => attribute.resource_id = id as u32,
            (6, Value::Bytes(item)) => attribute.item = self::item(item)?,
            _ => {}
        }
    }
    Ok(attribute)
}

/// An `Item`: a reference, a primitive (`int_decimal_value`, `int_hexadecimal_value`,
/// `boolean_value`) or a string; any other kind reads as no item.
fn item(bytes: &[u8]) -> Parsed<Option<Content>> {
    let mut reference = None;
    let mut primitive = None;
    let mut string = None;
    for field in fields(bytes) {
        match field? {
            (1, Value::Bytes(bytes)) => reference = Some(self::reference(bytes)?),
            (2 | 3, Value::Bytes(bytes)) => string = Some(Content::Text(string_value(bytes)?)),
            (7, Value::Bytes(bytes)) => primitive = self::primitive(bytes)?.or(primitive),
            _ => {}
        }
    }
    Ok(reference.or(primitive).or(string))
}

/// A `Reference`: its name (as `@type/name`), or its id in hex.
fn reference(bytes: &[u8]) -> Parsed<Content> {
    let mut id = 0u32;
    let mut name = String::new();
    for field in fields(bytes) {
        match field? {
            (2, Value::Varint(value)) => id = value as u32,
            (3, Value::Bytes(value)) => name = string(value)?,
            _ => {}
        }
    }
    Ok(Content::Reference(if name.is_empty() {
        format!("0x{id:08x}")
    } else if name.starts_with('@') {
        name
    } else {
        format!("@{name}")
    }))
}

/// A `Primitive`, when it is one of the three kinds the manifest uses.
fn primitive(bytes: &[u8]) -> Parsed<Option<Content>> {
    let mut found = None;
    for field in fields(bytes) {
        let content = match field? {
            (6, Value::Varint(value)) => Content::Int(i64::from(value as u32 as i32)),
            (7, Value::Varint(value)) => Content::Int(i64::from(value as u32)),
            (8, Value::Varint(value)) => Content::Bool(value != 0),
            _ => continue,
        };
        found.get_or_insert(content);
    }
    Ok(found)
}

/// The `value` (field 1) of a `String` or `RawString`.
fn string_value(bytes: &[u8]) -> Parsed<String> {
    let mut value = String::new();
    for field in fields(bytes) {
        if let (1, Value::Bytes(text)) = field? {
            value = string(text)?;
        }
    }
    Ok(value)
}

fn string(bytes: &[u8]) -> Parsed<String> {
    String::from_utf8(bytes.to_vec())
        .map_err(|_| "the manifest holds text that is not UTF-8".to_owned())
}

#[cfg(test)]
#[path = "manifest_test.rs"]
mod tests;
