//! The plan of a pull: what writing Play's listing into `play/` would change, and the tree it
//! would leave.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use droidless_core::{Random, Result, fs};
use droidless_http::Url;
use droidless_manifest::{
    APP_FILE, AppFile, Contact, ImageFile, ImageFormat, ImageKind, LocaleDir, PLAY_DIR, Part,
    Parts, PlayDir, TextField, WebPart, load_for, normalise, text_file_bytes,
};
use droidless_play::types::{AppDetails, Image, Listing};
use droidless_play::{Play, image_address};
use serde::Serialize;

use crate::build::{LISTING_CONSOLE, media_subject};
use crate::catalog::{current_regions_version, empty_play_dir, plan_catalog_pull, read_catalog};
use crate::plan::{Action, NotChecked};
use crate::remote::{Remote, read_remote};
use crate::swap::{leftovers, partial_path, stopped_half_way, swap_in, write_partial};
use crate::web_parts::{
    SESSION_PARTS, WebParts, WebState, merge, read_web, unnamed_notes, web_not_checked,
};

const DATA_SAFETY_REASON: &str = "the Play API cannot read the data safety form";
const DATA_SAFETY_CONSOLE: &str =
    "Play Console \u{203a} Policy and programs \u{203a} App content \u{203a} Data safety";

/// One change to a local file or group of files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PullItem {
    /// Relative to the project (D32); a group is its directory, a single image its stem.
    pub path: String,
    pub action: Action,
    pub part: Part,
    /// The web part whose values changed the file, when one did: `app.yml` stays `Part::Details`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub web: Option<WebPart>,
}

/// What a pull would do.
#[derive(Debug, Clone)]
pub struct PullPlan {
    pub items: Vec<PullItem>,
    pub not_checked: Vec<NotChecked>,
    pub warnings: Vec<String>,
    /// What the user should know: the web parts left out without a session.
    pub notes: Vec<String>,
    pub(crate) target: Target,
}

impl PullPlan {
    /// The items that change or remove a local file.
    #[must_use]
    pub fn lost(&self) -> Vec<&PullItem> {
        self.items
            .iter()
            .filter(|item| matches!(item.action, Action::Update | Action::Delete))
            .collect()
    }
}

/// The bytes of a file the new tree gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Content {
    Bytes(Vec<u8>),
    /// The old file, byte for byte.
    Carry(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TargetText {
    /// Relative to `play/`.
    pub path: String,
    pub content: Content,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ImageSource {
    /// An old file, kept under `name`.
    Carry { from: PathBuf, name: String },
    /// Fetched from here; the name follows the format, known after the download.
    Download(Url),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TargetImage {
    /// The directory, relative to `play/`.
    pub dir: String,
    pub kind: ImageKind,
    /// From 1.
    pub position: usize,
    /// Play's SHA-256.
    pub sha256: String,
    pub source: ImageSource,
}

/// The files the new tree gets. Paths are relative to `play/`.
#[derive(Debug, Clone, Default)]
pub(crate) struct Target {
    pub texts: Vec<TargetText>,
    pub images: Vec<TargetImage>,
    pub app: Option<Content>,
    /// The old lock's entries for the files carried over; a download adds its own at write time.
    pub media_lock: droidless_manifest::MediaLock,
    /// The catalog parts the pull wrote in full: their `texts` are the files `play/` gets, and no
    /// old file of the part is carried over beside them. A part left out keeps its files as they
    /// were.
    pub catalog_parts: BTreeSet<Part>,
}

pub(crate) fn project_path(relative: &str) -> String {
    format!("{PLAY_DIR}/{relative}")
}

fn text_value(listing: &Listing, field: TextField) -> Option<&String> {
    match field {
        TextField::Title => listing.title.as_ref(),
        TextField::ShortDescription => listing.short_description.as_ref(),
        TextField::FullDescription => listing.full_description.as_ref(),
        TextField::VideoUrl => listing.video.as_ref(),
    }
}

fn file_name(file: &ImageFile) -> String {
    file.path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

fn format_of(file: &ImageFile) -> ImageFormat {
    file.info.map_or_else(
        || {
            let jpeg = file.path.extension().is_some_and(|extension| {
                extension.eq_ignore_ascii_case("jpg") || extension.eq_ignore_ascii_case("jpeg")
            });
            if jpeg {
                ImageFormat::Jpeg
            } else {
                ImageFormat::Png
            }
        },
        |info| info.format,
    )
}

/// Where a kind's files live, relative to `play/`.
fn group_dir(locale: &str, kind: ImageKind) -> String {
    if kind.single_stem().is_some() {
        format!("listings/{locale}")
    } else {
        format!("listings/{locale}/screenshots/{}", kind.wire())
    }
}

struct Pull<'a> {
    old: Option<&'a PlayDir>,
    plan: PullPlan,
}

impl Pull<'_> {
    fn item(&mut self, relative: &str, action: Action, part: Part) {
        self.app_item(relative, action, part, None);
    }

    fn app_item(&mut self, relative: &str, action: Action, part: Part, web: Option<WebPart>) {
        self.plan.items.push(PullItem {
            path: project_path(relative),
            action,
            part,
            web,
        });
    }

    fn carry_texts(&mut self, locale: &LocaleDir) {
        for (field, file) in &locale.texts {
            self.plan.target.texts.push(TargetText {
                path: format!("listings/{}/{}", locale.locale, field.file_name()),
                content: Content::Carry(file.path.clone()),
            });
        }
    }

    fn carry_group(&mut self, locale: &str, kind: ImageKind, files: &[ImageFile]) {
        for (index, file) in files.iter().enumerate() {
            self.plan.target.images.push(TargetImage {
                dir: group_dir(locale, kind),
                kind,
                position: index.saturating_add(1),
                sha256: self.play_hash(&file.sha256),
                source: ImageSource::Carry {
                    from: file.path.clone(),
                    name: file_name(file),
                },
            });
        }
    }

    fn play_hash(&self, local: &str) -> String {
        self.old.map_or_else(
            || local.to_string(),
            |old| old.media_lock.play_hash(local).to_string(),
        )
    }

    fn texts(&mut self, locale: &str, old: Option<&LocaleDir>, on_play: Option<&Listing>) {
        for field in TextField::ALL {
            let relative = format!("listings/{locale}/{}", field.file_name());
            let wanted = on_play
                .and_then(|listing| text_value(listing, field))
                .map(|value| normalise(value))
                .filter(|value| !value.is_empty());
            let file = old.and_then(|dir| dir.texts.get(&field));
            match (wanted, file) {
                (None, None) => {}
                (None, Some(_)) => self.item(&relative, Action::Delete, Part::Text),
                (Some(value), Some(file)) if file.text.as_deref() == Some(value.as_str()) => {
                    self.plan.target.texts.push(TargetText {
                        path: relative,
                        content: Content::Carry(file.path.clone()),
                    });
                }
                (Some(value), file) => {
                    let action = if file.is_some() {
                        Action::Update
                    } else {
                        Action::Create
                    };
                    self.item(&relative, action, Part::Text);
                    self.plan.target.texts.push(TargetText {
                        path: relative,
                        content: Content::Bytes(text_file_bytes(&value)),
                    });
                }
            }
        }
    }

    /// One group of one locale: `files` are what is local, `on_play` what Play lists.
    fn group(&mut self, locale: &str, kind: ImageKind, files: &[ImageFile], on_play: &[Image]) {
        let subject = media_subject(locale, kind);
        if on_play.iter().any(|image| image.sha256.is_none()) {
            self.plan.not_checked.push(NotChecked {
                part: Part::Media.as_str().to_string(),
                reason: format!("Play gave no SHA-256 for {subject}"),
                console: LISTING_CONSOLE.to_string(),
            });
            self.carry_group(locale, kind, files);
            return;
        }
        let shas: Vec<&str> = on_play
            .iter()
            .filter_map(|image| image.sha256.as_deref())
            .collect();
        let local_shas: Vec<String> = files
            .iter()
            .map(|file| self.play_hash(&file.sha256))
            .collect();
        let item_path = group_item_path(locale, kind);
        if shas.is_empty() {
            if !files.is_empty() {
                self.item(&item_path, Action::Delete, Part::Media);
            }
            return;
        }
        if local_shas
            .iter()
            .map(String::as_str)
            .eq(shas.iter().copied())
        {
            self.carry_group(locale, kind, files);
            return;
        }
        let mut used = vec![false; files.len()];
        let mut skipped = false;
        for (index, image) in on_play.iter().enumerate() {
            let position = index.saturating_add(1);
            let sha = image.sha256.clone().unwrap_or_default();
            let found = files.iter().enumerate().find(|(at, _)| {
                local_shas.get(*at).map(String::as_str) == Some(sha.as_str())
                    && used.get(*at) == Some(&false)
            });
            let source = if let Some((at, file)) = found {
                if let Some(flag) = used.get_mut(at) {
                    *flag = true;
                }
                ImageSource::Carry {
                    from: file.path.clone(),
                    name: droidless_manifest::image_name(
                        kind,
                        position,
                        Some(&file_name(file)),
                        &sha,
                        format_of(file),
                    ),
                }
            } else if let Some(address) = image.url.as_deref().and_then(image_address) {
                ImageSource::Download(address)
            } else {
                skipped = true;
                self.plan.warnings.push(format!(
                    "Play's address for an image of {subject} is not one droidless fetches; it was not pulled"
                ));
                continue;
            };
            self.plan.target.images.push(TargetImage {
                dir: group_dir(locale, kind),
                kind,
                position,
                sha256: sha,
                source,
            });
        }
        let action = if files.is_empty() && !skipped {
            Action::Create
        } else {
            Action::Update
        };
        self.item(&item_path, action, Part::Media);
    }

    /// `app.yml` with Play's `details` when they were read, and with what the Console holds of
    /// each web part in `held`.
    fn app(
        &mut self,
        package: &str,
        details: Option<&AppDetails>,
        held: &BTreeMap<WebPart, WebState>,
    ) -> Result<()> {
        let old = self.old.and_then(|dir| dir.app.as_ref());
        let mut app = old.cloned().unwrap_or_default();
        if old.is_none() {
            app.package = Some(package.to_string());
        }
        if let Some(details) = details {
            let present = |value: &Option<String>| value.clone().filter(|text| !text.is_empty());
            app.default_language = present(&details.default_language);
            let contact = Contact {
                email: present(&details.contact_email),
                website: present(&details.contact_website),
                phone: present(&details.contact_phone),
            };
            app.contact = (contact != Contact::default()).then_some(contact);
        }
        let mut web = None;
        for (part, state) in held {
            let before = app.clone();
            merge(&mut app, state);
            if web.is_none() && app != before {
                web = Some(*part);
            }
        }
        if let Some(old) = old
            && *old == app
            && let Some(dir) = self.old
        {
            self.plan.target.app = Some(Content::Carry(dir.root.join(APP_FILE)));
            return Ok(());
        }
        let action = if old.is_some() {
            Action::Update
        } else {
            Action::Create
        };
        self.app_item(APP_FILE, action, Part::Details, web);
        self.plan.target.app = Some(Content::Bytes(AppFile::to_yaml(&app)?.into_bytes()));
        Ok(())
    }
}

/// The item's path under `play/`: the group's directory, or a single image's stem.
fn group_item_path(locale: &str, kind: ImageKind) -> String {
    kind.single_stem().map_or_else(
        || group_dir(locale, kind),
        |stem| format!("listings/{locale}/{stem}"),
    )
}

/// What pulling `remote` into `old` (`play/`, when there is one) would change, for `parts`, with
/// what the Console holds of the web parts a session read (`web`); without a session (`None`) each
/// web part is not checked.
///
/// # Errors
///
/// Fails in the `config` stage when `app.yml` cannot be written.
pub fn pull_plan(
    package: &str,
    old: Option<&PlayDir>,
    remote: &Remote,
    parts: &Parts,
    web: Option<&BTreeMap<WebPart, WebState>>,
) -> Result<PullPlan> {
    let mut pull = Pull {
        old,
        plan: PullPlan {
            items: Vec::new(),
            not_checked: Vec::new(),
            warnings: Vec::new(),
            notes: Vec::new(),
            target: Target::default(),
        },
    };
    let mut locales: BTreeSet<&str> = remote.listings.keys().map(String::as_str).collect();
    if let Some(old) = old {
        locales.extend(old.listings.keys().map(String::as_str));
    }
    for locale in locales {
        let old_dir = old.and_then(|dir| dir.listings.get(locale));
        let on_play = remote.listings.get(locale);
        if parts.has(Part::Text) {
            pull.texts(locale, old_dir, on_play);
        } else if let Some(dir) = old_dir {
            pull.carry_texts(dir);
        }
        let images_read =
            on_play.is_some() && remote.images.keys().any(|(language, _)| language == locale);
        if parts.has(Part::Media) && (images_read || on_play.is_none()) {
            for kind in ImageKind::ALL {
                let files = old_dir
                    .and_then(|dir| dir.images.get(&kind))
                    .map_or(&[][..], Vec::as_slice);
                let listed = remote
                    .images
                    .get(&(locale.to_string(), kind))
                    .map_or(&[][..], Vec::as_slice);
                if files.is_empty() && listed.is_empty() {
                    continue;
                }
                pull.group(locale, kind, files, listed);
            }
        } else if let Some(dir) = old_dir {
            for (kind, files) in &dir.images {
                pull.carry_group(locale, *kind, files);
            }
        }
    }
    let held = web.cloned().unwrap_or_default();
    if parts.has(Part::Details) || !held.is_empty() {
        let details = parts.has(Part::Details).then_some(&remote.details);
        pull.app(package, details, &held)?;
    } else if let Some(dir) = old.filter(|dir| dir.app.is_some()) {
        pull.plan.target.app = Some(Content::Carry(dir.root.join(APP_FILE)));
    }
    if let Some(old) = old {
        let mut lock = old.media_lock.clone();
        let carried: BTreeSet<String> = pull
            .plan
            .target
            .images
            .iter()
            .filter_map(|image| match &image.source {
                ImageSource::Carry { from, .. } => old
                    .listings
                    .values()
                    .flat_map(|dir| dir.images.values().flatten())
                    .find(|file| &file.path == from)
                    .map(|file| file.sha256.clone()),
                ImageSource::Download(_) => None,
            })
            .collect();
        lock.retain(&carried);
        pull.plan.target.media_lock = lock;
    }
    if parts.has(Part::DataSafety) {
        pull.plan.not_checked.push(NotChecked {
            part: Part::DataSafety.as_str().to_string(),
            reason: DATA_SAFETY_REASON.to_string(),
            console: DATA_SAFETY_CONSOLE.to_string(),
        });
    }
    let (lines, notes) = web_not_checked(old.and_then(|dir| dir.app.as_ref()), parts, web);
    pull.plan.not_checked.extend(lines);
    pull.plan.notes.extend(notes);
    if let Some(held) = web {
        pull.plan.notes.extend(unnamed_notes(held));
    }
    pull.plan.items.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(pull.plan)
}

/// What to pull, and how.
#[derive(Debug, Clone)]
pub struct PullOptions {
    pub parts: Parts,
    pub dry_run: bool,
    /// How many languages' images are read at once.
    pub workers: usize,
}

/// What a pull did.
#[derive(Debug)]
pub struct Pulled {
    pub plan: PullPlan,
    /// `play/` was replaced.
    pub changed: bool,
    /// The user refused to lose the local files the plan lists; nothing was written.
    pub declined: bool,
    /// Names of the directories of an unfinished pull that this one deleted.
    pub removed: Vec<String>,
}

/// Looks at what an earlier pull left beside `root`: a `.partial` while `root` exists is removed
/// (not under `dry_run`) and named; anything else stops the pull (D18).
fn clear_leftovers(root: &std::path::Path, dry_run: bool) -> Result<Vec<String>> {
    let found = leftovers(root)?;
    let intact = fs::exists(root);
    let is_partial = |path: &PathBuf| path.extension().is_some_and(|ending| ending == "partial");
    if let Some(stuck) = found.iter().find(|path| !(intact && is_partial(path))) {
        return Err(stopped_half_way(stuck));
    }
    let mut removed = Vec::new();
    if dry_run {
        return Ok(removed);
    }
    for path in found {
        fs::remove_tree(&path)?;
        removed.push(
            path.file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
        );
    }
    Ok(removed)
}

/// Reads what `web` (the Play Console session, when one is held) covers of the web parts asked,
/// then Play in a read edit (when text, media or details is asked) and the catalog parts it reads
/// outside it, plans, asks `approve` with the lost items (only when there are any, never under dry
/// run), writes the new tree beside `root` and swaps it in.
///
/// # Errors
///
/// Fails in the `config` stage when an earlier pull left a directory that needs a person or a
/// file cannot be read or written, in the `account` stage when Play or an image fetch fails, and
/// with `approve`'s error. A failure while writing removes the partial tree; `root` stays as it was.
pub fn pull(
    play: &Play,
    package: &str,
    root: &std::path::Path,
    options: &PullOptions,
    approve: &mut dyn FnMut(&[&PullItem]) -> Result<bool>,
    random: &dyn Random,
    web: Option<&mut dyn WebParts>,
) -> Result<Pulled> {
    let removed = clear_leftovers(root, options.dry_run)?;
    let old = load_for(root, &options.parts)?;
    let held = match web {
        // With no part named, a held session reads its parts although `play/app.yml` has no
        // key of them yet: a pull is how they get there.
        Some(web) => Some(read_web(
            web,
            package,
            &options.parts.web_with(
                old.as_ref().and_then(|dir| dir.app.as_ref()),
                &SESSION_PARTS,
            ),
        )?),
        None => None,
    };
    let remote = if options.parts.edit() {
        play.read(package, |edit| {
            read_remote(edit, &options.parts, None, options.workers)
        })?
    } else {
        Remote::default()
    };
    let empty;
    let local = match &old {
        Some(dir) => dir,
        None => {
            empty = empty_play_dir(root);
            &empty
        }
    };
    let catalog = read_catalog(play, package, &options.parts, local)?;
    let mut plan = pull_plan(
        package,
        old.as_ref(),
        &remote,
        &options.parts,
        held.as_ref(),
    )?;
    plan_catalog_pull(&mut plan, local, &catalog, &options.parts, &mut || {
        current_regions_version(play, package)
    })?;
    let unchanged = |plan, declined| Pulled {
        plan,
        changed: false,
        declined,
        removed: removed.clone(),
    };
    if plan.items.is_empty() || options.dry_run {
        return Ok(unchanged(plan, false));
    }
    let lost = plan.lost();
    if !lost.is_empty() && !approve(&lost)? {
        return Ok(unchanged(plan, true));
    }
    let partial = partial_path(root, random)?;
    let written = write_partial(
        play,
        old.as_ref().map(|dir| dir.root.as_path()),
        &partial,
        &plan.target,
    );
    let warnings = match written {
        Ok(warnings) => warnings,
        Err(error) => {
            // Best effort: the error that matters is the one that stopped the write.
            drop(fs::remove_tree(&partial));
            return Err(error);
        }
    };
    if let Err(error) = swap_in(root, &partial, random) {
        drop(fs::remove_tree(&partial));
        return Err(error);
    }
    plan.warnings.extend(warnings);
    Ok(Pulled {
        plan,
        changed: true,
        declined: false,
        removed,
    })
}

#[cfg(test)]
#[path = "pull_test.rs"]
mod tests;
