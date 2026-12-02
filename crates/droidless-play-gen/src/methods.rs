//! The generated resource files: one function per method, which builds the method's `Call` and
//! sends nothing.

use std::collections::{BTreeMap, BTreeSet};

use droidless_core::{Error, Result, Stage};
use droidless_http::is_secret_field;

use crate::model::{Document, Kind, Method, Parameter, Resource};
use crate::names::{ident, pascal, snake};
use crate::profile::Profile;
use crate::types::{Place, doc_lines, refused, scalar, wire_enum};

/// The names a function's arguments cannot take: the generated code uses them itself.
const TAKEN_ARGUMENTS: &[&str] = &["body", "params", "reserved", "segment"];

/// The file of the top-level resource `name`: its own functions at the top level, each
/// sub-resource as a nested `pub mod`.
pub(crate) fn resource_rs(doc: &Document, profile: &Profile, name: &str) -> Result<String> {
    let resource = doc.resources.get(name).ok_or_else(|| {
        Error::new(
            Stage::Run,
            format!("the discovery document has no resource {name}"),
        )
        .with_fix("generate one of the resources the document lists")
    })?;
    Ok(format!(
        "//! The calls of the `{name}` resource.\n\n{}",
        module(doc, profile, name, resource)?
    ))
}

/// The items of one resource: imports, parameter enums, then per method its `Params` and its
/// function, then the sub-resources.
fn module(doc: &Document, profile: &Profile, at: &str, resource: &Resource) -> Result<String> {
    let mut types = Names::new(at, "type");
    let mut values = Names::new(at, "function");
    let enums = parameter_enums(resource, &mut types)?;
    let mut imports = Imports::default();
    let mut items: Vec<String> = enums.texts.values().cloned().collect();
    for (name, method) in &resource.methods {
        values.claim(&ident(&snake(name)), &method.id)?;
        items.push(function(
            doc,
            profile,
            name,
            method,
            &enums,
            &mut imports,
            &mut types,
        )?);
    }
    for (name, inner) in &resource.resources {
        let path = format!("{at}.{name}");
        let module_name = ident(&snake(name));
        types.claim(&module_name, &format!("the resource {path}"))?;
        items.push(format!(
            "/// The calls of the `{path}` resource.\npub mod {module_name} {{\n{}}}\n",
            module(doc, profile, &path, inner)?
        ));
    }
    imports.claim(&mut types, &mut values)?;
    Ok(format!("{}{}", imports.text(profile), items.join("\n")))
}

/// The enums of a resource's enumerated parameters: by method and wire name, the enum's name,
/// and each enum's text by name.
#[derive(Default)]
struct Enums {
    names: BTreeMap<(String, String), String>,
    texts: BTreeMap<String, String>,
}

/// The methods of a resource that take one enumerated parameter: each method's name, the method,
/// and the values it gives the parameter.
type Uses<'a> = Vec<(&'a str, &'a Method, &'a [String])>;

/// A parameter enum is named after the parameter when every method of the resource that has it
/// gives it the same values, and after the method and the parameter otherwise.
fn parameter_enums(resource: &Resource, types: &mut Names) -> Result<Enums> {
    let mut by_wire: BTreeMap<&str, Uses<'_>> = BTreeMap::new();
    for (method_name, method) in &resource.methods {
        for (wire, parameter) in &method.parameters {
            let Kind::Plain {
                json_type, values, ..
            } = &parameter.value.kind
            else {
                continue;
            };
            if values.is_empty() || (is_secret_field(wire) && json_type == "string") {
                continue;
            }
            if json_type != "string" {
                return Err(refused(format!(
                    "{} lists values of the type {json_type}, where droidless-play-gen reads only strings",
                    place(method, wire).label()
                )));
            }
            by_wire
                .entry(wire)
                .or_default()
                .push((method_name, method, values));
        }
    }
    let mut enums = Enums::default();
    for (wire, uses) in by_wire {
        let shared = uses.windows(2).all(|pair| match pair {
            [(_, _, first), (_, _, second)] => first == second,
            _ => true,
        });
        for (at, (method_name, method, values)) in uses.iter().enumerate() {
            let name = if shared {
                pascal(wire)
            } else {
                format!("{}{}", pascal(method_name), pascal(wire))
            };
            if at == 0 || !shared {
                let place = place(method, wire);
                types.claim(&name, &format!("the values of {}", place.label()))?;
                enums
                    .texts
                    .insert(name.clone(), wire_enum(&place, &name, values)?);
            }
            enums
                .names
                .insert(((*method_name).to_string(), wire.to_string()), name);
        }
    }
    Ok(enums)
}

fn place<'a>(method: &'a Method, wire: &'a str) -> Place<'a> {
    Place {
        owner: &method.id,
        property: wire,
    }
}

/// How a parameter's value is taken and turned into the text of a path segment or a query value.
enum Shape {
    Text,
    /// A number or a boolean, by its Rust type.
    Number(&'static str),
    Enum(String),
    Secret,
}

impl Shape {
    fn argument(&self) -> String {
        match self {
            Self::Text => "&str".to_string(),
            Self::Number(rust_type) => (*rust_type).to_string(),
            Self::Enum(name) => format!("&{name}"),
            Self::Secret => "&Secret".to_string(),
        }
    }

    fn field(&self) -> String {
        match self {
            Self::Text => "String".to_string(),
            Self::Number(rust_type) => (*rust_type).to_string(),
            Self::Enum(name) => name.clone(),
            Self::Secret => "Secret".to_string(),
        }
    }

    /// The `&str` of the value held by the variable `value`.
    fn text(&self, value: &str) -> String {
        match self {
            Self::Text => value.to_string(),
            Self::Number(_) => format!("&{value}.to_string()"),
            Self::Enum(_) => format!("{value}.as_str()"),
            Self::Secret => format!("&String::from_utf8_lossy({value}.expose())"),
        }
    }
}

fn shape(
    method_name: &str,
    method: &Method,
    wire: &str,
    parameter: &Parameter,
    enums: &Enums,
) -> Result<Shape> {
    let place = place(method, wire);
    let Kind::Plain {
        json_type,
        format,
        values,
    } = &parameter.value.kind
    else {
        return Err(refused(format!(
            "{} is a parameter that is an object, a list or a map",
            place.label()
        )));
    };
    let rust_type = scalar(&place, json_type, format.as_deref())?;
    if is_secret_field(wire) && json_type == "string" {
        return Ok(Shape::Secret);
    }
    if !values.is_empty() {
        let key = (method_name.to_string(), wire.to_string());
        return enums
            .names
            .get(&key)
            .map(|name| Shape::Enum(name.clone()))
            .ok_or_else(|| refused(format!("{} has values with no enum", place.label())));
    }
    match rust_type {
        "String" => Ok(Shape::Text),
        "serde_json::Value" => Err(refused(format!(
            "{} is a parameter of any type",
            place.label()
        ))),
        number => Ok(Shape::Number(number)),
    }
}

/// A parameter the function takes, by its wire name.
struct Argument<'a> {
    wire: &'a str,
    name: String,
    shape: Shape,
    location: &'a str,
}

/// The function of one method, and its `Params` struct before it when it has optional query
/// parameters.
fn function(
    doc: &Document,
    profile: &Profile,
    method_name: &str,
    method: &Method,
    enums: &Enums,
    imports: &mut Imports,
    types: &mut Names,
) -> Result<String> {
    let arguments = arguments(method_name, method, enums)?;
    let answer = answer(doc, profile, method, imports)?;
    let head = head(profile, method, &arguments, imports)?;
    let mut modifiers = String::new();
    for argument in arguments
        .iter()
        .filter(|argument| argument.location == "query")
    {
        modifiers.push_str(&format!(
            ".query({:?}, {})",
            argument.wire,
            argument.shape.text(&argument.name)
        ));
    }
    if let Some(paging) = paging(doc, method) {
        imports.call.insert("Paging");
        modifiers.push_str(&format!(".paged(Paging::{paging})"));
    }
    if method.supports_media_download {
        modifiers.push_str(".media_download()");
    }

    let mut signature: Vec<String> = Vec::new();
    for argument in &arguments {
        note_shape(&argument.shape, imports);
        signature.push(format!("{}: {}", argument.name, argument.shape.argument()));
    }
    if let Some(request) = &method.request {
        signature.push(format!(
            "body: &{}",
            schema_type(doc, profile, method, request, imports)?
        ));
    }
    let mut out = String::new();
    let mut statements = String::new();
    if let Some(params) = params_struct(method_name, method, enums, imports, &mut statements)? {
        types.claim(&params.name, &format!("the parameters of {}", method.id))?;
        out.push_str(&params.text);
        signature.push(format!("params: &{}", params.name));
    }

    let body = match (statements.is_empty(), method.request.is_some()) {
        (true, false) if modifiers.is_empty() => head,
        (true, false) => format!("Ok({head}?{modifiers})"),
        (true, true) => format!("{head}?{modifiers}.json(body)"),
        (false, sends_body) => {
            let end = if sends_body {
                "call.json(body)"
            } else {
                "Ok(call)"
            };
            format!("let mut call = {head}?{modifiers};\n{statements}{end}")
        }
    };
    imports.core.insert("Result");
    imports.call.insert("Call");
    doc_lines(&mut out, "", &method.description, method.deprecated, false);
    if signature.len() > 7 {
        out.push_str("#[allow(clippy::too_many_arguments)]\n");
    }
    out.push_str(&format!(
        "pub fn {}({}) -> Result<Call<{answer}>> {{\n{body}\n}}\n",
        ident(&snake(method_name)),
        signature.join(", ")
    ));
    Ok(out)
}

/// A path parameter or a required query parameter, which the function takes as an argument.
fn is_required(parameter: &Parameter) -> bool {
    parameter.location == "path" || parameter.required
}

/// The parameters the function takes as arguments: those of `parameterOrder`, then the other
/// required ones in wire-name order.
fn arguments<'a>(
    method_name: &str,
    method: &'a Method,
    enums: &Enums,
) -> Result<Vec<Argument<'a>>> {
    let label = |wire: &str| place(method, wire).label();
    for (wire, parameter) in &method.parameters {
        let location = parameter.location.as_str();
        if location != "path" && location != "query" {
            return Err(refused(format!(
                "{} is a parameter in the {location}, where droidless-play-gen reads the path and the query",
                label(wire)
            )));
        }
        if parameter.repeated && is_required(parameter) {
            return Err(refused(format!(
                "{} is a repeated parameter that is required",
                label(wire)
            )));
        }
    }
    let ordered = method.parameter_order.iter().map(String::as_str);
    let rest = method
        .parameters
        .iter()
        .filter(|(wire, parameter)| {
            is_required(parameter) && !method.parameter_order.contains(wire)
        })
        .map(|(wire, _)| wire.as_str());
    let mut arguments: Vec<Argument<'a>> = Vec::new();
    let mut names = BTreeSet::new();
    for wire in ordered.chain(rest) {
        let parameter = method.parameters.get(wire).ok_or_else(|| {
            refused(format!(
                "{} orders the parameter {wire}, which it does not have",
                method.id
            ))
        })?;
        if !is_required(parameter) {
            continue;
        }
        let name = ident(&snake(wire));
        if TAKEN_ARGUMENTS.contains(&name.as_str()) || !names.insert(name.clone()) {
            return Err(refused(format!(
                "{} would be the argument {name}, which the function has already",
                label(wire)
            )));
        }
        arguments.push(Argument {
            wire,
            name,
            shape: shape(method_name, method, wire, parameter, enums)?,
            location: &parameter.location,
        });
    }
    Ok(arguments)
}

/// The `<Method>Params` struct of a method's optional query parameters.
struct Params {
    name: String,
    text: String,
}

/// The `Params` struct of the method's optional query parameters, in wire-name order, with the
/// statements that append each one given to the query; none when it has no such parameter.
fn params_struct(
    method_name: &str,
    method: &Method,
    enums: &Enums,
    imports: &mut Imports,
    statements: &mut String,
) -> Result<Option<Params>> {
    let optional: Vec<(&String, &Parameter)> = method
        .parameters
        .iter()
        .filter(|(_, parameter)| !is_required(parameter))
        .collect();
    if optional.is_empty() {
        return Ok(None);
    }
    let name = format!("{}Params", pascal(method_name));
    let mut text = format!(
        "/// The optional query parameters of `{}`.\n#[derive(Debug, Clone, Default)]\npub struct {name} {{\n",
        method.id
    );
    let mut fields = BTreeSet::new();
    for (wire, parameter) in optional {
        let shape = shape(method_name, method, wire, parameter, enums)?;
        note_shape(&shape, imports);
        let field = ident(&snake(wire));
        if !fields.insert(field.clone()) {
            return Err(refused(format!(
                "{} would be the field {field} of {name}, which it has already",
                place(method, wire).label()
            )));
        }
        let field_type = if parameter.repeated {
            format!("Vec<{}>", shape.field())
        } else {
            shape.field()
        };
        doc_lines(
            &mut text,
            "",
            &parameter.value.description,
            parameter.value.deprecated,
            false,
        );
        text.push_str(&format!("pub {field}: Option<{field_type}>,\n"));
        let append = format!("call = call.query({wire:?}, {});\n", shape.text("value"));
        if parameter.repeated {
            statements.push_str(&format!(
                "if let Some(values) = &params.{field} {{\nfor value in values {{\n{append}}}\n}}\n"
            ));
        } else {
            statements.push_str(&format!(
                "if let Some(value) = &params.{field} {{\n{append}}}\n"
            ));
        }
    }
    text.push_str("}\n\n");
    Ok(Some(Params { name, text }))
}

fn note_shape(shape: &Shape, imports: &mut Imports) {
    if matches!(shape, Shape::Secret) {
        imports.core.insert("Secret");
    }
}

/// `R` of the function's `Call<R>`.
fn answer(
    doc: &Document,
    profile: &Profile,
    method: &Method,
    imports: &mut Imports,
) -> Result<String> {
    if method.supports_media_download {
        imports.call.insert("Download");
        return Ok("Download".to_string());
    }
    match &method.response {
        Some(response) => schema_type(doc, profile, method, response, imports),
        None => {
            imports.call.insert("Empty");
            Ok("Empty".to_string())
        }
    }
}

/// The schema `name` as the Rust type the function names, imported from the generated types.
fn schema_type(
    doc: &Document,
    profile: &Profile,
    method: &Method,
    name: &str,
    imports: &mut Imports,
) -> Result<String> {
    if !doc.schemas.contains_key(name) {
        return Err(refused(format!(
            "{} refers to the schema {name}, which the document does not have",
            method.id
        )));
    }
    let rust_name = pascal(profile.schema_name(name));
    imports.types.insert(rust_name.clone());
    Ok(rust_name)
}

/// `Call::new(…)`, `Call::at(Api::…, …)` when the profile names its API, or `Call::upload(…)`,
/// with the path built from the arguments. An upload and a download from the download service
/// are built on the publisher host alone.
fn head(
    profile: &Profile,
    method: &Method,
    arguments: &[Argument<'_>],
    imports: &mut Imports,
) -> Result<String> {
    let answer = match (&method.response, method.supports_media_download) {
        (Some(response), false) => format!("Some({:?})", profile.schema_name(response)),
        _ => "None".to_string(),
    };
    if let Some(api) = profile.api
        && (method.media_upload.is_some() || method.use_media_download_service)
    {
        return Err(refused(format!(
            "{} takes a media upload or uses the download service, which droidless-play builds on the publisher host alone, not for the {api} API",
            method.id
        )));
    }
    if let Some(media) = &method.media_upload {
        if method.http_method != "POST" {
            return Err(refused(format!(
                "{} takes a media upload with the method {}, where an upload is a POST",
                method.id, method.http_method
            )));
        }
        imports.call.insert("MediaSpec");
        let accept: Vec<String> = media
            .accept
            .iter()
            .map(|kind| format!("{kind:?}"))
            .collect();
        return Ok(format!(
            "Call::upload({}, MediaSpec {{ max_size: {}, accept: &[{}], has_metadata: {} }}, {answer})",
            path(method, &media.path, arguments, imports)?,
            media.max_size,
            accept.join(", "),
            method.request.is_some()
        ));
    }
    if method.use_media_download_service {
        if method.http_method != "GET" || !method.supports_media_download {
            return Err(refused(format!(
                "{} uses the download service with the method {}, where a download is a GET that supports media download",
                method.id, method.http_method
            )));
        }
        return Ok(format!(
            "Call::download_service({}, {answer})",
            path(method, &method.path, arguments, imports)?
        ));
    }
    let verb = match method.http_method.as_str() {
        "GET" => "Get",
        "POST" => "Post",
        "PUT" => "Put",
        "PATCH" => "Patch",
        "DELETE" => "Delete",
        other => {
            return Err(refused(format!(
                "{} uses the HTTP method {other}, which droidless-play-gen does not know",
                method.id
            )));
        }
    };
    imports.http.insert("Method");
    let path = path(method, &method.path, arguments, imports)?;
    Ok(match profile.api {
        None => format!("Call::new(Method::{verb}, {path}, {answer})"),
        Some(api) => {
            imports.call.insert("Api");
            format!("Call::at(Api::{api}, Method::{verb}, {path}, {answer})")
        }
    })
}

/// The path `template` as a string literal, or a `format!` that puts each `{name}` through
/// `segment` and each `{+name}` through `reserved`. Every path parameter must be in it.
fn path(
    method: &Method,
    template: &str,
    arguments: &[Argument<'_>],
    imports: &mut Imports,
) -> Result<String> {
    let malformed = || {
        refused(format!(
            "{} has the path {template}, whose braces droidless-play-gen cannot read",
            method.id
        ))
    };
    let mut pattern = String::new();
    let mut pieces = Vec::new();
    let mut used = BTreeSet::new();
    let mut rest = template;
    while let Some((before, after)) = rest.split_once('{') {
        if before.contains('}') {
            return Err(malformed());
        }
        pattern.push_str(before);
        pattern.push_str("{}");
        let (inner, next) = after.split_once('}').ok_or_else(malformed)?;
        let (function, wire) = match inner.strip_prefix('+') {
            Some(wire) => ("reserved", wire),
            None => ("segment", inner),
        };
        let argument = arguments
            .iter()
            .find(|argument| argument.wire == wire && argument.location == "path")
            .ok_or_else(|| {
                refused(format!(
                    "{} has {{{inner}}} in its path, which is none of its path parameters",
                    method.id
                ))
            })?;
        imports.call.insert(function);
        used.insert(wire);
        pieces.push(format!(
            "{function}({wire:?}, {})?",
            argument.shape.text(&argument.name)
        ));
        rest = next;
    }
    if rest.contains('}') {
        return Err(malformed());
    }
    pattern.push_str(rest);
    if let Some(unused) = arguments
        .iter()
        .find(|argument| argument.location == "path" && !used.contains(argument.wire))
    {
        return Err(refused(format!(
            "{} has the path parameter {}, which its path {template} does not hold",
            method.id, unused.wire
        )));
    }
    if pieces.is_empty() {
        return Ok(format!("{pattern:?}"));
    }
    Ok(format!("&format!({pattern:?}, {})", pieces.join(", ")))
}

/// How the answers of a list come page by page, when they do: the page token is a query
/// parameter (a purchase method's path `token` is not one), and the answer carries the next.
fn paging(doc: &Document, method: &Method) -> Option<&'static str> {
    let answers = |field: &str| {
        method
            .response
            .as_ref()
            .and_then(|response| doc.schemas.get(response))
            .is_some_and(|schema| schema.properties.contains_key(field))
    };
    let asks = |wire: &str| {
        method
            .parameters
            .get(wire)
            .is_some_and(|parameter| parameter.location == "query")
    };
    if asks("pageToken") && answers("nextPageToken") {
        Some("PageToken")
    } else if asks("token") && answers("tokenPagination") {
        Some("TokenPagination")
    } else {
        None
    }
}

/// What a module imports, by crate; each list is sorted.
#[derive(Default)]
struct Imports {
    core: BTreeSet<&'static str>,
    http: BTreeSet<&'static str>,
    call: BTreeSet<&'static str>,
    types: BTreeSet<String>,
}

impl Imports {
    /// Claims every imported name, so a local item of the same name is refused.
    fn claim(&self, types: &mut Names, values: &mut Names) -> Result<()> {
        for name in self.core.iter().chain(&self.http).chain(&self.call) {
            let names = if name.starts_with(|c: char| c.is_ascii_lowercase()) {
                &mut *values
            } else {
                &mut *types
            };
            names.claim(name, "an import")?;
        }
        for name in &self.types {
            types.claim(name, &format!("the schema type {name}"))?;
        }
        Ok(())
    }

    fn text(&self, profile: &Profile) -> String {
        let mut external = String::new();
        line(&mut external, "droidless_core", self.core.iter().copied());
        line(&mut external, "droidless_http", self.http.iter().copied());
        let mut internal = String::new();
        line(&mut internal, "crate::call", self.call.iter().copied());
        line(
            &mut internal,
            &format!("{}::types", profile.module),
            self.types.iter().map(String::as_str),
        );
        [external, internal]
            .into_iter()
            .filter(|group| !group.is_empty())
            .map(|group| format!("{group}\n"))
            .collect()
    }
}

/// `use <from>::<name>;` or `use <from>::{<names>};`, nothing when there are no names.
fn line<'a>(out: &mut String, from: &str, names: impl Iterator<Item = &'a str>) {
    let names: Vec<&str> = names.collect();
    match names.as_slice() {
        [] => {}
        [name] => out.push_str(&format!("use {from}::{name};\n")),
        names => out.push_str(&format!("use {from}::{{{}}};\n", names.join(", "))),
    }
}

/// The names of one namespace of a module, each with where it came from, so two items with one
/// name are refused instead of written twice.
struct Names {
    module: String,
    kind: &'static str,
    taken: BTreeMap<String, String>,
}

impl Names {
    fn new(module: &str, kind: &'static str) -> Self {
        Self {
            module: module.to_string(),
            kind,
            taken: BTreeMap::new(),
        }
    }

    fn claim(&mut self, name: &str, origin: &str) -> Result<()> {
        if let Some(other) = self.taken.get(name) {
            return Err(refused(format!(
                "{other} and {origin} both give the {} name {name} in {}",
                self.kind, self.module
            )));
        }
        self.taken.insert(name.to_string(), origin.to_string());
        Ok(())
    }
}

#[cfg(test)]
#[path = "methods_test.rs"]
mod tests;
