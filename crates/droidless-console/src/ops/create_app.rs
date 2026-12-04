//! `apps create`: the app record, made through the Console's create form.
//!
//! The create call itself was not captured ("Settled → Item 5"), nor what the Console shows once
//! it is done, so the result is judged only by the developer's app list: droidless reads it until
//! the package appears. The form's language list was not observed either, so the form's default
//! language is left as it is; the command sets the language through the official API.

use std::sync::Arc;
use std::time::Duration;

use droidless_core::{Clock, Error, Result, Sleeper, Stage};
use droidless_store::WebStep;
use droidless_store::provision::create_app_checklist;

use crate::{Console, Control, Operation, app_summaries};

/// The developer's page with the create form, as `Console::open` takes it.
const PAGE: &str = "create-new-app";

/// How long the form has to show its name field and Create button once the page is open, and how
/// often droidless looks.
const FORM_WAIT: Duration = Duration::from_secs(10);
const FORM_POLL: Duration = Duration::from_millis(250);
/// How long the new app has to appear in the developer's app list after Create is pressed, and how
/// often droidless reads the list.
const CREATED_WAIT: Duration = Duration::from_secs(60);
const CREATED_POLL: Duration = Duration::from_secs(2);

/// What a person runs to see whether an earlier create made the app.
const CHECK_LISTED: &str = "droidless apps list --web";

const NAME: Control = Control {
    name: "app name field",
    selectors: &[r#"[debug-id="app-name-input"]"#],
};
const PACKAGE: Control = Control {
    name: "package name field",
    selectors: &[r#"[debug-id="app-package-name-input"]"#],
};
const APP: Control = Control {
    name: "app radio",
    selectors: &[r#"[debug-id="app-radio"]"#],
};
const GAME: Control = Control {
    name: "game radio",
    selectors: &[r#"[debug-id="game-radio"]"#],
};
const FREE: Control = Control {
    name: "free radio",
    selectors: &[r#"[debug-id="free-radio"]"#],
};
const PAID: Control = Control {
    name: "paid radio",
    selectors: &[r#"[debug-id="paid-radio"]"#],
};
const GUIDELINES: Control = Control {
    name: "developer policies checkbox",
    selectors: &[r#"[debug-id="guidelines-checkbox"]"#],
};
const EXPORT_LAWS: Control = Control {
    name: "export laws checkbox",
    selectors: &[r#"[debug-id="export-laws-checkbox"]"#],
};
const CREATE: Control = Control {
    name: "Create app button",
    selectors: &[r#"[debug-id="create-app-button"]"#],
};

/// A declaration of the create form: its `--accept` name and the link to its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Term {
    pub name: &'static str,
    pub link: &'static str,
}

/// Each declaration `apps create` knows, with the checkbox that stands for it. Play App Signing
/// has no checkbox on the form as recorded ("Forms", 2026-12-03): Play turns it on by default.
const TERMS: [(Term, Option<Control>); 3] = [
    (
        Term {
            name: "developer-policies",
            link: "https://play.google/developer-content-policy/",
        },
        Some(GUIDELINES),
    ),
    (
        Term {
            name: "play-app-signing",
            link: "https://support.google.com/googleplay/android-developer/answer/9842756",
        },
        None,
    ),
    (
        Term {
            name: "export-laws",
            link: "https://support.google.com/googleplay/android-developer/answer/113770",
        },
        Some(EXPORT_LAWS),
    ),
];

/// What the create form asks of the declarations: those droidless ticks, all named by
/// `--accept`, and the names given that the form does not show, which tick nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    pub ticked: Vec<Term>,
    pub not_asked: Vec<&'static str>,
}

/// Creates the app record through the Console's create form. Its value is the title the
/// developer's app list shows for a package, `None` while there is no such app; `read` and `write`
/// take the package where other operations take the Console app ID, which a new app lacks.
#[derive(Debug, Clone)]
pub struct CreateApp {
    game: bool,
    paid: bool,
    /// The `--accept` names, each a name of [`TERMS`].
    accepted: Vec<&'static str>,
    /// What the waits for the form and for the new app measure and sleep with.
    clock: Arc<dyn Clock>,
    sleeper: Arc<dyn Sleeper>,
}

impl CreateApp {
    /// The operation for an app (or a game), free (or paid), whose declarations `accept` names;
    /// its waits go through `clock` and `sleeper`.
    ///
    /// # Errors
    ///
    /// Fails in the `usage` stage when a name of `accept` is not a declaration of the form.
    pub fn new(
        game: bool,
        paid: bool,
        accept: &[String],
        clock: Arc<dyn Clock>,
        sleeper: Arc<dyn Sleeper>,
    ) -> Result<Self> {
        let mut accepted = Vec::new();
        for given in accept {
            let Some((term, _)) = TERMS.iter().find(|(term, _)| term.name == given) else {
                return Err(Error::new(
                    Stage::Usage,
                    format!("--accept {given} is not a declaration of apps create"),
                )
                .with_fix(format!("name {}", names(TERMS.iter().map(|(t, _)| t.name)))));
            };
            if !accepted.contains(&term.name) {
                accepted.push(term.name);
            }
        }
        Ok(Self {
            game,
            paid,
            accepted,
            clock,
            sleeper,
        })
    }

    /// Checks, changing nothing, that the package is free among the developer's own apps (a
    /// package another developer holds is not seen), opens the create form, and finds which
    /// declarations it shows: each must be named by `--accept`.
    ///
    /// # Errors
    ///
    /// Fails in the `account` stage when the package is already one of the developer's apps,
    /// saying an earlier create may have made it; in the `usage` stage when the form shows a
    /// declaration `--accept` does not name; in the `web` stage (exit 25) when the form or all of
    /// its declarations do not show; and as the Console's steps do.
    pub fn prepare(&self, console: &mut dyn Console, package: &str) -> Result<Prepared> {
        if app_summaries(console)?
            .iter()
            .any(|app| app.package == package)
        {
            return Err(Error::new(
                Stage::Account,
                format!(
                    "{package} is already an app of developer {}, perhaps made by an earlier apps create",
                    console.developer()
                ),
            )
            .with_fix(format!(
                "{CHECK_LISTED} shows it; if apps create made it, set its language with droidless apps update --app {package} --default-language <locale>; otherwise choose another package"
            )));
        }
        console.open(PAGE)?;
        self.shown(console)
    }

    /// Fills the create form, presses Create, and reads the developer's app list until the
    /// package appears: the Console app ID of the new app. The saved notice is not waited for,
    /// since none was observed on this form. Run [`prepare`](Self::prepare) first, which checks
    /// the package is free.
    ///
    /// # Errors
    ///
    /// Fails as [`Operation::write`] does; and in the `web` stage (exit 26) when the package does
    /// not appear in time, or with the read's stage when the session is lost, saying the app may
    /// have been created and how to check.
    pub fn create(&self, console: &mut dyn Console, package: &str, name: &str) -> Result<String> {
        self.write(console, package, &Some(name.to_owned()))?;
        let start = self.clock.monotonic();
        let mut last = None;
        for _ in 0..polls(CREATED_WAIT, CREATED_POLL) {
            self.sleeper.sleep(CREATED_POLL);
            match app_summaries(console) {
                Ok(apps) => {
                    if let Some(app) = apps.into_iter().find(|app| app.package == package) {
                        return Ok(app.app_id);
                    }
                }
                Err(error) if error.stage() == Stage::WebSession => {
                    return Err(self.maybe_created(console, package, error.stage(), error.cause()));
                }
                Err(error) => last = Some(error),
            }
            if self.clock.monotonic().saturating_sub(start) >= CREATED_WAIT {
                break;
            }
        }
        let mut cause = format!(
            "{package} did not appear among developer {}'s apps within {} s of pressing Create app",
            console.developer(),
            CREATED_WAIT.as_secs()
        );
        if let Some(error) = last {
            cause.push_str(&format!(" (the last read: {})", error.cause()));
        }
        Err(self.maybe_created(console, package, Stage::WebWrite, &cause))
    }

    /// The error of a create whose outcome is not known: `cause`, that the app may have been
    /// created, and how to check before trying again.
    fn maybe_created(
        &self,
        console: &dyn Console,
        package: &str,
        stage: Stage,
        cause: &str,
    ) -> Error {
        let checklist = self.checklist(Some(console.developer())).instructions();
        Error::new(
            stage,
            format!("{cause}; the app may have been created").replace(" — ", ": "),
        )
        .with_fix(format!(
            "run {CHECK_LISTED}: if {package} is listed, the app was created, so set its language with droidless apps update --app {package} --default-language <locale>; if not, {checklist}"
        ))
    }

    /// Waits for the form's name field and Create button, which every create form shows.
    fn wait_for_form(&self, console: &mut dyn Console) -> Result<()> {
        let start = self.clock.monotonic();
        let mut gone = NAME;
        for _ in 0..=polls(FORM_WAIT, FORM_POLL) {
            match (console.present(&NAME)?, console.present(&CREATE)?) {
                (Some(_), Some(_)) => return Ok(()),
                (None, _) => gone = NAME,
                (_, None) => gone = CREATE,
            }
            if self.clock.monotonic().saturating_sub(start) >= FORM_WAIT {
                break;
            }
            self.sleeper.sleep(FORM_POLL);
        }
        Err(self.shape(
            console,
            &format!("the Console's create form shows no {}", gone.name),
        ))
    }

    /// A form droidless does not know: exit 25, with the checklist as the fix.
    fn shape(&self, console: &dyn Console, cause: &str) -> Error {
        Error::new(Stage::ConsoleShape, cause)
            .with_fix(self.checklist(Some(console.developer())).instructions())
    }

    /// The declarations the open form shows, refused unless `--accept` names each.
    fn shown(&self, console: &mut dyn Console) -> Result<Prepared> {
        self.wait_for_form(console)?;
        let mut prepared = Prepared {
            ticked: Vec::new(),
            not_asked: Vec::new(),
        };
        let mut missing = Vec::new();
        let mut any_shown = false;
        for (term, control) in &TERMS {
            let shown = match control {
                Some(control) => console.present(control)?.is_some(),
                None => false,
            };
            any_shown |= shown;
            let named = self.accepted.contains(&term.name);
            match (shown, named) {
                (true, true) => prepared.ticked.push(*term),
                (true, false) => missing.push(*term),
                (false, true) => prepared.not_asked.push(term.name),
                (false, false) => {}
            }
        }
        if !any_shown {
            return Err(self.shape(
                console,
                "the Console's create form shows none of the declarations droidless knows",
            ));
        }
        if missing.is_empty() {
            return Ok(prepared);
        }
        let asked: Vec<&str> = prepared
            .ticked
            .iter()
            .chain(&missing)
            .map(|term| term.name)
            .collect();
        Err(Error::new(
            Stage::Usage,
            format!(
                "the Console's create form asks to accept {}, which --accept does not name",
                names(missing.iter().map(|term| term.name))
            ),
        )
        .with_fix(format!(
            "read {}, then pass --accept {} if you accept them",
            missing
                .iter()
                .map(|term| term.link)
                .collect::<Vec<_>>()
                .join(" and "),
            asked.join(",")
        )))
    }
}

impl Operation for CreateApp {
    type Value = Option<String>;
    const ID: &'static str = "web:create-app";

    fn name(&self) -> &'static str {
        "the app record"
    }

    fn page(&self, _app: &str) -> String {
        PAGE.to_owned()
    }

    fn read(&self, console: &mut dyn Console, app: &str) -> Result<Option<String>> {
        Ok(app_summaries(console)?
            .into_iter()
            .find(|summary| summary.package == app)
            .map(|summary| summary.name))
    }

    fn write(&self, console: &mut dyn Console, app: &str, want: &Option<String>) -> Result<()> {
        let Some(name) = want else {
            return Err(Error::new(Stage::Run, "apps create cannot remove an app")
                .with_fix("report this as a bug"));
        };
        console.open(PAGE)?;
        let prepared = self.shown(console)?;
        console.fill(&NAME, name)?;
        console.fill(&PACKAGE, app)?;
        console.press(if self.game { &GAME } else { &APP })?;
        console.press(if self.paid { &PAID } else { &FREE })?;
        for (term, control) in &TERMS {
            if let Some(control) = control
                && prepared.ticked.contains(term)
            {
                console.set_checked(control, true)?;
            }
        }
        console.press(&CREATE)
    }

    fn checklist(&self, developer: Option<&str>) -> WebStep {
        create_app_checklist(developer)
    }

    fn controls(&self) -> &'static [Control] {
        &[
            NAME,
            PACKAGE,
            APP,
            GAME,
            FREE,
            PAID,
            GUIDELINES,
            EXPORT_LAWS,
            CREATE,
        ]
    }
}

/// How many looks a wait of `wait` makes, one every `poll`.
fn polls(wait: Duration, poll: Duration) -> u128 {
    wait.as_millis() / poll.as_millis().max(1)
}

/// `a`, `a and b`, `a, b and c`.
fn names<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let names: Vec<&str> = names.collect();
    match names.split_last() {
        None => String::new(),
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
#[path = "create_app_test.rs"]
mod tests;
