//! The store's web parts, read and written through the Console's operations: `ConsoleWebParts`.
//!
//! It reads every declaration the Console gives, writes only what an operation writes and reads
//! back (`writes()`), and hands every other declared value over as the operation's checklist step.
//! The settings (category and tags) are read only: each change is a step naming the English names
//! to pick. Every read of the tag list is written into the tag cache, which `store validate`
//! checks `play/app.yml`'s tags against.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use droidless_core::{Error, Random, Result, Secret, Stage};
use droidless_manifest::{
    AppAccess as DeclaredAccess, CONTENT_RATING, ContentRating as DeclaredRating, Declarations,
    Login, TargetAudience as DeclaredAudience, WebPart,
};
use droidless_store::declarations::{declarations_checklist, news_checklist, settings_checklist};
use droidless_store::{
    ByHand, FieldChange, Settings, Sorted, Unnamed, WebChange, WebParts, WebState, WebStep,
    WriteFailed,
};

use crate::{
    Access, Ads, AppAccess, Audience, Category, Console, ContentRating, Operation, Policy,
    PolicyAnswer, PolicyId, PrivacyPolicy, Tag, Tags, TargetAudience, app_id, category_name,
    read_store_settings, write_and_verify, write_tag_cache,
};

/// What `store push` asks of the session beyond the plan.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WebOptions {
    /// `--resend-logins`: hand over every declared login the Console already holds, to enter its
    /// password again.
    pub resend_logins: bool,
    /// `--resend-rating`: hand over the content-rating questionnaire although a rating is held.
    pub resend_rating: bool,
}

/// The store's web parts as the Console's operations read and write them.
pub struct ConsoleWebParts {
    console: Box<dyn Console>,
    options: WebOptions,
    /// The Console's ID of each app, by package.
    apps: BTreeMap<String, String>,
    /// What the Console held of each app's declarations when first read, and those it holds in
    /// choices droidless cannot name, by package.
    held: BTreeMap<String, (Declarations, Unnamed)>,
    /// App access to write, with the password of each login the Console does not hold.
    access: Option<Access>,
    /// What the Console held of each app's settings when first read, by package.
    settings: BTreeMap<String, Settings>,
    /// The English name of each tag the Console lists, by slug, from the last read.
    tag_names: BTreeMap<String, String>,
    /// Where the tag list is cached, and the random source of its writes.
    tag_cache: Option<(PathBuf, Arc<dyn Random>)>,
}

impl std::fmt::Debug for ConsoleWebParts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConsoleWebParts")
            .field("developer", &self.console.developer())
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

impl ConsoleWebParts {
    #[must_use]
    pub fn new(console: Box<dyn Console>, options: WebOptions) -> Self {
        Self {
            console,
            options,
            apps: BTreeMap::new(),
            held: BTreeMap::new(),
            access: None,
            settings: BTreeMap::new(),
            tag_names: BTreeMap::new(),
            tag_cache: None,
        }
    }

    /// The Console the parts read and write through, for a command's other Console steps in the
    /// same browser (D8).
    pub fn console(&mut self) -> &mut dyn Console {
        &mut *self.console
    }

    /// The same parts, writing the tag list into the tag cache below `cache` after every read of
    /// it.
    #[must_use]
    pub fn with_tag_cache(mut self, cache: PathBuf, random: Arc<dyn Random>) -> Self {
        self.tag_cache = Some((cache, random));
        self
    }

    /// Looks up the password of each login of `declared`'s app access that a write will add: one
    /// the Console does not hold, when droidless writes app access at all. Nothing is written
    /// here, and nothing is looked up for a change that stays by hand.
    ///
    /// # Errors
    ///
    /// Fails as the Console's reads and `lookup` do, and in the `config` stage when a login to
    /// add has no password.
    pub fn resolve_logins(
        &mut self,
        package: &str,
        declared: &Declarations,
        lookup: &mut dyn FnMut(&str) -> Result<Option<Secret>>,
    ) -> Result<()> {
        let Some(want) = &declared.app_access else {
            return Ok(());
        };
        let held = self
            .held(package)?
            .0
            .app_access
            .as_ref()
            .map(Access::declared);
        let wanted = Access::declared(want);
        if held.as_ref() == Some(&wanted)
            || !AppAccess.writes(held.as_ref(), &wanted, self.options.resend_logins)
        {
            return Ok(());
        }
        self.access = Some(AppAccess.resolve(want, held.as_ref(), lookup)?);
        Ok(())
    }

    /// The Console's ID of the app `package`, read once.
    fn app(&mut self, package: &str) -> Result<String> {
        if let Some(id) = self.apps.get(package) {
            return Ok(id.clone());
        }
        let id = app_id(&mut *self.console, package)?;
        self.apps.insert(package.to_owned(), id.clone());
        Ok(id)
    }

    /// What the Console holds of `package`'s declarations, read once.
    fn held(&mut self, package: &str) -> Result<&(Declarations, Unnamed)> {
        if !self.held.contains_key(package) {
            let app = self.app(package)?;
            let read = read_declarations(&mut *self.console, &app)?;
            self.held.insert(package.to_owned(), read);
        }
        self.held
            .get(package)
            .ok_or_else(|| bug("declarations it did not keep"))
    }

    /// What the Console holds of `package`'s settings, read once: the store settings, whose tag
    /// list goes into the tag cache, then, when they hold a category, its name from the page.
    fn held_settings(&mut self, package: &str) -> Result<Settings> {
        if let Some(settings) = self.settings.get(package) {
            return Ok(settings.clone());
        }
        let app = self.app(package)?;
        let read = read_store_settings(&mut *self.console, &app)?;
        let list = read.tags;
        if let Some((cache, random)) = &self.tag_cache {
            write_tag_cache(cache, &list.all, &**random)?;
        }
        self.tag_names = list
            .all
            .iter()
            .map(|tag| (tag.slug(), tag.name.clone()))
            .collect();
        let mut tags: Vec<String> = list.app.iter().map(Tag::slug).collect();
        tags.sort();
        tags.dedup();
        // The page is opened only when the read says the app holds a category.
        let category = if read.has_category {
            Some(Category.read_shown(&mut *self.console, &app)?)
        } else {
            None
        };
        let settings = Settings {
            category,
            tags: Some(tags),
        };
        self.settings.insert(package.to_owned(), settings.clone());
        Ok(settings)
    }

    /// The step of a settings change: the settings' checklist, after a step naming the English
    /// names to pick. A tag the Console's list does not hold is named by its slug.
    fn settings_step(&self, subject: &str, held: &Settings, want: &Settings) -> WebStep {
        let mut step = settings_checklist(Some(self.console.developer()));
        let first = if subject == "category" {
            want.category
                .as_deref()
                .map(|id| format!("Choose the category \"{}\"", category_name(id)))
        } else {
            let set = |tags: &Option<Vec<String>>| -> BTreeSet<String> {
                tags.iter().flatten().cloned().collect()
            };
            let (held, want) = (set(&held.tags), set(&want.tags));
            let named = |slugs: Vec<&String>| {
                quoted_names(slugs.into_iter().map(|slug| {
                    self.tag_names
                        .get(slug)
                        .map_or(slug.as_str(), String::as_str)
                }))
            };
            let tick = named(want.difference(&held).collect());
            let untick = named(held.difference(&want).collect());
            match (tick.is_empty(), untick.is_empty()) {
                (true, true) => None,
                (false, true) => Some(format!("In Manage tags, tick {tick}")),
                (true, false) => Some(format!("In Manage tags, untick {untick}")),
                (false, false) => Some(format!("In Manage tags, tick {tick} and untick {untick}")),
            }
        };
        if let Some(first) = first {
            step.steps.insert(0, first);
        }
        step
    }

    /// App access as `want` declares it, with the passwords `resolve_logins` looked up.
    fn access_to_write(&self, package: &str, want: &DeclaredAccess) -> Result<Access> {
        if let Some(access) = &self.access {
            return Ok(access.clone());
        }
        let held = self
            .held
            .get(package)
            .and_then(|(held, _)| held.app_access.as_ref())
            .map(Access::declared);
        let wanted = Access::declared(want);
        let new = wanted.logins.iter().any(|login| {
            !held.as_ref().is_some_and(|held| {
                held.logins
                    .iter()
                    .any(|kept| kept.username == login.username)
            })
        });
        if new {
            return Err(bug("a new reviewer login without looking up its password"));
        }
        Ok(wanted)
    }
}

/// `"a"`, `"a" and "b"`, `"a", "b" and "c"`.
fn quoted_names<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let quoted: Vec<String> = names.map(|name| format!("\"{name}\"")).collect();
    crate::ops::names(quoted.iter().map(String::as_str))
}

/// The refusal of a step droidless should not have reached: a bug in its caller.
fn bug(what: &str) -> Error {
    Error::new(Stage::Run, format!("droidless cannot write {what}"))
        .with_fix("report this as a bug")
}

/// Every declaration the Console gives of `app`, as `play/app.yml` would declare it. The news
/// answer is not read; a submitted content rating is held with the email it gave, and no
/// category (the overview gives none). A policy answer droidless cannot name reads as no answer,
/// and is listed with the option ids the Console holds.
fn read_declarations(console: &mut dyn Console, app: &str) -> Result<(Declarations, Unnamed)> {
    let privacy_policy = PrivacyPolicy.read(console, app)?;
    let ads = Ads.read(console, app)?;
    // In the order of `PolicyId::ALL`: the reads share one path.
    let mut policy = |id| Policy { id }.read(console, app);
    let advertising_id = policy(PolicyId::AdvertisingId)?;
    let government_app = policy(PolicyId::GovernmentApps)?;
    let financial_features = policy(PolicyId::FinancialFeatures)?;
    let health_features = policy(PolicyId::Health)?;
    let access = AppAccess.read(console, app)?;
    let audience = TargetAudience.read(console, app)?;
    let rating = ContentRating::default().read(console, app)?;
    let unnamed: Unnamed = [
        ("advertisingId", &advertising_id),
        ("governmentApp", &government_app),
        ("financialFeatures", &financial_features),
        ("healthFeatures", &health_features),
    ]
    .into_iter()
    .filter_map(|(subject, held)| match held {
        PolicyAnswer::SetInConsole(ids) => {
            let ids: Vec<String> = ids.iter().map(u64::to_string).collect();
            Some((subject.to_owned(), format!("ids {}", ids.join(", "))))
        }
        _ => None,
    })
    .collect();
    let declarations = Declarations {
        privacy_policy,
        ads,
        app_access: access.map(|access| DeclaredAccess {
            restricted: access.restricted,
            logins: access
                .logins
                .into_iter()
                .map(|login| Login {
                    name: login.name,
                    username: login.username,
                    password_entry: None,
                    instructions: login.instructions,
                })
                .collect(),
        }),
        target_audience: audience.map(|audience| DeclaredAudience {
            ages: audience.ages,
            appeals_to_children: audience.appeals_to_children.unwrap_or(false),
        }),
        advertising_id: answer(&advertising_id),
        government_app: answer(&government_app),
        financial_features: features(&financial_features),
        health_features: features(&health_features),
        news: None,
        content_rating: rating.map(|rating| DeclaredRating {
            email: rating.email.unwrap_or_default(),
            category: String::new(),
            answers: CONTENT_RATING.to_owned(),
        }),
    };
    Ok((declarations, unnamed))
}

fn answer(held: &PolicyAnswer) -> Option<bool> {
    match held {
        PolicyAnswer::Answer(yes) => Some(*yes),
        _ => None,
    }
}

fn features(held: &PolicyAnswer) -> Option<Vec<String>> {
    match held {
        PolicyAnswer::Features(features) => Some(features.clone()),
        _ => None,
    }
}

/// The Console's answer of a yes-or-no declaration `play/app.yml` declares as `declared`.
fn policy_answer(declared: Option<bool>) -> PolicyAnswer {
    declared.map_or(PolicyAnswer::Unanswered, PolicyAnswer::Answer)
}

/// The Console's answer of a feature declaration `play/app.yml` declares as `declared`.
fn policy_features(declared: Option<&Vec<String>>) -> PolicyAnswer {
    declared.map_or(PolicyAnswer::Unanswered, |features| {
        PolicyAnswer::Features(features.clone())
    })
}

/// The policy declaration a subject names.
fn policy_of(subject: &str) -> Option<Policy> {
    let id = match subject {
        "advertisingId" => PolicyId::AdvertisingId,
        "governmentApp" => PolicyId::GovernmentApps,
        "financialFeatures" => PolicyId::FinancialFeatures,
        "healthFeatures" => PolicyId::Health,
        _ => return None,
    };
    Some(Policy { id })
}

impl ConsoleWebParts {
    /// Whether droidless writes `subject` as `want` declares it over `held`, and the step a
    /// person follows when it does not.
    fn writes(&self, subject: &str, held: &Declarations, want: &Declarations) -> (bool, WebStep) {
        let developer = Some(self.console.developer());
        match subject {
            "privacyPolicy" => (true, PrivacyPolicy.checklist(developer)),
            "ads" => (Ads.writes(&want.ads), Ads.checklist(developer)),
            "appAccess" => {
                let held = held.app_access.as_ref().map(Access::declared);
                let wanted = want.app_access.as_ref().map(Access::declared);
                let writes = wanted.as_ref().is_some_and(|wanted| {
                    AppAccess.writes(held.as_ref(), wanted, self.options.resend_logins)
                });
                (writes, AppAccess.checklist(developer))
            }
            "targetAudience" => {
                let writes = want
                    .target_audience
                    .as_ref()
                    .is_some_and(|audience| TargetAudience.writes(&Audience::declared(audience)));
                (writes, TargetAudience.checklist(developer))
            }
            "contentRating" => (
                ContentRating::default().writes(),
                ContentRating::default().checklist(developer),
            ),
            other => match policy_of(other) {
                Some(policy) => {
                    let wanted = match policy.id {
                        PolicyId::AdvertisingId => policy_answer(want.advertising_id),
                        PolicyId::GovernmentApps => policy_answer(want.government_app),
                        PolicyId::FinancialFeatures => {
                            policy_features(want.financial_features.as_ref())
                        }
                        PolicyId::Health => policy_features(want.health_features.as_ref()),
                    };
                    (policy.writes(&wanted), policy.checklist(developer))
                }
                None => (false, news_checklist(developer)),
            },
        }
    }

    /// The step of `subject`, a value the Console holds in choices droidless cannot name: its
    /// checklist, after a step saying why.
    fn unnamed_step(&self, subject: &str) -> WebStep {
        let developer = Some(self.console.developer());
        let mut step = policy_of(subject).map_or_else(
            || declarations_checklist(developer),
            |policy| policy.checklist(developer),
        );
        step.steps.insert(
            0,
            format!("The Console holds choices droidless cannot name; set {subject} there"),
        );
        step
    }

    /// The steps the options add for values that do not differ: each held login to enter again
    /// (`--resend-logins`), and the questionnaire (`--resend-rating`).
    fn resends(&self, held: &Declarations, want: &Declarations, sorted: &mut Sorted) {
        let developer = Some(self.console.developer());
        let by_hand = |sorted: &Sorted, subject: &str| {
            sorted
                .by_hand
                .iter()
                .any(|item| item.change.subject == subject)
        };
        if self.options.resend_logins
            && let (Some(held), Some(want)) = (&held.app_access, &want.app_access)
        {
            let fields: Vec<FieldChange> = want
                .logins
                .iter()
                .filter(|login| {
                    held.logins
                        .iter()
                        .any(|kept| kept.username == login.username)
                })
                .map(|login| FieldChange {
                    name: format!("logins.{}.password", login.username),
                    from: None,
                    to: Some(format!("the password in {}", login.password_entry_name())),
                })
                .collect();
            // A login that differs is already a step of app access: its password joins it.
            match sorted
                .by_hand
                .iter_mut()
                .find(|item| item.change.subject == "appAccess")
            {
                Some(item) => item.change.fields.extend(fields),
                None if !fields.is_empty() => sorted.by_hand.push(ByHand {
                    change: WebChange {
                        part: WebPart::Declarations,
                        subject: "appAccess".to_owned(),
                        fields,
                    },
                    step: AppAccess.checklist(developer),
                }),
                None => {}
            }
        }
        if self.options.resend_rating
            && want.content_rating.is_some()
            && held.content_rating.is_some()
            && !by_hand(sorted, "contentRating")
        {
            sorted.by_hand.push(ByHand {
                change: WebChange {
                    part: WebPart::Declarations,
                    subject: "contentRating".to_owned(),
                    fields: vec![FieldChange {
                        name: "contentRating".to_owned(),
                        from: Some("submitted".to_owned()),
                        to: Some(format!("play/{CONTENT_RATING}")),
                    }],
                },
                step: ContentRating::default().checklist(developer),
            });
        }
    }
}

impl WebParts for ConsoleWebParts {
    fn covers(&self, part: WebPart) -> bool {
        matches!(part, WebPart::Declarations | WebPart::Settings)
    }

    fn read(&mut self, package: &str, part: WebPart) -> Result<WebState> {
        match part {
            WebPart::Declarations => {
                let (declarations, unnamed) = self.held(package)?.clone();
                Ok(WebState::Declarations(declarations, unnamed))
            }
            WebPart::Settings => Ok(WebState::Settings(self.held_settings(package)?)),
            other => Err(Error::new(
                Stage::Run,
                format!(
                    "droidless does not read the {} through the Play Console yet",
                    other.as_str()
                ),
            )
            .with_fix("report this as a bug")),
        }
    }

    fn sort(&self, held: &WebState, want: &WebState, changes: Vec<WebChange>) -> Sorted {
        let mut sorted = Sorted::default();
        if let (WebState::Settings(held), WebState::Settings(want)) = (held, want) {
            // The settings are not written in M6: each change is a step by hand.
            sorted.by_hand = changes
                .into_iter()
                .map(|change| {
                    let step = self.settings_step(&change.subject, held, want);
                    ByHand { change, step }
                })
                .collect();
            return sorted;
        }
        let (WebState::Declarations(held, unnamed), WebState::Declarations(want, _)) = (held, want)
        else {
            return sorted;
        };
        for change in changes {
            if unnamed.contains_key(&change.subject) {
                let step = self.unnamed_step(&change.subject);
                sorted.by_hand.push(ByHand { change, step });
                continue;
            }
            let (writes, step) = self.writes(&change.subject, held, want);
            if writes {
                sorted.writes.push(change);
            } else {
                sorted.by_hand.push(ByHand { change, step });
            }
        }
        self.resends(held, want, &mut sorted);
        sorted
    }

    fn write(
        &mut self,
        package: &str,
        change: &WebChange,
        want: &WebState,
    ) -> std::result::Result<(), WriteFailed> {
        let want = match want {
            WebState::Declarations(want, _) => want,
            // The last guard: the plan hands every settings change over by hand.
            WebState::Settings(settings) => {
                let app = self.app(package)?;
                let console = &mut *self.console;
                return match change.subject.as_str() {
                    "category" => write_and_verify(&Category, console, &app, &settings.category),
                    "tags" => {
                        let tags = settings.tags.clone().unwrap_or_default();
                        write_and_verify(&Tags, console, &app, &tags)
                    }
                    subject => Err(bug(&format!("the setting {subject}")).into()),
                };
            }
        };
        // The last guard: a value the Console holds in choices droidless cannot name is never
        // written over; the plan hands it over by hand.
        if self
            .held
            .get(package)
            .is_some_and(|(_, unnamed)| unnamed.contains_key(&change.subject))
        {
            return Err(bug(&format!(
                "{} over choices the Console holds that it cannot name",
                change.subject
            ))
            .into());
        }
        let app = self.app(package)?;
        let access = match (change.subject.as_str(), &want.app_access) {
            ("appAccess", Some(declared)) => Some(self.access_to_write(package, declared)?),
            _ => None,
        };
        let console = &mut *self.console;
        match change.subject.as_str() {
            "privacyPolicy" => {
                write_and_verify(&PrivacyPolicy, console, &app, &want.privacy_policy)
            }
            "ads" => write_and_verify(&Ads, console, &app, &want.ads),
            "appAccess" => write_and_verify(&AppAccess, console, &app, &access),
            "targetAudience" => {
                let audience = want.target_audience.as_ref().map(Audience::declared);
                write_and_verify(&TargetAudience, console, &app, &audience)
            }
            subject => {
                let Some(policy) = policy_of(subject) else {
                    return Err(bug(&format!("the declaration {subject}")).into());
                };
                let wanted = match policy.id {
                    PolicyId::AdvertisingId => policy_answer(want.advertising_id),
                    PolicyId::GovernmentApps => policy_answer(want.government_app),
                    PolicyId::FinancialFeatures => {
                        policy_features(want.financial_features.as_ref())
                    }
                    PolicyId::Health => policy_features(want.health_features.as_ref()),
                };
                write_and_verify(&policy, console, &app, &wanted)
            }
        }
    }
}

#[cfg(test)]
#[path = "web_parts_test.rs"]
mod tests;
