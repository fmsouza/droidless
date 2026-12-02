//! The discovery document as the generator reads it: the schemas, the resources and their methods.

use std::collections::BTreeMap;

use droidless_core::{Error, Result, Stage};
use serde_json::{Map, Value};

/// The parts of a discovery document the generator uses.
#[derive(Debug)]
pub(crate) struct Document {
    /// The document's `name`, which picks its profile.
    pub(crate) name: String,
    pub(crate) root_url: String,
    pub(crate) schemas: BTreeMap<String, Schema>,
    pub(crate) resources: BTreeMap<String, Resource>,
}

#[derive(Debug)]
pub(crate) struct Schema {
    pub(crate) description: String,
    pub(crate) deprecated: bool,
    pub(crate) properties: BTreeMap<String, Property>,
}

/// A property of a schema, the items of an array, the values of a map, or a parameter's value.
#[derive(Debug)]
pub(crate) struct Property {
    pub(crate) description: String,
    pub(crate) deprecated: bool,
    pub(crate) read_only: bool,
    pub(crate) kind: Kind,
}

#[derive(Debug)]
pub(crate) enum Kind {
    /// `$ref`: another schema, by name.
    Reference(String),
    /// Any other `type`, with its `format` and the `enum` values it lists, as Google wrote them.
    Plain {
        json_type: String,
        format: Option<String>,
        values: Vec<String>,
    },
    Array(Box<Property>),
    /// An `object` with `additionalProperties`.
    Map(Box<Property>),
}

#[derive(Debug)]
pub(crate) struct Resource {
    pub(crate) methods: BTreeMap<String, Method>,
    pub(crate) resources: BTreeMap<String, Resource>,
}

#[derive(Debug)]
pub(crate) struct Method {
    pub(crate) id: String,
    pub(crate) http_method: String,
    pub(crate) path: String,
    pub(crate) description: String,
    pub(crate) deprecated: bool,
    pub(crate) parameter_order: Vec<String>,
    pub(crate) parameters: BTreeMap<String, Parameter>,
    /// The schema of the request body, when there is one.
    pub(crate) request: Option<String>,
    /// The schema of the answer, when there is one.
    pub(crate) response: Option<String>,
    pub(crate) media_upload: Option<MediaUpload>,
    pub(crate) supports_media_download: bool,
    /// Whether the media is downloaded from the `/download/` prefix of the path.
    pub(crate) use_media_download_service: bool,
}

#[derive(Debug)]
pub(crate) struct Parameter {
    pub(crate) value: Property,
    /// `path` or `query`.
    pub(crate) location: String,
    pub(crate) required: bool,
    pub(crate) repeated: bool,
}

#[derive(Debug)]
pub(crate) struct MediaUpload {
    pub(crate) max_size: u64,
    pub(crate) accept: Vec<String>,
    /// The path of the simple protocol, with a leading slash.
    pub(crate) path: String,
}

/// The document in `json`. Strict: a key the generator needs that is missing or of another type
/// is an error naming where it is.
pub(crate) fn parse(json: &[u8]) -> Result<Document> {
    let root: Value = serde_json::from_slice(json).map_err(|error| {
        Error::new(
            Stage::Run,
            format!(
                "the discovery document is not JSON (line {}, column {})",
                error.line(),
                error.column()
            ),
        )
        .with_fix("pin the document again with just pin-api")
    })?;
    let root = Node::root(&root)?;
    Ok(Document {
        name: root.string("name")?,
        root_url: root.string("rootUrl")?,
        schemas: root.entries("schemas", schema)?,
        resources: root.entries("resources", resource)?,
    })
}

fn schema(node: &Node<'_>) -> Result<Schema> {
    let json_type = node.string("type")?;
    if json_type != "object" {
        return Err(unknown(&format!(
            "{} has the type {json_type}, where a schema is an object",
            node.at
        )));
    }
    Ok(Schema {
        description: node.optional_string("description")?.unwrap_or_default(),
        deprecated: node.flag("deprecated")?,
        properties: node.entries("properties", property)?,
    })
}

fn property(node: &Node<'_>) -> Result<Property> {
    let kind = if let Some(target) = node.optional_string("$ref")? {
        Kind::Reference(target)
    } else {
        let json_type = node.string("type")?;
        match json_type.as_str() {
            "array" => Kind::Array(Box::new(property(&node.child("items")?)?)),
            "object" if node.has("additionalProperties") => {
                Kind::Map(Box::new(property(&node.child("additionalProperties")?)?))
            }
            _ => Kind::Plain {
                json_type,
                format: node.optional_string("format")?,
                values: node.strings("enum")?,
            },
        }
    };
    Ok(Property {
        description: node.optional_string("description")?.unwrap_or_default(),
        deprecated: node.flag("deprecated")?,
        read_only: node.flag("readOnly")?,
        kind,
    })
}

fn resource(node: &Node<'_>) -> Result<Resource> {
    Ok(Resource {
        methods: node.entries("methods", method)?,
        resources: node.entries("resources", resource)?,
    })
}

fn method(node: &Node<'_>) -> Result<Method> {
    let reference = |key: &str| -> Result<Option<String>> {
        if node.has(key) {
            node.child(key)?.string("$ref").map(Some)
        } else {
            Ok(None)
        }
    };
    let media_upload = if node.has("mediaUpload") {
        Some(media_upload(&node.child("mediaUpload")?)?)
    } else {
        None
    };
    Ok(Method {
        id: node.string("id")?,
        http_method: node.string("httpMethod")?,
        path: node.string("path")?,
        description: node.optional_string("description")?.unwrap_or_default(),
        deprecated: node.flag("deprecated")?,
        parameter_order: node.strings("parameterOrder")?,
        parameters: node.entries("parameters", parameter)?,
        request: reference("request")?,
        response: reference("response")?,
        media_upload,
        supports_media_download: node.flag("supportsMediaDownload")?,
        use_media_download_service: node.flag("useMediaDownloadService")?,
    })
}

fn parameter(node: &Node<'_>) -> Result<Parameter> {
    Ok(Parameter {
        value: property(node)?,
        location: node.string("location")?,
        required: node.flag("required")?,
        repeated: node.flag("repeated")?,
    })
}

fn media_upload(node: &Node<'_>) -> Result<MediaUpload> {
    let max_size = node.string("maxSize")?;
    let max_size = max_size.parse().map_err(|_| {
        unknown(&format!(
            "{}.maxSize is {max_size}, where droidless-play-gen reads a number of bytes",
            node.at
        ))
    })?;
    Ok(MediaUpload {
        max_size,
        accept: node.strings("accept")?,
        path: node.child("protocols")?.child("simple")?.string("path")?,
    })
}

/// A JSON object of the document and where it is, for errors.
struct Node<'a> {
    map: &'a Map<String, Value>,
    at: String,
}

impl<'a> Node<'a> {
    fn root(value: &'a Value) -> Result<Self> {
        let map = value
            .as_object()
            .ok_or_else(|| unknown("the discovery document is not a JSON object"))?;
        Ok(Self {
            map,
            at: String::new(),
        })
    }

    fn path(&self, key: &str) -> String {
        if self.at.is_empty() {
            key.to_string()
        } else {
            format!("{}.{key}", self.at)
        }
    }

    fn has(&self, key: &str) -> bool {
        self.map.contains_key(key)
    }

    fn get(&self, key: &str) -> Result<&'a Value> {
        self.map
            .get(key)
            .ok_or_else(|| unknown(&format!("the discovery document has no {}", self.path(key))))
    }

    fn child(&self, key: &str) -> Result<Node<'a>> {
        let map = self
            .get(key)?
            .as_object()
            .ok_or_else(|| wrong_type(&self.path(key), "an object"))?;
        Ok(Node {
            map,
            at: self.path(key),
        })
    }

    fn string(&self, key: &str) -> Result<String> {
        self.get(key)?
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| wrong_type(&self.path(key), "a string"))
    }

    fn optional_string(&self, key: &str) -> Result<Option<String>> {
        if self.has(key) {
            self.string(key).map(Some)
        } else {
            Ok(None)
        }
    }

    /// A boolean that is false when absent.
    fn flag(&self, key: &str) -> Result<bool> {
        match self.map.get(key) {
            None => Ok(false),
            Some(value) => value
                .as_bool()
                .ok_or_else(|| wrong_type(&self.path(key), "true or false")),
        }
    }

    /// A list of strings that is empty when absent.
    fn strings(&self, key: &str) -> Result<Vec<String>> {
        let Some(value) = self.map.get(key) else {
            return Ok(Vec::new());
        };
        let not_strings = || wrong_type(&self.path(key), "a list of strings");
        value
            .as_array()
            .ok_or_else(not_strings)?
            .iter()
            .map(|item| item.as_str().map(str::to_string).ok_or_else(not_strings))
            .collect()
    }

    /// Each entry of an object, read by `read`; empty when absent.
    fn entries<T>(
        &self,
        key: &str,
        read: fn(&Node<'_>) -> Result<T>,
    ) -> Result<BTreeMap<String, T>> {
        if !self.has(key) {
            return Ok(BTreeMap::new());
        }
        let parent = self.child(key)?;
        parent
            .map
            .keys()
            .map(|name| Ok((name.clone(), read(&parent.child(name)?)?)))
            .collect()
    }
}

fn wrong_type(at: &str, expected: &str) -> Error {
    unknown(&format!("{at} in the discovery document is not {expected}"))
}

/// A document of a shape the generator does not read.
fn unknown(cause: &str) -> Error {
    Error::new(Stage::Run, cause)
        .with_fix("teach droidless-play-gen this shape, or pin a document it reads")
}

#[cfg(test)]
#[path = "model_test.rs"]
mod tests;
