//! Play's side of the listing, read inside an edit.

use std::collections::{BTreeMap, BTreeSet};

use droidless_core::{Error, Result, Stage, quoted};
use droidless_manifest::{ImageKind, Part, Parts, is_locale_code};
use droidless_play::Edit;
use droidless_play::generated::edits::{details, images, listings};
use droidless_play::types::{AppDetails, Image, Listing};

use crate::catalog::Catalog;
use crate::pool::each_group;

/// The images of a locale and a type, in the order Play lists them.
type Images = BTreeMap<(String, ImageKind), Vec<Image>>;

/// What Play holds of the listing, as it answered.
#[derive(Debug, Clone, Default)]
pub struct Remote {
    pub details: AppDetails,
    /// By language.
    pub listings: BTreeMap<String, Listing>,
    /// The images of a locale and a type, in the order Play lists them; read only when media is
    /// asked.
    pub images: Images,
    /// The one-time products and subscriptions, read outside the edit by
    /// [`read_catalog`](crate::read_catalog).
    pub catalog: Catalog,
}

/// Reads Play's listing inside `edit`: details, then the listings, then — when media is asked —
/// `images.list` for each kind of [`ImageKind::ALL`] of each locale in `image_locales` (all when
/// `None`) that Play has, and of Play's default language even when it is not among them (D24).
/// The languages are read `workers` at a time; one language's kinds are
/// read in order by one worker.
///
/// # Errors
///
/// Fails in the `account` stage when Google refuses a read, lists a listing without a language,
/// or lists one whose language is not a language code (a pull names a directory after it).
pub fn read_remote(
    edit: &Edit<'_>,
    parts: &Parts,
    image_locales: Option<&BTreeSet<String>>,
    workers: usize,
) -> Result<Remote> {
    let package = edit.package();
    let details = edit.call(details::get(package, edit.id())?)?;
    let answer = edit.call(listings::list(package, edit.id())?)?;
    let mut by_language = BTreeMap::new();
    for listing in answer.listings.unwrap_or_default() {
        let Some(language) = listing.language.clone() else {
            return Err(
                Error::new(Stage::Account, "Play listed a listing without a language")
                    .with_fix("run droidless live-check, and report it"),
            );
        };
        // The language becomes a directory name in a pull, so Play's word is not trusted as one.
        if !is_locale_code(&language) {
            return Err(Error::new(
                Stage::Account,
                format!(
                    "Play listed the language {:?}, which droidless cannot name a directory after",
                    quoted(&language, 40)
                ),
            )
            .with_fix("run droidless live-check, and report it"));
        }
        by_language.insert(language, listing);
    }
    let mut remote = Remote {
        details,
        listings: by_language,
        images: BTreeMap::new(),
        catalog: Catalog::default(),
    };
    if parts.has(Part::Media) {
        let default = remote.details.default_language.as_deref();
        let locales: Vec<String> = remote
            .listings
            .keys()
            .filter(|locale| {
                image_locales.is_none_or(|asked| asked.contains(*locale))
                    || default == Some(locale.as_str())
            })
            .cloned()
            .collect();
        let work = |locale: String| read_images(edit, &locale);
        for read in each_group(workers, locales, &work)? {
            remote.images.extend(read);
        }
    }
    Ok(remote)
}

/// The images of each kind of `locale`, in the kinds' order.
fn read_images(edit: &Edit<'_>, locale: &str) -> Result<Images> {
    let mut read = Images::new();
    for kind in ImageKind::ALL {
        let kind_name = images::ImageType::parse(kind.wire());
        let call = images::list(edit.package(), edit.id(), locale, &kind_name)?;
        let mut listed = edit.call(call)?.images.unwrap_or_default();
        // Play's hash is compared with the local lower-case hex, so it is read as such.
        for image in &mut listed {
            image.sha256 = image.sha256.take().map(|hash| hash.to_ascii_lowercase());
        }
        read.insert((locale.to_string(), kind), listed);
    }
    Ok(read)
}

#[cfg(test)]
#[path = "remote_test.rs"]
mod tests;
