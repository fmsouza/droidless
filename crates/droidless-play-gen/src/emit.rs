//! The files of the generated surface, each starting with the generated header, and how they are
//! written into the generated directory.

use std::collections::BTreeMap;
use std::path::Path;

use droidless_core::{Random, Result, fs};

use crate::methods::resource_rs;
use crate::model::Document;
use crate::names::{ident, snake};
use crate::profile::{Profile, profile_of};
use crate::types::{refused, shapes_rs, types_rs};

/// `mod.rs`: the header, then `pub mod` for the profile's own modules and each resource, sorted.
pub(crate) fn mod_rs(doc: &Document, profile: &Profile) -> String {
    let mut modules: Vec<String> = profile
        .own_modules
        .iter()
        .map(|name| (*name).to_string())
        .collect();
    modules.extend(doc.resources.keys().map(|name| module_name(name)));
    modules.sort();
    let declarations: String = modules
        .iter()
        .map(|module| format!("pub mod {module};\n"))
        .collect();
    format!(
        "{}\n\n//! The `{}` API as the pinned discovery document describes it.\n\n{declarations}",
        profile.header(),
        doc.name
    )
}

/// Writes every generated file of `doc`'s profile into `out`, creating it when it is missing, and
/// removes the `.rs` files there that an earlier run generated (they start with the profile's
/// header) and this one did not write. A file without the header is never removed, so a wrong
/// `out` loses nothing, and a subdirectory is never entered, so another document's files under
/// it stay.
pub(crate) fn write(doc: &Document, out: &Path, random: &dyn Random) -> Result<()> {
    let profile = profile_of(doc)?;
    let header = profile.header();
    let files = files(doc, profile)?;
    fs::create_private_dir(out)?;
    for (name, text) in &files {
        fs::write_atomic(&out.join(name), text.as_bytes(), random)?;
    }
    for path in fs::list(out)? {
        let is_rust = path.extension().is_some_and(|extension| extension == "rs");
        let written = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| files.contains_key(name));
        if is_rust && !written && !fs::is_dir(&path) && is_generated(&path, &header)? {
            fs::remove(&path)?;
        }
    }
    Ok(())
}

/// Whether the file at `path` starts with `header`.
fn is_generated(path: &Path, header: &str) -> Result<bool> {
    let text = fs::read(path)?;
    Ok(text
        .split(|byte| *byte == b'\n')
        .next()
        .is_some_and(|first| first == header.as_bytes()))
}

/// Every generated file by its name in the generated directory.
fn files(doc: &Document, profile: &Profile) -> Result<BTreeMap<String, String>> {
    if doc.root_url != profile.root_url {
        return Err(refused(format!(
            "the document's rootUrl is {}, where droidless-play sends its calls to {}",
            doc.root_url, profile.root_url
        )));
    }
    let header = profile.header();
    let with_header = |body: &str| format!("{header}\n\n{body}");
    let mut files = BTreeMap::new();
    files.insert("mod.rs".to_string(), mod_rs(doc, profile));
    files.insert(
        "types.rs".to_string(),
        with_header(&types_rs(doc, profile)?),
    );
    files.insert(
        "shapes.rs".to_string(),
        with_header(&shapes_rs(doc, profile)?),
    );
    for name in doc.resources.keys() {
        let module = module_name(name);
        let bare = module.trim_start_matches("r#");
        let file = format!("{bare}.rs");
        if files.contains_key(&file) || profile.own_modules.contains(&bare) {
            return Err(refused(format!(
                "the resource {name} would be written to {file}, which another module of the generated code takes"
            )));
        }
        files.insert(file, with_header(&resource_rs(doc, profile, name)?));
    }
    Ok(files)
}

/// The Rust module of the top-level resource `name`.
fn module_name(name: &str) -> String {
    ident(&snake(name))
}

#[cfg(test)]
#[path = "emit_test.rs"]
mod tests;
