//! The listing checked against Play's limits, before anything is sent.

use std::path::Path;

use serde::Serialize;

use crate::app::{APP_FILE, package_conflict};
use crate::catalog::catalog_findings;
use crate::content_rating::CONTENT_RATING;
use crate::csv::{CsvProblem, csv_rows};
use crate::image::{ImageFile, ImageFormat, ImageKind};
use crate::parts::{Part, Parts, WebPart};
use crate::project::ProjectFile;
use crate::text::{RELEASE_NOTES_LIMIT, TextField, TextFile, char_count};
use crate::tree::PlayDir;
use crate::tree::{LocaleDir, UnreadWhy};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

/// Something wrong with the listing; `path` is shown as `play/…`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub severity: Severity,
    pub part: Option<Part>,
    pub path: String,
    pub message: String,
}

/// The most bytes Play takes of one image (the pinned API).
const IMAGE_LIMIT: u64 = 15_728_640;
const ICON_LIMIT: u64 = 1_048_576;
const SCREENSHOT_LIMIT: u64 = 8_388_608;
const SCREENSHOTS_PER_TYPE: usize = 8;
const SIDE_RANGE: std::ops::RangeInclusive<u32> = 320..=3840;
const YOUTUBE_HOSTS: [&str; 4] = [
    "youtube.com",
    "www.youtube.com",
    "m.youtube.com",
    "youtu.be",
];
const UNREAD_MESSAGE: &str = "droidless does not read this file; it is kept as it is";
const IMAGE_TYPES: &str =
    "phoneScreenshots, sevenInchScreenshots, tenInchScreenshots, tvScreenshots or wearScreenshots";

#[derive(Default)]
struct Findings(Vec<Finding>);

impl Findings {
    fn add(&mut self, severity: Severity, part: Option<Part>, path: &str, message: String) {
        self.0.push(Finding {
            severity,
            part,
            path: path.to_string(),
            message,
        });
    }

    fn error(&mut self, part: Option<Part>, path: &str, message: impl Into<String>) {
        self.add(Severity::Error, part, path, message.into());
    }

    fn warn(&mut self, part: Option<Part>, path: &str, message: impl Into<String>) {
        self.add(Severity::Warning, part, path, message.into());
    }
}

/// `path` as the project shows it: `play/` and the names under `root`.
fn shown(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).map_or_else(
        |_| path.display().to_string(),
        |relative| {
            let names: Vec<String> = relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect();
            format!("play/{}", names.join("/"))
        },
    )
}

/// Everything wrong with `dir`, errors and warnings, for the `parts` asked, sorted by path and
/// then message.
#[must_use]
pub fn validate(dir: &PlayDir, project: Option<&ProjectFile>, parts: &Parts) -> Vec<Finding> {
    let mut found = Findings::default();
    if let Some((from_project, from_app)) = package_conflict(project, dir.app.as_ref()) {
        found.error(
            None,
            &format!("play/{APP_FILE}"),
            format!("droidless.yml is for {from_project} but play/{APP_FILE} is for {from_app}"),
        );
    }
    if let Some(language) = dir
        .app
        .as_ref()
        .and_then(|app| app.default_language.as_deref())
        && !dir.listings.contains_key(language)
    {
        found.warn(
            Some(Part::Details),
            &format!("play/{APP_FILE}"),
            format!("defaultLanguage is {language}, but play/listings/{language} does not exist"),
        );
    }
    if let Some(declarations) = dir.app.as_ref().and_then(|app| app.declarations.as_ref())
        && parts.web(dir.app.as_ref()).contains(&WebPart::Declarations)
    {
        for problem in declarations.validate() {
            found.error(None, &format!("play/{APP_FILE}"), problem);
        }
        if declarations.content_rating.is_some() {
            content_rating_findings(dir, &mut found);
        }
    }
    for locale in dir.listings.values() {
        locale_findings(dir, locale, &mut found);
    }
    for file in dir.release_notes.values() {
        release_notes_findings(&dir.root, file, &mut found);
    }
    for unread in &dir.unread {
        let path = shown(&dir.root, &unread.path);
        match unread.why {
            UnreadWhy::File => found.warn(None, &path, UNREAD_MESSAGE),
            UnreadWhy::ImageType => {
                let name = unread
                    .path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                found.error(
                    Some(Part::Media),
                    &path,
                    format!("{name} is not an image type; use {IMAGE_TYPES}"),
                );
            }
            UnreadWhy::CatalogYaml(part) => {
                // An error, not a warning: under --prune, the item it holds would be deleted.
                if parts.reads(part, dir) {
                    found.error(
                        Some(part),
                        &path,
                        "is not read: droidless reads .yml files — rename it",
                    );
                }
            }
        }
    }
    if let Some(file) = &dir.data_safety {
        found.0.extend(data_safety_findings(
            &file.bytes,
            &shown(&dir.root, &file.path),
        ));
    }
    for (part, files) in [
        (Part::Products, &dir.products),
        (Part::Subscriptions, &dir.subscriptions),
    ] {
        if parts.reads(part, dir) {
            for file in files.values() {
                found
                    .0
                    .extend(catalog_findings(part, file, &shown(&dir.root, &file.path)));
            }
        }
    }
    let mut findings = found.0;
    findings.retain(|finding| finding.part.is_none_or(|part| parts.has(part)));
    findings.sort_by(|a, b| a.path.cmp(&b.path).then_with(|| a.message.cmp(&b.message)));
    findings
}

#[must_use]
pub fn errors(findings: &[Finding]) -> usize {
    findings
        .iter()
        .filter(|finding| finding.severity == Severity::Error)
        .count()
}

/// Whether `name` has the shape of a language code Play uses (`en`, `en-US`, `es-419`), which is
/// also what a `listings/` directory may be called.
#[must_use]
pub fn is_locale_code(name: &str) -> bool {
    let (language, region) = match name.split_once('-') {
        Some((language, region)) => (language, Some(region)),
        None => (name, None),
    };
    let language_ok =
        (2..=3).contains(&language.len()) && language.bytes().all(|b| b.is_ascii_lowercase());
    let region_ok = region.is_none_or(|region| {
        (region.len() == 2 && region.bytes().all(|b| b.is_ascii_uppercase()))
            || (region.len() == 3 && region.bytes().all(|b| b.is_ascii_digit()))
    });
    language_ok && region_ok
}

fn is_youtube(address: &str) -> bool {
    let address = address.trim();
    let Some(rest) = address.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    !address.contains(char::is_whitespace)
        && YOUTUBE_HOSTS
            .iter()
            .any(|known| host.eq_ignore_ascii_case(known))
}

/// The content-rating answers that `declarations.contentRating` points to: present, and parsed.
fn content_rating_findings(dir: &PlayDir, found: &mut Findings) {
    let path = format!("play/{CONTENT_RATING}");
    match &dir.content_rating {
        None => found.error(
            None,
            &path,
            format!("declarations.contentRating names its answers, but play/{CONTENT_RATING} does not exist"),
        ),
        Some(doc) => {
            if let Err(error) = doc.parse() {
                // The finding names the file already: its message is the cause after the name.
                let cause = error.cause();
                let message = cause
                    .strip_prefix(&path)
                    .map_or(cause, |rest| rest.trim_start_matches(':').trim_start());
                found.error(None, &path, message.to_owned());
            }
        }
    }
}

fn locale_findings(dir: &PlayDir, locale: &LocaleDir, found: &mut Findings) {
    let name = &locale.locale;
    if !is_locale_code(name) {
        // No part owns a directory name, so every `--only` sees it.
        found.error(
            None,
            &format!("play/listings/{name}"),
            format!("{name} is not a language code Play uses, such as en-US or es-419"),
        );
    }
    for (field, file) in &locale.texts {
        text_findings(&dir.root, *field, file, found);
    }
    for (kind, files) in &locale.images {
        if let Some(stem) = kind.single_stem()
            && files.len() > 1
        {
            found.error(
                Some(Part::Media),
                &format!("play/listings/{name}/"),
                format!("holds two {stem} files; keep one"),
            );
        }
        if kind.single_stem().is_none() && files.len() > SCREENSHOTS_PER_TYPE {
            found.warn(
                Some(Part::Media),
                &format!("play/listings/{name}/screenshots/{}", kind.wire()),
                format!(
                    "holds {} screenshots; Play shows at most {SCREENSHOTS_PER_TYPE}",
                    files.len()
                ),
            );
        }
        for file in files {
            image_findings(&dir.root, *kind, file, found);
        }
    }
}

fn text_findings(root: &Path, field: TextField, file: &TextFile, found: &mut Findings) {
    let path = shown(root, &file.path);
    let part = Some(Part::Text);
    let Some(text) = &file.text else {
        found.error(part, &path, "is not UTF-8 text; save it as UTF-8");
        return;
    };
    if field == TextField::Title && text.trim().is_empty() {
        found.error(part, &path, "the title is empty");
    }
    if let Some(limit) = field.limit() {
        let count = char_count(text);
        if count > limit {
            found.error(
                part,
                &path,
                format!(
                    "{} is {count} characters; Play allows {limit}",
                    field.wire()
                ),
            );
        }
    }
    if field == TextField::VideoUrl && !text.trim().is_empty() && !is_youtube(text) {
        found.warn(
            part,
            &path,
            "is not a YouTube address; Play shows only YouTube videos",
        );
    }
}

fn release_notes_findings(root: &Path, file: &TextFile, found: &mut Findings) {
    let path = shown(root, &file.path);
    let Some(text) = &file.text else {
        found.error(None, &path, "is not UTF-8 text; save it as UTF-8");
        return;
    };
    if text.trim().is_empty() {
        found.error(
            None,
            &path,
            "release notes are empty; write them or remove the file",
        );
        return;
    }
    let count = char_count(text);
    if count > RELEASE_NOTES_LIMIT {
        found.error(
            None,
            &path,
            format!("release notes are {count} characters; Play allows {RELEASE_NOTES_LIMIT}"),
        );
    }
}

fn image_findings(root: &Path, kind: ImageKind, file: &ImageFile, found: &mut Findings) {
    let path = shown(root, &file.path);
    let part = Some(Part::Media);
    let Some(info) = file.info else {
        found.error(part, &path, "is not a PNG or JPEG image");
        return;
    };
    if file.size > IMAGE_LIMIT {
        found.error(
            part,
            &path,
            format!(
                "is {} bytes; Play takes images of at most {IMAGE_LIMIT}",
                file.size
            ),
        );
    }
    let (width, height) = (info.width, info.height);
    let size = format!("{width}×{height}");
    match kind {
        ImageKind::Icon => {
            if (width, height) != (512, 512) {
                found.warn(
                    part,
                    &path,
                    format!("is {size}; Play asks for a 512×512 icon"),
                );
            }
            if info.format != ImageFormat::Png {
                found.warn(part, &path, "is a JPEG image; Play asks for a PNG icon");
            }
            if file.size > ICON_LIMIT {
                found.warn(
                    part,
                    &path,
                    format!(
                        "is {} bytes; Play asks for an icon of at most {ICON_LIMIT}",
                        file.size
                    ),
                );
            }
        }
        ImageKind::FeatureGraphic => {
            if (width, height) != (1024, 500) {
                found.warn(
                    part,
                    &path,
                    format!("is {size}; Play asks for a 1024×500 feature graphic"),
                );
            }
            if info.alpha {
                found.warn(
                    part,
                    &path,
                    "has transparency; Play asks for a feature graphic without it",
                );
            }
        }
        ImageKind::TvBanner => {
            if (width, height) != (1280, 720) {
                found.warn(
                    part,
                    &path,
                    format!("is {size}; Play asks for a 1280×720 TV banner"),
                );
            }
        }
        _ => {
            if info.alpha {
                found.warn(
                    part,
                    &path,
                    "has transparency; Play asks for a screenshot without it",
                );
            }
            if !SIDE_RANGE.contains(&width) || !SIDE_RANGE.contains(&height) {
                found.warn(
                    part,
                    &path,
                    format!("is {size}; Play asks for sides of 320 to 3840 pixels"),
                );
            }
            if width.max(height) > width.min(height).saturating_mul(2) {
                found.warn(
                    part,
                    &path,
                    format!("is {size}; Play asks for a long side of at most twice the short side"),
                );
            }
            if file.size > SCREENSHOT_LIMIT {
                found.warn(
                    part,
                    &path,
                    format!(
                        "is {} bytes; Play asks for a screenshot of at most {SCREENSHOT_LIMIT}",
                        file.size
                    ),
                );
            }
            if kind == ImageKind::WearScreenshots && width != height {
                found.warn(
                    part,
                    &path,
                    format!("is {size}; Play asks for a square wear screenshot"),
                );
            }
        }
    }
}

/// The CSV rules on `bytes`, shown as `path`: UTF-8, not empty, quotes closed, every row as long
/// as the first. A byte-order mark is allowed (it is sent as it is).
#[must_use]
pub fn data_safety_findings(bytes: &[u8], path: &str) -> Vec<Finding> {
    let mut found = Findings::default();
    let part = Some(Part::DataSafety);
    let Ok(text) = std::str::from_utf8(bytes) else {
        found.error(part, path, "is not UTF-8 text; save it as UTF-8");
        return found.0;
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    match csv_rows(text) {
        Err(CsvProblem::OpenQuote { line }) => found.error(
            part,
            path,
            format!("has a quote that is not closed (line {line})"),
        ),
        Ok(rows) => {
            let Some(first) = rows.first() else {
                found.error(part, path, "is empty");
                return found.0;
            };
            for (index, row) in rows.iter().enumerate().skip(1) {
                if row.len() != first.len() {
                    found.error(
                        part,
                        path,
                        format!(
                            "row {} has {} fields; the first row has {}",
                            index.saturating_add(1),
                            row.len(),
                            first.len()
                        ),
                    );
                }
            }
        }
    }
    found.0
}

#[cfg(test)]
#[path = "validate_test.rs"]
mod tests;
