//! The plan for text, details and the web parts: what a push would change, from the local tree
//! and what Play holds.

use droidless_core::{Error, Result, Stage};
use droidless_manifest::{LocaleDir, Part, Parts, PlayDir, TextField, normalise};
use droidless_play::types::{AppDetails, Listing};

use crate::plan::{Action, FieldChange, NotChecked, RemoteOnly, Step, StoreChange, StorePlan};
use crate::remote::Remote;

const WEB_REASON: &str = "needs a Play Console session, which droidless does not have yet";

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
/// will have as its default (D22).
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
    for part in parts.web(local.app.as_ref()) {
        plan.not_checked.push(NotChecked {
            part: part.as_str().to_string(),
            reason: WEB_REASON.to_string(),
            console: part.console().to_string(),
        });
    }
    // The diff shows details first; the send order is listings, details, deletions (D20).
    plan.steps.extend(puts);
    plan.steps.extend(patches);
    plan.steps.extend(deletes);
    Ok(plan)
}

#[cfg(test)]
#[path = "build_test.rs"]
mod tests;
