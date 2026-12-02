//! The plan for text, details and the web parts: what a push would change, from the local tree
//! and what Play holds.

use droidless_core::{Error, Result, Stage};
use droidless_manifest::{
    DATA_SAFETY, ImageFile, ImageKind, LocaleDir, Part, Parts, PlayDir, TextField, normalise,
};
use droidless_play::types::{AppDetails, Image, Listing};

use crate::catalog::plan_catalog;
use crate::plan::{Action, FieldChange, NotChecked, RemoteOnly, Step, StoreChange, StorePlan};
use crate::remote::Remote;

pub(crate) const WEB_REASON: &str =
    "needs a Play Console session, which droidless does not have yet";
pub(crate) const LISTING_CONSOLE: &str =
    "Play Console \u{203a} Grow users \u{203a} Store presence \u{203a} Main store listing";

/// What to compare, and whether to remove what only Play holds.
#[derive(Debug, Clone)]
pub struct PlanOptions {
    pub parts: Parts,
    pub prune: bool,
}

fn value(listing: &Listing, field: TextField) -> Option<&String> {
    match field {
        TextField::Title => listing.title.as_ref(),
        TextField::ShortDescription => listing.short_description.as_ref(),
        TextField::FullDescription => listing.full_description.as_ref(),
        TextField::VideoUrl => listing.video.as_ref(),
    }
}

fn set(listing: &mut Listing, field: TextField, text: String) {
    let slot = match field {
        TextField::Title => &mut listing.title,
        TextField::ShortDescription => &mut listing.short_description,
        TextField::FullDescription => &mut listing.full_description,
        TextField::VideoUrl => &mut listing.video,
    };
    *slot = Some(text);
}

/// The change of one locale's text, and the listing to put; `None` when nothing differs.
fn text_change(locale: &LocaleDir, on_play: Option<&Listing>) -> Option<(StoreChange, Step)> {
    let mut body = on_play.cloned().unwrap_or_else(|| Listing {
        language: Some(locale.locale.clone()),
        ..Listing::default()
    });
    let mut fields = Vec::new();
    for field in TextField::ALL {
        let Some(local) = locale
            .texts
            .get(&field)
            .and_then(|file| file.text.as_deref())
        else {
            continue;
        };
        let remote = on_play.and_then(|listing| value(listing, field));
        let remote_text = remote.map_or_else(String::new, |text| normalise(text));
        if normalise(local) != remote_text {
            fields.push(FieldChange {
                name: field.wire().to_string(),
                from: remote.cloned(),
                to: Some(local.to_string()),
            });
        }
        set(&mut body, field, local.to_string());
    }
    if fields.is_empty() {
        return None;
    }
    let change = StoreChange {
        action: if on_play.is_some() {
            Action::Update
        } else {
            Action::Create
        },
        part: Part::Text,
        subject: format!("listings/{}", locale.locale),
        fields,
    };
    let step = Step::PutListing {
        locale: locale.locale.clone(),
        body,
    };
    Some((change, step))
}

/// The change to the managed details, and the patch that sends it; `None` when none differs.
fn details_change(local: &PlayDir, remote: &AppDetails) -> Option<(StoreChange, Step)> {
    let app = local.app.as_ref()?;
    let contact = app.contact.as_ref();
    let managed = [
        (
            "defaultLanguage",
            app.default_language.as_ref(),
            remote.default_language.as_ref(),
        ),
        (
            "contactEmail",
            contact.and_then(|contact| contact.email.as_ref()),
            remote.contact_email.as_ref(),
        ),
        (
            "contactWebsite",
            contact.and_then(|contact| contact.website.as_ref()),
            remote.contact_website.as_ref(),
        ),
        (
            "contactPhone",
            contact.and_then(|contact| contact.phone.as_ref()),
            remote.contact_phone.as_ref(),
        ),
    ];
    let mut fields = Vec::new();
    let mut body = AppDetails::default();
    for (name, wanted, on_play) in managed {
        let Some(wanted) = wanted.filter(|wanted| Some(*wanted) != on_play) else {
            continue;
        };
        fields.push(FieldChange {
            name: name.to_string(),
            from: on_play.cloned(),
            to: Some(wanted.clone()),
        });
        let slot = match name {
            "defaultLanguage" => &mut body.default_language,
            "contactEmail" => &mut body.contact_email,
            "contactWebsite" => &mut body.contact_website,
            _ => &mut body.contact_phone,
        };
        *slot = Some(wanted.clone());
    }
    if fields.is_empty() {
        return None;
    }
    let change = StoreChange {
        action: Action::Update,
        part: Part::Details,
        subject: droidless_manifest::APP_FILE.to_string(),
        fields,
    };
    Some((change, Step::PatchDetails { body }))
}

/// The subject of a media group: `listings/<l>/screenshots/<type>` or `listings/<l>/<stem>` (D32).
pub(crate) fn media_subject(locale: &str, kind: ImageKind) -> String {
    kind.single_stem().map_or_else(
        || format!("listings/{locale}/screenshots/{}", kind.wire()),
        |stem| format!("listings/{locale}/{stem}"),
    )
}

/// A file as the diff names it: `play/` and its path under the tree.
pub(crate) fn shown(local: &PlayDir, file: &ImageFile) -> String {
    let relative = file.path.strip_prefix(&local.root).unwrap_or(&file.path);
    let parts: Vec<String> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    format!("{}/{}", droidless_manifest::PLAY_DIR, parts.join("/"))
}

/// One field per dropped or differing position; positions count from 1.
fn position_fields(
    local: &PlayDir,
    wanted: &[(&ImageFile, &str)],
    on_play: &[Image],
) -> Vec<FieldChange> {
    (0..wanted.len().max(on_play.len()))
        .filter_map(|index| {
            let remote = on_play.get(index);
            let local_at = wanted.get(index);
            let remote_hash = remote.and_then(|image| image.sha256.as_deref());
            if local_at.map(|(_, hash)| *hash) == remote_hash && local_at.is_some() {
                return None;
            }
            Some(FieldChange {
                name: index.saturating_add(1).to_string(),
                from: remote.map(|_| {
                    remote_hash.map_or_else(
                        || "(no hash from Play)".to_string(),
                        |hash| format!("sha256:{hash}"),
                    )
                }),
                to: local_at.map(|(file, _)| shown(local, file)),
            })
        })
        .collect()
}

/// What one locale's images of one kind need: a change and the replacement it sends, or a note
/// that Play gave no hash. `None` when both sides agree.
enum Media {
    Same,
    Change(StoreChange, Step),
    NotChecked(NotChecked),
}

fn media_change(
    local: &PlayDir,
    locale: &LocaleDir,
    kind: ImageKind,
    files: &[ImageFile],
    on_play: &[Image],
) -> Media {
    let subject = media_subject(&locale.locale, kind);
    if on_play.iter().any(|image| image.sha256.is_none()) {
        return Media::NotChecked(NotChecked {
            part: Part::Media.as_str().to_string(),
            reason: format!("Play gave no SHA-256 for {subject}"),
            console: LISTING_CONSOLE.to_string(),
        });
    }
    let wanted: Vec<(&ImageFile, &str)> = files
        .iter()
        .map(|file| (file, local.media_lock.play_hash(&file.sha256)))
        .collect();
    let fields = position_fields(local, &wanted, on_play);
    if fields.is_empty() {
        return Media::Same;
    }
    let change = StoreChange {
        action: if on_play.is_empty() {
            Action::Create
        } else {
            Action::Update
        },
        part: Part::Media,
        subject,
        fields,
    };
    let step = Step::ReplaceImages {
        locale: locale.locale.clone(),
        kind,
        files: files.to_vec(),
        clear: !on_play.is_empty(),
    };
    Media::Change(change, step)
}

fn data_safety_change(local: &PlayDir) -> Option<(StoreChange, Step)> {
    let file = local.data_safety.as_ref()?;
    let lock = local.data_safety_lock.as_deref();
    if lock == Some(file.sha256.as_str()) {
        return None;
    }
    let change = StoreChange {
        action: if lock.is_some() {
            Action::Update
        } else {
            Action::Create
        },
        part: Part::DataSafety,
        subject: DATA_SAFETY.to_string(),
        fields: vec![FieldChange {
            name: "sha256".to_string(),
            from: lock.map(|hash| format!("sha256:{hash}")),
            to: Some(format!("sha256:{}", file.sha256)),
        }],
    };
    Some((change, Step::SendDataSafety))
}

fn default_language_error(locale: &str) -> Error {
    Error::new(
        Stage::Listing,
        format!("--prune would delete the listing of {locale}, the app's default language"),
    )
    .with_fix(format!(
        "change defaultLanguage in play/app.yml to another language (push sends it first unless --only leaves details out), or keep play/listings/{locale}"
    ))
}

/// What a push of `local` would change on Play, which holds `remote`.
///
/// # Errors
///
/// Fails in the `listing` stage when `--prune` would delete the listing of the language the app
/// will have as its default (D22), and when a catalog file has no `regionsVersion` as text, an
/// offer without `offerId`, or a state only Google sets that Play does not hold (D6).
pub fn plan(
    package: &str,
    local: &PlayDir,
    remote: &Remote,
    options: &PlanOptions,
) -> Result<StorePlan> {
    let parts = &options.parts;
    let mut plan = StorePlan::new(package);
    let mut puts = Vec::new();
    let mut patches = Vec::new();
    let mut deletes = Vec::new();
    // The default language the edit holds once the details are patched (D22).
    let mut default_language = remote.details.default_language.clone();
    if parts.has(Part::Details)
        && let Some((change, step)) = details_change(local, &remote.details)
    {
        if let Some(wanted) = local
            .app
            .as_ref()
            .and_then(|app| app.default_language.clone())
        {
            default_language = Some(wanted);
        }
        plan.changes.push(change);
        patches.push(step);
    }
    if parts.has(Part::Text) {
        for locale in local.listings.values() {
            if let Some((change, step)) = text_change(locale, remote.listings.get(&locale.locale)) {
                plan.changes.push(change);
                puts.push(step);
            }
        }
        for language in remote
            .listings
            .keys()
            .filter(|language| !local.listings.contains_key(*language))
        {
            let subject = format!("listings/{language}");
            if !options.prune {
                plan.remote_only.push(RemoteOnly {
                    part: Part::Text,
                    subject,
                });
                continue;
            }
            if default_language.as_deref() == Some(language.as_str()) {
                return Err(default_language_error(language));
            }
            plan.changes.push(StoreChange {
                action: Action::Delete,
                part: Part::Text,
                subject,
                fields: Vec::new(),
            });
            deletes.push(Step::DeleteListing {
                locale: language.clone(),
            });
        }
    }
    let mut replaces = Vec::new();
    let mut image_deletes = Vec::new();
    if parts.has(Part::Media) {
        let mut media_changes = Vec::new();
        let mut media_deletions = Vec::new();
        for locale in local.listings.values() {
            for kind in ImageKind::ALL {
                let on_play = remote
                    .images
                    .get(&(locale.locale.clone(), kind))
                    .map_or(&[][..], Vec::as_slice);
                let files = locale.images.get(&kind).map_or(&[][..], Vec::as_slice);
                if files.is_empty() {
                    if on_play.is_empty() {
                        continue;
                    }
                    let subject = media_subject(&locale.locale, kind);
                    if !options.prune {
                        plan.remote_only.push(RemoteOnly {
                            part: Part::Media,
                            subject,
                        });
                        continue;
                    }
                    media_deletions.push(StoreChange {
                        action: Action::Delete,
                        part: Part::Media,
                        subject,
                        fields: position_fields(local, &[], on_play),
                    });
                    image_deletes.push(Step::DeleteImages {
                        locale: locale.locale.clone(),
                        kind,
                    });
                    continue;
                }
                match media_change(local, locale, kind, files, on_play) {
                    Media::Same => {}
                    Media::Change(change, step) => {
                        media_changes.push(change);
                        replaces.push(step);
                    }
                    Media::NotChecked(note) => plan.not_checked.push(note),
                }
            }
        }
        plan.changes.extend(media_changes);
        plan.changes.extend(media_deletions);
    }
    let mut data_safety = None;
    if parts.has(Part::DataSafety)
        && let Some((change, step)) = data_safety_change(local)
    {
        plan.changes.push(change);
        data_safety = Some(step);
    }
    for part in parts.web(local.app.as_ref()) {
        plan.not_checked.push(NotChecked {
            part: part.as_str().to_string(),
            reason: WEB_REASON.to_string(),
            console: part.console().to_string(),
        });
    }
    // The diff shows details first; the send order is listings, details, media groups, deletions,
    // then the data safety form, which goes after the commit (D20, D23).
    plan.steps.extend(puts);
    plan.steps.extend(patches);
    plan.steps.extend(replaces);
    plan.steps.extend(deletes);
    plan.steps.extend(image_deletes);
    plan.steps.extend(data_safety);
    // The catalog goes outside the edit, after the data safety form (D7).
    plan_catalog(local, &remote.catalog, options, &mut plan)?;
    Ok(plan)
}

#[cfg(test)]
#[path = "build_test.rs"]
mod tests;
