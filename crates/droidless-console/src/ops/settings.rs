//! The store settings: the category and the tags. Both are read only in M6: neither a category
//! option nor a tag row carries an id, and droidless selects no element by its text, so a changed
//! category or tag set is a step by hand that names the English names to pick.
//!
//! The tags come from the store settings' JSON read, every tag with its English name and the
//! app's tag ids; `play/app.yml` names a tag by `tag_slug` of its English name. The same read says
//! whether the app holds a category (`3.1`); only then is the store settings page opened and its
//! read-out, in English, made into the Console's ID ("Travel & Local" is `TRAVEL_AND_LOCAL`).

use std::path::{Path, PathBuf};

use droidless_core::{Error, Random, Result, Stage, fs, quoted};
use droidless_manifest::tag_slug;
use droidless_store::WebStep;
use droidless_store::declarations::settings_checklist;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{app_page, by_hand};
use crate::rpc::CONSOLE_FIX;
use crate::{Console, Control, Host, Operation, Rpc};

/// The store settings page, below the app's pages.
const PAGE: &str = "store-settings";

/// The read-out of the category, in English.
const CATEGORY_VALUE: Control = Control {
    name: "category read-out",
    selectors: &[r#"[debug-id="category-value"]"#],
};

/// The button that opens the category's overlay.
const EDIT_CATEGORY: Control = Control {
    name: "edit category button",
    selectors: &[r#"[debug-id="edit-app-category-section-button"]"#],
};

/// The read-out of the app's tags.
const TAGS_VALUE: Control = Control {
    name: "tags read-out",
    selectors: &[r#"[debug-id="associated-tags"]"#],
};

/// The button that opens the tags dialog.
const MANAGE_TAGS: Control = Control {
    name: "manage tags button",
    selectors: &[r#"[debug-id="manage-tags-button"]"#],
};

/// The Console's ID of the category whose English name is `english`: `&` spelled `AND`,
/// uppercased, each run of spaces one `_`, with none at either end. `None` when nothing is left,
/// or when the name holds anything but A–Z words, spaces and `&`: a read-out in another language
/// ("Educação") or with other marks is no English category name.
#[must_use]
pub fn category_id(english: &str) -> Option<String> {
    if !english
        .chars()
        .all(|c| c.is_ascii_alphabetic() || c.is_whitespace() || c == '&')
    {
        return None;
    }
    let spelled = english.replace('&', " AND ").to_uppercase();
    let mut id = String::with_capacity(spelled.len());
    for c in spelled.chars() {
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            id.push(c);
        } else if !id.is_empty() && !id.ends_with('_') {
            id.push('_');
        }
    }
    while id.ends_with('_') {
        id.pop();
    }
    (!id.is_empty()).then_some(id)
}

/// The English name of the category `id`, as the Console words it: the mirror of `category_id`
/// (`TRAVEL_AND_LOCAL` is "Travel & Local").
#[must_use]
pub fn category_name(id: &str) -> String {
    let words: Vec<String> = id
        .split('_')
        .filter(|word| !word.is_empty())
        .map(|word| {
            if word == "AND" {
                return "&".to_owned();
            }
            let lower = word.to_lowercase();
            let mut chars = lower.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(chars).collect()
            })
        })
        .collect();
    words.join(" ")
}

/// One of the Console's tags: its id and its English name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    pub id: String,
    pub name: String,
}

impl Tag {
    /// How `play/app.yml` names the tag.
    #[must_use]
    pub fn slug(&self) -> String {
        tag_slug(&self.name)
    }
}

/// What the store settings' read gives of the tags: every tag the Console offers, and the app's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TagList {
    pub all: Vec<Tag>,
    pub app: Vec<Tag>,
}

/// The app's category, as the Console's ID; read only.
#[derive(Debug, Clone, Copy, Default)]
pub struct Category;

/// The app's tags, as `play/app.yml` names them, sorted; read only.
#[derive(Debug, Clone, Copy, Default)]
pub struct Tags;

impl Category {
    /// Whether droidless sets the category: not until its options' controls are recorded.
    #[must_use]
    pub fn writes(&self) -> bool {
        false
    }

    /// The ID of the category the store settings page names in its read-out, in English, for an
    /// app the store settings' read says holds one.
    ///
    /// # Errors
    ///
    /// Fails as the page's steps do, and in the `web` stage (exit 25) when the read-out does not
    /// show, shows nothing, or shows anything but A–Z words (a page not in English).
    pub fn read_shown(&self, console: &mut dyn Console, app: &str) -> Result<String> {
        console.open(&self.page(app))?;
        console.wait_for(&CATEGORY_VALUE)?;
        let shown = console.text(&CATEGORY_VALUE)?;
        if shown.trim().is_empty() {
            return Err(shape(
                "the Console holds a category, but its read-out on the store settings page is empty",
            ));
        }
        category_id(&shown).ok_or_else(|| {
            shape(&format!(
                "the category read-out on the store settings page is not a category name in \
                 English: {}",
                quoted(&shown, 80)
            ))
        })
    }
}

impl Tags {
    /// Whether droidless sets the tags: not until the dialog's rows can be told apart without
    /// their text.
    #[must_use]
    pub fn writes(&self) -> bool {
        false
    }

    /// Every tag the Console offers, and the app's.
    ///
    /// # Errors
    ///
    /// As [`read_store_settings`].
    pub fn read_list(&self, console: &mut dyn Console, app: &str) -> Result<TagList> {
        Ok(read_store_settings(console, app)?.tags)
    }
}

/// What the store settings' read gives: the tags, and whether the app holds a category.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoreSettings {
    pub tags: TagList,
    /// Whether the answer holds the category's number (`3.1`). The number is not mapped to an ID
    /// (only one is known); it says whether there is a category for the page's read-out to name.
    pub has_category: bool,
}

/// Reads the app's store settings: `GET …/apps/{app}/storesettings`.
///
/// # Errors
///
/// Fails as the Console's read does, and in the `web` stage (exit 25) when the answer lacks the
/// tag list, a tag its id or name, names an app tag the list does not hold, or its category part
/// (`3`) is not an object.
pub fn read_store_settings(console: &mut dyn Console, app: &str) -> Result<StoreSettings> {
    let rpc = Rpc {
        host: Host::Apps,
        method: "GET",
        path: format!(
            "v1/developers/{}/apps/{app}/storesettings",
            console.developer()
        ),
        body: None,
    };
    let answer = console.read(&rpc)?;
    let Some(Value::Array(listed)) = answer.get("2").and_then(|tags| tags.get("2")) else {
        return Err(shape("the store settings answer holds no tag list"));
    };
    let all = listed
        .iter()
        .map(listed_tag)
        .collect::<Result<Vec<Tag>>>()?;
    let held = match answer.get("2").and_then(|tags| tags.get("3")) {
        None => &Vec::new(),
        Some(Value::Array(held)) => held,
        Some(_) => return Err(shape("the app's tags are not a list")),
    };
    let app = held
        .iter()
        .map(|held| {
            let id = held
                .get("1")
                .and_then(Value::as_str)
                .ok_or_else(|| shape("an app tag of the store settings lacks its id"))?;
            all.iter().find(|tag| tag.id == id).cloned().ok_or_else(|| {
                shape(&format!(
                    "the app's tag {id} is not in the Console's tag list"
                ))
            })
        })
        .collect::<Result<Vec<Tag>>>()?;
    let has_category = match answer.get("3") {
        None => false,
        Some(Value::Object(category)) => category.get("1").is_some_and(|id| !id.is_null()),
        Some(_) => return Err(shape("the store settings' category is not an object")),
    };
    Ok(StoreSettings {
        tags: TagList { all, app },
        has_category,
    })
}

/// One tag of the list: `1.1` its id, `2` its English name.
fn listed_tag(value: &Value) -> Result<Tag> {
    let id = value
        .get("1")
        .and_then(|id| id.get("1"))
        .and_then(Value::as_str);
    let name = value.get("2").and_then(Value::as_str);
    match (id, name) {
        (Some(id), Some(name)) => Ok(Tag {
            id: id.to_owned(),
            name: name.to_owned(),
        }),
        _ => Err(shape(
            "a tag of the store settings lacks its id or its English name",
        )),
    }
}

fn shape(cause: &str) -> Error {
    Error::new(Stage::ConsoleShape, cause).with_fix(CONSOLE_FIX)
}

impl Operation for Category {
    /// `None` while the app has no category.
    type Value = Option<String>;
    const ID: &'static str = "web:category";

    fn name(&self) -> &'static str {
        "the category"
    }

    fn page(&self, app: &str) -> String {
        app_page(app, PAGE)
    }

    /// Reads the store settings; only when they hold a category is its read-out read.
    fn read(&self, console: &mut dyn Console, app: &str) -> Result<Option<String>> {
        if !read_store_settings(console, app)?.has_category {
            return Ok(None);
        }
        self.read_shown(console, app).map(Some)
    }

    /// Hands the category over: no option of its list carries an id.
    fn write(&self, console: &mut dyn Console, _app: &str, _want: &Option<String>) -> Result<()> {
        Err(by_hand(
            "droidless does not set the category yet; choose it in the Play Console",
            &self.checklist(Some(console.developer())),
        ))
    }

    fn checklist(&self, developer: Option<&str>) -> WebStep {
        settings_checklist(developer)
    }

    fn controls(&self) -> &'static [Control] {
        &[CATEGORY_VALUE, EDIT_CATEGORY]
    }
}

impl Operation for Tags {
    type Value = Vec<String>;
    const ID: &'static str = "web:tags";

    fn name(&self) -> &'static str {
        "the tags"
    }

    fn page(&self, app: &str) -> String {
        app_page(app, PAGE)
    }

    fn read(&self, console: &mut dyn Console, app: &str) -> Result<Vec<String>> {
        let mut slugs: Vec<String> = self
            .read_list(console, app)?
            .app
            .iter()
            .map(Tag::slug)
            .collect();
        slugs.sort();
        slugs.dedup();
        Ok(slugs)
    }

    /// Hands the tags over: no row of the tags dialog carries an id.
    fn write(&self, console: &mut dyn Console, _app: &str, _want: &Vec<String>) -> Result<()> {
        Err(by_hand(
            "droidless does not set the tags yet; pick them in the Play Console",
            &self.checklist(Some(console.developer())),
        ))
    }

    fn checklist(&self, developer: Option<&str>) -> WebStep {
        settings_checklist(developer)
    }

    fn controls(&self) -> &'static [Control] {
        &[TAGS_VALUE, MANAGE_TAGS]
    }
}

/// The tag cache below `cache`: the tag list the last session read, which `store validate`
/// checks `play/app.yml`'s tags against.
#[must_use]
pub fn tag_cache(cache: &Path) -> PathBuf {
    cache.join("console").join("tags.json")
}

/// The tag cache's file.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CacheFile {
    tags: Vec<CachedTag>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CachedTag {
    slug: String,
    name: String,
}

/// Writes `all` into the tag cache below `cache`, by slug.
///
/// # Errors
///
/// Fails in the `config` stage when the file cannot be written.
pub fn write_tag_cache(cache: &Path, all: &[Tag], random: &dyn Random) -> Result<()> {
    let mut tags: Vec<CachedTag> = all
        .iter()
        .map(|tag| CachedTag {
            slug: tag.slug(),
            name: tag.name.clone(),
        })
        .collect();
    tags.sort_by(|a, b| a.slug.cmp(&b.slug));
    tags.dedup_by(|a, b| a.slug == b.slug);
    let path = tag_cache(cache);
    let text = serde_json::to_vec_pretty(&CacheFile { tags }).map_err(|e| {
        Error::new(
            Stage::Config,
            format!("{} cannot be written: {e}", path.display()),
        )
        .with_fix("report this as a bug")
    })?;
    if let Some(dir) = path.parent() {
        fs::create_dirs(dir)?;
    }
    fs::write_atomic(&path, &text, random)
}

/// The slugs of the tag cache below `cache`; `None` when no session has read the tags yet.
///
/// # Errors
///
/// Fails in the `config` stage when the file cannot be read or is not a tag list.
pub fn read_tag_cache(cache: &Path) -> Result<Option<Vec<String>>> {
    let path = tag_cache(cache);
    let Some(bytes) = fs::read_optional(&path)? else {
        return Ok(None);
    };
    let file: CacheFile = serde_json::from_slice(&bytes).map_err(|_| {
        Error::new(
            Stage::Config,
            format!("{} is not a tag list droidless wrote", path.display()),
        )
        .with_fix("delete it, then run droidless store pull --only settings to read the tags again")
    })?;
    Ok(Some(file.tags.into_iter().map(|tag| tag.slug).collect()))
}

#[cfg(test)]
#[path = "settings_test.rs"]
mod tests;
