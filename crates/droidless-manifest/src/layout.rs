//! Where each file of `play/` lives, and which part owns it.

use std::path::Path;

use crate::app::APP_FILE;
use crate::catalog::{PRODUCTS_DIR, SUBSCRIPTIONS_DIR};
use crate::content_rating::CONTENT_RATING;
use crate::image::{ImageFormat, ImageKind};
use crate::lock::{DATA_SAFETY_LOCK, MEDIA_LOCK};
use crate::parts::Part;
use crate::text::TextField;

pub const PLAY_DIR: &str = "play";
pub const DATA_SAFETY: &str = "data-safety.csv";

/// A place in `play/`, from a path's components.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Slot<'a> {
    App,
    MediaLock,
    DataSafetyCsv,
    DataSafetyLock,
    /// `content-rating.yml`: the questionnaire's answers, which pull leaves as they are.
    ContentRating,
    ReleaseNotes(&'a str),
    Text(&'a str, TextField),
    /// An icon, feature graphic or TV banner.
    Single(&'a str, ImageKind),
    /// A file inside `screenshots/<wire type>/`.
    Screenshot(&'a str, ImageKind),
    /// A directory under `screenshots/` that is no wire type.
    UnknownType(&'a str),
    /// A file under `listings/<locale>/` that is none of the above.
    Unread(&'a str),
    /// A `.yml` file directly in `products/` or `subscriptions/`, with its stem.
    Catalog(Part, &'a str),
    /// A YAML file in one of them that droidless does not read: `.yaml`, or `.yml` in another
    /// case (`.YML`), which would otherwise vanish from the catalog unseen.
    CatalogYaml(Part),
    /// What droidless keeps as it is.
    Kept,
}

/// The kind of a single image's file name (`icon.png`), whatever the extension's case.
fn single_kind(name: &str) -> Option<ImageKind> {
    let (stem, extension) = name.rsplit_once('.')?;
    ["png", "jpg", "jpeg"]
        .iter()
        .any(|known| extension.eq_ignore_ascii_case(known))
        .then(|| {
            ImageKind::ALL
                .into_iter()
                .find(|kind| kind.single_stem() == Some(stem))
        })?
}

/// Whether `name` ends in `.yml` or `.yaml`, in any case.
fn is_yaml_name(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, extension)| {
        extension.eq_ignore_ascii_case("yml") || extension.eq_ignore_ascii_case("yaml")
    })
}

fn text_field(name: &str) -> Option<TextField> {
    TextField::ALL
        .into_iter()
        .find(|field| field.file_name() == name)
}

/// Whether `name` is a file of a locale that is a file, not a directory: a text or a single image.
pub(crate) fn is_locale_file(name: &str) -> bool {
    text_field(name).is_some() || single_kind(name).is_some()
}

/// What `components` (a path under `play/`, one name per element) is.
pub(crate) fn classify<'a>(components: &[&'a str]) -> Slot<'a> {
    if components.iter().any(|name| name.starts_with('.')) {
        return Slot::Kept;
    }
    match components {
        [name] if *name == APP_FILE => Slot::App,
        [name] if *name == MEDIA_LOCK => Slot::MediaLock,
        [name] if *name == DATA_SAFETY => Slot::DataSafetyCsv,
        [name] if *name == DATA_SAFETY_LOCK => Slot::DataSafetyLock,
        [name] if *name == CONTENT_RATING => Slot::ContentRating,
        [dir @ (PRODUCTS_DIR | SUBSCRIPTIONS_DIR), file] => {
            let part = if *dir == PRODUCTS_DIR {
                Part::Products
            } else {
                Part::Subscriptions
            };
            if let Some(stem) = file.strip_suffix(".yml") {
                Slot::Catalog(part, stem)
            } else if is_yaml_name(file) {
                Slot::CatalogYaml(part)
            } else {
                Slot::Kept
            }
        }
        ["release-notes", file] => file
            .strip_suffix(".txt")
            .map_or(Slot::Kept, Slot::ReleaseNotes),
        ["listings", locale, file] => {
            if let Some(field) = text_field(file) {
                Slot::Text(locale, field)
            } else if let Some(kind) = single_kind(file) {
                Slot::Single(locale, kind)
            } else {
                Slot::Unread(locale)
            }
        }
        ["listings", locale, "screenshots", kind, _file] => ImageKind::from_wire(kind)
            .filter(|kind| kind.single_stem().is_none())
            .map_or(Slot::UnknownType(locale), |kind| {
                Slot::Screenshot(locale, kind)
            }),
        ["listings", locale, _, ..] => Slot::Unread(locale),
        _ => Slot::Kept,
    }
}

/// The part that owns `relative` (a path under `play/`); `None` for a file droidless keeps as it
/// is, and for the ones pull never writes.
#[must_use]
pub fn owner(relative: &Path) -> Option<Part> {
    let names: Vec<String> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    match classify(&names) {
        Slot::App => Some(Part::Details),
        Slot::MediaLock | Slot::Single(..) | Slot::Screenshot(..) => Some(Part::Media),
        Slot::Text(..) => Some(Part::Text),
        Slot::Catalog(part, _) => Some(part),
        _ => None,
    }
}

/// The file name of the image at `position` (1-based) of `kind`: `icon.png` for a single image;
/// `NN-<rest>` for a screenshot, `<rest>` being `keep`'s text after its `NN-` (the whole name
/// when it has none), or `<sha8>.<ext>`.
#[must_use]
pub fn image_name(
    kind: ImageKind,
    position: usize,
    keep: Option<&str>,
    sha256: &str,
    format: ImageFormat,
) -> String {
    let extension = format.extension();
    if let Some(stem) = kind.single_stem() {
        return format!("{stem}.{extension}");
    }
    let rest = keep
        .map(after_position)
        .filter(|rest| !rest.is_empty())
        .map_or_else(
            || format!("{}.{extension}", sha256.get(..8).unwrap_or(sha256)),
            str::to_string,
        );
    format!("{position:02}-{rest}")
}

/// `name` without a leading `NN-` (digits, then a dash).
fn after_position(name: &str) -> &str {
    let digits = name.bytes().take_while(u8::is_ascii_digit).count();
    match name.get(digits..).and_then(|rest| rest.strip_prefix('-')) {
        Some(rest) if digits > 0 => rest,
        _ => name,
    }
}

#[cfg(test)]
#[path = "layout_test.rs"]
mod tests;
