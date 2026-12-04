//! The parts of the listing only the Play Console holds, as a session reads and writes them: what
//! the Console holds, what `play/app.yml` declares, and the plan between them.
//!
//! The store never names a Console host or form: `WebParts` reads a part and writes a change, and
//! sorts the values that differ into the changes it writes and the steps a person takes by hand
//! (a value droidless cannot read back is never sent). `droidless-console` implements it.

use std::collections::BTreeMap;

use droidless_core::{Error, Result};
use droidless_manifest::{
    AgeGroup, AppAccess, AppFile, CONTENT_RATING, Declarations, Login, Parts, TargetAudience,
    WebPart,
};
use serde::Serialize;

use crate::declarations::{declarations_checklist, settings_checklist};
use crate::plan::{FieldChange, NotChecked, StorePlan};
use crate::web::{ConsolePage, WebStep, console_url};

/// The web parts a Play Console session reads and writes in `store push` and `store pull`.
pub const SESSION_PARTS: [WebPart; 2] = [WebPart::Declarations, WebPart::Settings];

/// Why a web part a session covers was not compared: no session is held.
pub(crate) const WEB_REASON: &str = "needs a Play Console session (droidless auth login)";
/// Why a web part no session covers yet was not compared.
const LATER_REASON: &str = "droidless does not manage it in the Play Console yet";
/// Why a web part a session covers was not compared although one is held.
const UNREAD_REASON: &str = "droidless does not read it through the Play Console session yet";

/// What the Play Console holds of one web part, or what `play/app.yml` declares of it.
#[derive(Debug, Clone, PartialEq)]
pub enum WebState {
    /// The declarations, and those the Console holds in choices droidless cannot name.
    Declarations(Declarations, Unnamed),
    Settings(Settings),
}

/// The subjects whose value the Console holds in choices droidless cannot name, each with what
/// it shows of them (`financialFeatures` → `ids 131, 135`). Such a value is never written over:
/// its change is a step by hand, and a pull keeps `play/app.yml`'s own.
pub type Unnamed = BTreeMap<String, String>;

/// The store settings droidless compares: the category and the tags.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    pub category: Option<String>,
    pub tags: Option<Vec<String>>,
}

impl Settings {
    /// What `app` declares.
    #[must_use]
    pub fn of(app: &AppFile) -> Self {
        Self {
            category: app.category.clone(),
            tags: app.tags.clone(),
        }
    }
}

impl WebState {
    /// `declarations`, all of whose values droidless can name.
    #[must_use]
    pub fn declarations(declarations: Declarations) -> Self {
        Self::Declarations(declarations, Unnamed::new())
    }

    /// What `app` declares of `part`; `None` for a part no session covers.
    #[must_use]
    pub fn declared(part: WebPart, app: &AppFile) -> Option<Self> {
        match part {
            WebPart::Declarations => Some(Self::declarations(
                app.declarations.clone().unwrap_or_default(),
            )),
            WebPart::Settings => Some(Self::Settings(Settings::of(app))),
            WebPart::Availability | WebPart::Pricing | WebPart::CustomListings => None,
        }
    }
}

/// A change to one subject of a web part: one declaration, the category, the tags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WebChange {
    pub part: WebPart,
    pub subject: String,
    pub fields: Vec<FieldChange>,
}

/// A change droidless does not write, and the step of the Console's checklist a person follows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ByHand {
    #[serde(flatten)]
    pub change: WebChange,
    pub step: WebStep,
}

/// The changes of one part, sorted: those droidless writes, and those a person makes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sorted {
    pub writes: Vec<WebChange>,
    pub by_hand: Vec<ByHand>,
}

/// A web change's write that failed: why, and whether its form was saved before it did, so the
/// change may have landed.
#[derive(Debug)]
pub struct WriteFailed {
    pub error: Error,
    pub saved: bool,
}

impl From<Error> for WriteFailed {
    /// A failure before the form was saved.
    fn from(error: Error) -> Self {
        Self {
            error,
            saved: false,
        }
    }
}

/// The web parts as a Play Console session reads and writes them.
pub trait WebParts {
    /// Whether the session reads and writes `part`.
    fn covers(&self, part: WebPart) -> bool;

    /// What the Console holds of `part` for the app `package`.
    ///
    /// # Errors
    ///
    /// Fails as the Console's reads do.
    fn read(&mut self, package: &str, part: WebPart) -> Result<WebState>;

    /// Sorts `changes`, the values of one part that differ between `held` (the Console) and
    /// `want` (`play/app.yml`), into those droidless writes and the steps a person takes. A step
    /// may come for a value that does not differ, when the options ask to send it again.
    fn sort(&self, held: &WebState, want: &WebState, changes: Vec<WebChange>) -> Sorted;

    /// Writes the fields `change` names, as `want` declares them, each read back.
    ///
    /// # Errors
    ///
    /// Fails as the Console's steps do, and in the `web` stage (exit 26) when a value reads back
    /// other than sent; `saved` says whether the form was saved first.
    fn write(
        &mut self,
        package: &str,
        change: &WebChange,
        want: &WebState,
    ) -> std::result::Result<(), WriteFailed>;
}

/// What a session read of the web parts, and the parts that sort their changes.
pub struct WebRead<'a> {
    pub held: &'a BTreeMap<WebPart, WebState>,
    pub parts: &'a dyn WebParts,
}

impl std::fmt::Debug for WebRead<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebRead")
            .field("held", &self.held)
            .finish_non_exhaustive()
    }
}

/// The checklist of `part`: what a person does in the Play Console without a session.
#[must_use]
pub fn web_checklist(part: WebPart, developer: Option<&str>) -> WebStep {
    match part {
        WebPart::Declarations => declarations_checklist(developer),
        WebPart::Settings => settings_checklist(developer),
        WebPart::Availability | WebPart::Pricing | WebPart::CustomListings => WebStep {
            title: format!("Set the {} in the Play Console", part.as_str()),
            steps: vec![format!("Open {}", part.console())],
            console: console_url(developer, ConsolePage::AppList),
            verify: None,
        },
    }
}

/// Reads each web part of `selected` that `web` covers.
pub(crate) fn read_web(
    web: &mut dyn WebParts,
    package: &str,
    selected: &[WebPart],
) -> Result<BTreeMap<WebPart, WebState>> {
    let mut held = BTreeMap::new();
    for part in selected.iter().copied() {
        if SESSION_PARTS.contains(&part) && web.covers(part) {
            held.insert(part, web.read(package, part)?);
        }
    }
    Ok(held)
}

/// The web parts of `parts` that were not compared, and the note naming those a session would
/// cover when none is held (`read` is `None`).
pub(crate) fn web_not_checked(
    app: Option<&AppFile>,
    parts: &Parts,
    read: Option<&BTreeMap<WebPart, WebState>>,
) -> (Vec<NotChecked>, Vec<String>) {
    let mut lines = Vec::new();
    let mut left_out = Vec::new();
    for part in parts.web(app) {
        let session = SESSION_PARTS.contains(&part);
        let reason = match read {
            None if session => {
                left_out.push(part);
                Some(WEB_REASON)
            }
            Some(held) if held.contains_key(&part) => None,
            Some(_) if session => Some(UNREAD_REASON),
            _ => Some(LATER_REASON),
        };
        if let Some(reason) = reason {
            lines.push(not_checked(part, reason.to_owned()));
        }
        if part == WebPart::Settings
            && let Some(keys) = app.and_then(later_settings)
        {
            lines.push(not_checked(
                part,
                format!("droidless does not manage {keys} yet (M6b)"),
            ));
        }
    }
    // In the order of `SESSION_PARTS`, not of the parts.
    let left_out: Vec<&str> = SESSION_PARTS
        .iter()
        .filter(|part| left_out.contains(*part))
        .map(|part| part.as_str())
        .collect();
    let notes = if left_out.is_empty() {
        Vec::new()
    } else {
        vec![format!(
            "left out without a Play Console session: {} — droidless auth login",
            left_out.join(", ")
        )]
    };
    (lines, notes)
}

fn not_checked(part: WebPart, reason: String) -> NotChecked {
    NotChecked {
        part: part.as_str().to_owned(),
        reason,
        console: part.console().to_owned(),
    }
}

/// The settings keys of `app` that select the settings part but that droidless does not manage
/// yet: `type` and `managedPublishing`.
fn later_settings(app: &AppFile) -> Option<String> {
    let keys: Vec<&str> = [
        ("type", app.kind.is_some()),
        ("managedPublishing", app.managed_publishing.is_some()),
    ]
    .into_iter()
    .filter_map(|(key, set)| set.then_some(key))
    .collect();
    (!keys.is_empty()).then(|| keys.join(" and "))
}

/// Adds the web parts of `parts` to `plan`: the changes `web` writes and the steps by hand for
/// each part it read, and a `NotChecked` for each it did not.
pub(crate) fn plan_web(
    app: Option<&AppFile>,
    parts: &Parts,
    web: Option<&WebRead<'_>>,
    plan: &mut StorePlan,
) {
    let (lines, notes) = web_not_checked(app, parts, web.map(|web| web.held));
    plan.not_checked.extend(lines);
    plan.notes.extend(notes);
    let (Some(web), Some(app)) = (web, app) else {
        return;
    };
    for (part, held) in web.held {
        let Some(want) = WebState::declared(*part, app) else {
            continue;
        };
        let sorted = web.parts.sort(held, &want, diff(held, &want));
        plan.web_changes.extend(sorted.writes);
        plan.by_hand.extend(sorted.by_hand);
    }
}

/// The values `want` declares that differ from `held`, one change per subject; a key `want`
/// leaves out is not compared, and two states of different parts compare as equal.
#[must_use]
pub fn diff(held: &WebState, want: &WebState) -> Vec<WebChange> {
    let mut changes = Changes::default();
    match (held, want) {
        (WebState::Declarations(held, unnamed), WebState::Declarations(want, _)) => {
            changes.unnamed = unnamed.clone();
            declarations_diff(held, want, &mut changes);
        }
        (WebState::Settings(held), WebState::Settings(want)) => {
            changes.part = WebPart::Settings;
            changes.value("category", held.category.clone(), want.category.clone());
            changes.value(
                "tags",
                held.tags.as_deref().map(list),
                want.tags.as_deref().map(list),
            );
        }
        _ => {}
    }
    changes.found
}

/// The changes of one part, built one subject at a time.
struct Changes {
    part: WebPart,
    /// What the Console holds in choices droidless cannot name, by subject.
    unnamed: Unnamed,
    found: Vec<WebChange>,
}

impl Default for Changes {
    fn default() -> Self {
        Self {
            part: WebPart::Declarations,
            unnamed: Unnamed::new(),
            found: Vec::new(),
        }
    }
}

impl Changes {
    /// A change of `key` when `want` declares a value other than `held`'s; a value held in
    /// choices droidless cannot name is shown as the Console shows it, and always differs.
    fn value(&mut self, key: &str, held: Option<String>, want: Option<String>) {
        let Some(want) = want else {
            return;
        };
        let held = held.or_else(|| {
            self.unnamed
                .get(key)
                .map(|shown| format!("set in the Console ({shown})"))
        });
        if held.as_ref() == Some(&want) {
            return;
        }
        self.subject(
            key,
            vec![FieldChange {
                name: key.to_owned(),
                from: held,
                to: Some(want),
            }],
        );
    }

    fn subject(&mut self, subject: &str, fields: Vec<FieldChange>) {
        if fields.is_empty() {
            return;
        }
        self.found.push(WebChange {
            part: self.part,
            subject: subject.to_owned(),
            fields,
        });
    }
}

fn yes_no(value: bool) -> String {
    value.to_string()
}

/// A list of names in a fixed order: `none` when empty.
fn list(names: &[String]) -> String {
    let mut names: Vec<&str> = names.iter().map(String::as_str).collect();
    names.sort_unstable();
    names.dedup();
    if names.is_empty() {
        String::from("none")
    } else {
        names.join(", ")
    }
}

fn audience(audience: &TargetAudience) -> String {
    let mut ages: Vec<AgeGroup> = audience.ages.clone();
    ages.sort_unstable();
    ages.dedup();
    let ages: Vec<&str> = ages.into_iter().map(age_label).collect();
    let appeal = if audience.appeals_to_children {
        "could appeal to children"
    } else {
        "does not appeal to children"
    };
    format!("{}; {appeal}", ages.join(", "))
}

/// How `play/app.yml` writes an age group.
fn age_label(age: AgeGroup) -> &'static str {
    match age {
        AgeGroup::FiveAndUnder => "5-",
        AgeGroup::SixToEight => "6-8",
        AgeGroup::NineToTwelve => "9-12",
        AgeGroup::ThirteenToFifteen => "13-15",
        AgeGroup::SixteenToSeventeen => "16-17",
        AgeGroup::EighteenPlus => "18+",
    }
}

/// A login as a change shows it: its name, then its instructions. Never its password.
fn login(login: &Login) -> String {
    if login.instructions.is_empty() {
        login.name.clone()
    } else {
        format!("{} ({})", login.name, login.instructions)
    }
}

fn declarations_diff(held: &Declarations, want: &Declarations, changes: &mut Changes) {
    changes.value(
        "privacyPolicy",
        held.privacy_policy.clone(),
        want.privacy_policy.clone(),
    );
    changes.value("ads", held.ads.map(yes_no), want.ads.map(yes_no));
    if let Some(want_access) = &want.app_access {
        changes.subject(
            "appAccess",
            access_fields(held.app_access.as_ref(), want_access),
        );
    }
    changes.value(
        "targetAudience",
        held.target_audience.as_ref().map(audience),
        want.target_audience.as_ref().map(audience),
    );
    changes.value(
        "advertisingId",
        held.advertising_id.map(yes_no),
        want.advertising_id.map(yes_no),
    );
    changes.value(
        "governmentApp",
        held.government_app.map(yes_no),
        want.government_app.map(yes_no),
    );
    changes.value(
        "financialFeatures",
        held.financial_features.as_deref().map(list),
        want.financial_features.as_deref().map(list),
    );
    changes.value(
        "healthFeatures",
        held.health_features.as_deref().map(list),
        want.health_features.as_deref().map(list),
    );
    changes.value("news", held.news.map(yes_no), want.news.map(yes_no));
    // The Console gives the rating a questionnaire gave, not its answers: only whether one was
    // submitted is compared.
    if want.content_rating.is_some() && held.content_rating.is_none() {
        changes.subject(
            "contentRating",
            vec![FieldChange {
                name: "contentRating".to_owned(),
                from: None,
                to: Some(format!("play/{CONTENT_RATING}")),
            }],
        );
    }
}

/// The fields of app access that differ: whether it is restricted, then each login by username.
fn access_fields(held: Option<&AppAccess>, want: &AppAccess) -> Vec<FieldChange> {
    let mut fields = Vec::new();
    let held_restricted = held.map(|held| held.restricted);
    if held_restricted != Some(want.restricted) {
        fields.push(FieldChange {
            name: "restricted".to_owned(),
            from: held_restricted.map(yes_no),
            to: Some(yes_no(want.restricted)),
        });
    }
    let held_logins = held.map_or(&[][..], |held| held.logins.as_slice());
    for wanted in &want.logins {
        let before = held_logins
            .iter()
            .find(|login| login.username == wanted.username)
            .map(login);
        let after = login(wanted);
        if before.as_ref() != Some(&after) {
            fields.push(FieldChange {
                name: format!("logins.{}", wanted.username),
                from: before,
                to: Some(after),
            });
        }
    }
    for gone in held_logins.iter().filter(|held| {
        !want
            .logins
            .iter()
            .any(|login| login.username == held.username)
    }) {
        fields.push(FieldChange {
            name: format!("logins.{}", gone.username),
            from: Some(login(gone)),
            to: None,
        });
    }
    fields
}

/// `app` with what the Console holds of a part written in: each value the Console holds, the
/// local one where it holds none, and what the Console cannot give kept as it was (a login's
/// `passwordSecret`, the news answer, the content rating).
pub(crate) fn merge(app: &mut AppFile, held: &WebState) {
    match held {
        WebState::Declarations(held, unnamed) => {
            let local = app.declarations.take().unwrap_or_default();
            // A value held in choices droidless cannot name keeps the local one.
            let features = |key: &str, held: &Option<Vec<String>>, local: Option<Vec<String>>| {
                if unnamed.contains_key(key) {
                    local
                } else {
                    held.clone().or(local)
                }
            };
            let merged = Declarations {
                privacy_policy: held.privacy_policy.clone().or(local.privacy_policy),
                ads: held.ads.or(local.ads),
                app_access: match &held.app_access {
                    Some(access) => Some(with_entries(access, local.app_access.as_ref())),
                    None => local.app_access,
                },
                target_audience: held.target_audience.clone().or(local.target_audience),
                advertising_id: held.advertising_id.or(local.advertising_id),
                government_app: held.government_app.or(local.government_app),
                financial_features: features(
                    "financialFeatures",
                    &held.financial_features,
                    local.financial_features,
                ),
                health_features: features(
                    "healthFeatures",
                    &held.health_features,
                    local.health_features,
                ),
                news: local.news,
                content_rating: local.content_rating,
            };
            app.declarations = (merged != Declarations::default()).then_some(merged);
        }
        WebState::Settings(held) => {
            if held.category.is_some() {
                app.category.clone_from(&held.category);
            }
            // No tags held is written only over tags `play/app.yml` lists.
            if let Some(tags) = &held.tags
                && (!tags.is_empty() || app.tags.is_some())
            {
                app.tags = Some(tags.clone());
            }
        }
    }
}

/// The notes of a pull over `held`: each value `play/app.yml` keeps because the Console holds it
/// in choices droidless cannot name.
pub(crate) fn unnamed_notes(held: &BTreeMap<WebPart, WebState>) -> Vec<String> {
    held.values()
        .filter_map(|state| match state {
            WebState::Declarations(_, unnamed) => Some(unnamed),
            WebState::Settings(_) => None,
        })
        .flatten()
        .map(|(subject, shown)| {
            format!(
                "play/app.yml keeps its {subject}: the Play Console holds choices droidless cannot \
                 name ({shown})"
            )
        })
        .collect()
}

/// The Console's app access, each login keeping the `passwordSecret` the local login of the same
/// username names.
fn with_entries(held: &AppAccess, local: Option<&AppAccess>) -> AppAccess {
    let mut access = held.clone();
    for login in &mut access.logins {
        login.password_entry = local
            .and_then(|local| {
                local
                    .logins
                    .iter()
                    .find(|kept| kept.username == login.username)
            })
            .and_then(|kept| kept.password_entry.clone());
    }
    access
}

#[cfg(test)]
#[path = "web_parts_test.rs"]
mod tests;
