//! `play/` read into memory: the texts, the images with their hashes, the locks.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use droidless_core::{Error, Result, Stage, fs};

use crate::app::{AppFile, load_app};
use crate::catalog::CatalogFile;
use crate::content_rating::ContentRatingDoc;
use crate::image::{ImageFile, ImageKind, image_info, sha256_hex};
use crate::layout::{Slot, classify, is_locale_file};
use crate::lock::{DATA_SAFETY_LOCK, MEDIA_LOCK, MediaLock, parse_data_safety_lock};
use crate::parts::{Part, Parts};
use crate::project::not_utf8;
use crate::text::{TextField, TextFile, normalise};

/// One locale's directory under `listings/`.
#[derive(Debug, Clone)]
pub struct LocaleDir {
    pub locale: String,
    pub texts: BTreeMap<TextField, TextFile>,
    /// Screenshots in file-name order; a single image's list holds that one file.
    pub images: BTreeMap<ImageKind, Vec<ImageFile>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnreadWhy {
    /// A file of a locale that is none of the listing's.
    File,
    /// A directory under `screenshots/` that is no image type.
    ImageType,
    /// A `.yaml` file, or a `.yml` in another case, in a catalog directory.
    CatalogYaml(Part),
}

/// Something in a locale directory that droidless does not read.
#[derive(Debug, Clone)]
pub struct Unread {
    pub path: PathBuf,
    pub why: UnreadWhy,
}

#[derive(Debug, Clone)]
pub struct DataSafetyFile {
    pub path: PathBuf,
    pub bytes: Vec<u8>,
    pub sha256: String,
}

/// What `play/` holds. Every path is `root` joined with the name under it.
#[derive(Debug, Clone)]
pub struct PlayDir {
    pub root: PathBuf,
    pub app: Option<AppFile>,
    pub listings: BTreeMap<String, LocaleDir>,
    pub release_notes: BTreeMap<String, TextFile>,
    pub data_safety: Option<DataSafetyFile>,
    pub media_lock: MediaLock,
    pub data_safety_lock: Option<String>,
    /// `content-rating.yml`, the content-rating questionnaire's answers.
    pub content_rating: Option<ContentRatingDoc>,
    pub unread: Vec<Unread>,
    /// `products/<id>.yml`, by ID.
    pub products: BTreeMap<String, CatalogFile>,
    /// `subscriptions/<id>.yml`, by ID.
    pub subscriptions: BTreeMap<String, CatalogFile>,
    /// The catalog parts whose files were read, or whose directory does not exist, so that
    /// `products` and `subscriptions` hold all there is. [`load`] reads none, and a part it
    /// did not read is never planned as an empty catalog (see [`Parts::reads`]).
    pub catalog_read: BTreeSet<Part>,
}

fn shown(name: &str) -> String {
    format!("play/{name}")
}

fn read_text(path: PathBuf) -> Result<TextFile> {
    let text = String::from_utf8(fs::read(&path)?)
        .ok()
        .map(|text| normalise(&text));
    Ok(TextFile { path, text })
}

fn read_image(path: PathBuf) -> Result<ImageFile> {
    let bytes = fs::read(&path)?;
    Ok(ImageFile {
        size: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
        sha256: sha256_hex(&bytes),
        info: image_info(&bytes),
        path,
    })
}

fn read_utf8(path: &Path, name: &str) -> Result<String> {
    String::from_utf8(fs::read(path)?).map_err(|_| not_utf8(&shown(name)))
}

/// A directory where a text or a single image is expected, from a file found inside it.
fn directory_in_place_of_file(root: &Path, components: &[&str]) -> Option<Error> {
    let ["listings", locale, name, _, ..] = components else {
        return None;
    };
    if !is_locale_file(name) {
        return None;
    }
    let path = root.join("listings").join(locale).join(name);
    Some(
        Error::new(Stage::Config, format!("{} is a directory", path.display()))
            .with_fix("make it a file"),
    )
}

fn locale_of<'a>(listings: &'a mut BTreeMap<String, LocaleDir>, locale: &str) -> &'a mut LocaleDir {
    listings
        .entry(locale.to_string())
        .or_insert_with(|| LocaleDir {
            locale: locale.to_string(),
            texts: BTreeMap::new(),
            images: BTreeMap::new(),
        })
}

/// Reads `root` (the `play/` directory), or `None` when it is absent. A symlink anywhere in it
/// is a config error. The catalog files are not read: see [`load_for`].
pub fn load(root: &Path) -> Result<Option<PlayDir>> {
    load_with(root, |_| false)
}

/// As [`load`], and reads the files of each catalog part `parts` reads (see [`Parts::reads`]):
/// named, or its directory exists. A catalog file of another part is neither read nor refused.
pub fn load_for(root: &Path, parts: &Parts) -> Result<Option<PlayDir>> {
    load_with(root, |part| parts.reads_at(part, root))
}

fn load_with(root: &Path, catalog: impl Fn(Part) -> bool) -> Result<Option<PlayDir>> {
    if !fs::exists(root) {
        return Ok(None);
    }
    let mut play = PlayDir {
        root: root.to_path_buf(),
        app: load_app(root)?,
        listings: BTreeMap::new(),
        release_notes: BTreeMap::new(),
        data_safety: None,
        media_lock: MediaLock::default(),
        data_safety_lock: None,
        content_rating: None,
        unread: Vec::new(),
        products: BTreeMap::new(),
        subscriptions: BTreeMap::new(),
        catalog_read: [Part::Products, Part::Subscriptions]
            .into_iter()
            .filter(|part| catalog(*part) || !fs::is_dir(&root.join(part.as_str())))
            .collect(),
    };
    let mut unknown_types = BTreeSet::new();
    for relative in fs::walk(root)? {
        let names: Vec<String> = relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        if let Some(error) = directory_in_place_of_file(root, &names) {
            return Err(error);
        }
        let path = root.join(&relative);
        match classify(&names) {
            Slot::App | Slot::Kept => {}
            Slot::MediaLock => {
                let text = read_utf8(&path, MEDIA_LOCK)?;
                play.media_lock = MediaLock::parse(&text, &shown(MEDIA_LOCK))?;
            }
            Slot::DataSafetyLock => {
                let text = read_utf8(&path, DATA_SAFETY_LOCK)?;
                play.data_safety_lock =
                    Some(parse_data_safety_lock(&text, &shown(DATA_SAFETY_LOCK))?);
            }
            Slot::DataSafetyCsv => {
                let bytes = fs::read(&path)?;
                play.data_safety = Some(DataSafetyFile {
                    sha256: sha256_hex(&bytes),
                    bytes,
                    path,
                });
            }
            Slot::ContentRating => {
                let bytes = fs::read(&path)?;
                play.content_rating = Some(ContentRatingDoc {
                    sha256: sha256_hex(&bytes),
                    bytes,
                    path,
                });
            }
            Slot::Catalog(part, _) | Slot::CatalogYaml(part) if !catalog(part) => {}
            Slot::Catalog(part, stem) => {
                let file = CatalogFile::read(path, stem, &shown(&names.join("/")))?;
                let files = if part == Part::Products {
                    &mut play.products
                } else {
                    &mut play.subscriptions
                };
                files.insert(stem.to_string(), file);
            }
            Slot::CatalogYaml(part) => play.unread.push(Unread {
                path,
                why: UnreadWhy::CatalogYaml(part),
            }),
            Slot::ReleaseNotes(locale) => {
                play.release_notes
                    .insert(locale.to_string(), read_text(path)?);
            }
            Slot::Text(locale, field) => {
                locale_of(&mut play.listings, locale)
                    .texts
                    .insert(field, read_text(path)?);
            }
            Slot::Single(locale, kind) | Slot::Screenshot(locale, kind) => {
                locale_of(&mut play.listings, locale)
                    .images
                    .entry(kind)
                    .or_default()
                    .push(read_image(path)?);
            }
            Slot::UnknownType(locale) => {
                locale_of(&mut play.listings, locale);
                if let Some(directory) = path.parent()
                    && unknown_types.insert(directory.to_path_buf())
                {
                    play.unread.push(Unread {
                        path: directory.to_path_buf(),
                        why: UnreadWhy::ImageType,
                    });
                }
            }
            Slot::Unread(locale) => {
                locale_of(&mut play.listings, locale);
                play.unread.push(Unread {
                    path,
                    why: UnreadWhy::File,
                });
            }
        }
    }
    for locale in play.listings.values_mut() {
        for files in locale.images.values_mut() {
            files.sort_by(|a, b| {
                let name =
                    |file: &ImageFile| file.path.file_name().map(|n| n.as_encoded_bytes().to_vec());
                name(a).cmp(&name(b))
            });
        }
    }
    Ok(Some(play))
}

#[cfg(test)]
#[path = "tree_test.rs"]
mod tests;
