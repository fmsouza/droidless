//! Play's side of the listing, read inside an edit.

use std::collections::{BTreeMap, BTreeSet};

use droidless_core::{Error, Result, Stage};
use droidless_manifest::{ImageKind, Part, Parts};
use droidless_play::Edit;
use droidless_play::generated::edits::{details, images, listings};
use droidless_play::types::{AppDetails, Image, Listing};

/// What Play holds of the listing, as it answered.
#[derive(Debug, Clone, Default)]
pub struct Remote {
    pub details: AppDetails,
    /// By language.
    pub listings: BTreeMap<String, Listing>,
    /// The images of a locale and a type, in the order Play lists them; read only when media is
    /// asked.
    pub images: BTreeMap<(String, ImageKind), Vec<Image>>,
}

/// Reads Play's listing inside `edit`: details, then the listings, then — when media is asked —
/// `images.list` for each kind of [`ImageKind::ALL`] of each locale in `image_locales` (all when
/// `None`) that Play has, locales in sorted order.
///
/// # Errors
///
/// Fails in the `account` stage when Google refuses a read or lists a listing without a language.
pub fn read_remote(
    edit: &Edit<'_>,
    parts: &Parts,
    image_locales: Option<&BTreeSet<String>>,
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
        by_language.insert(language, listing);
    }
    let mut remote = Remote {
        details,
        listings: by_language,
        images: BTreeMap::new(),
    };
    if parts.has(Part::Media) {
        let locales: Vec<String> = remote
            .listings
            .keys()
            .filter(|locale| image_locales.is_none_or(|asked| asked.contains(*locale)))
            .cloned()
            .collect();
        for locale in locales {
            for kind in ImageKind::ALL {
                let kind_name = images::ImageType::parse(kind.wire());
                let call = images::list(package, edit.id(), &locale, &kind_name)?;
                let listed = edit.call(call)?;
                remote
                    .images
                    .insert((locale.clone(), kind), listed.images.unwrap_or_default());
            }
        }
    }
    Ok(remote)
}

#[cfg(test)]
#[path = "remote_test.rs"]
mod tests;
