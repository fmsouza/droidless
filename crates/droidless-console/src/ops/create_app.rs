//! `apps create`: the app record, made through the Console's create form.
//!
//! The create call itself was not captured ("Settled → Item 5"), so the result is read back from
//! the developer's app list. The form's language list was not observed either, so the form's
//! default language is left as it is; the command sets the language through the official API.

use droidless_core::{Error, Result, Stage};
use droidless_store::WebStep;
use droidless_store::provision::create_app_checklist;

use crate::{Console, Control, Operation, app_id, app_summaries, write_verified};

/// The developer's page with the create form, as `Console::open` takes it.
const PAGE: &str = "create-new-app";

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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateApp {
    game: bool,
    paid: bool,
    /// The `--accept` names, each a name of [`TERMS`].
    accepted: Vec<&'static str>,
}

impl CreateApp {
    /// The operation for an app (or a game), free (or paid), whose declarations `accept` names.
    ///
    /// # Errors
    ///
    /// Fails in the `usage` stage when a name of `accept` is not a declaration of the form.
    pub fn new(game: bool, paid: bool, accept: &[String]) -> Result<Self> {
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
        })
    }

    /// Checks, changing nothing, that the developer has no app with `package`, opens the create
    /// form, and finds which declarations it shows: each must be named by `--accept`.
    ///
    /// # Errors
    ///
    /// Fails in the `account` stage when the package is already one of the developer's apps, in
    /// the `usage` stage when the form shows a declaration `--accept` does not name, and as the
    /// Console's steps do.
    pub fn prepare(&self, console: &mut dyn Console, package: &str) -> Result<Prepared> {
        if app_summaries(console)?
            .iter()
            .any(|app| app.package == package)
        {
            return Err(Error::new(
                Stage::Account,
                format!(
                    "{package} is already an app of developer {}",
                    console.developer()
                ),
            )
            .with_fix(format!(
                "use it with --app {package}, or choose another package"
            )));
        }
        console.open(PAGE)?;
        self.shown(console)
    }

    /// Fills the create form, saves it and reads the app back: the Console app ID of the new
    /// app. Run [`prepare`](Self::prepare) first, which checks the package is free.
    ///
    /// # Errors
    ///
    /// Fails as [`write_verified`] does, and as [`app_id`] does.
    pub fn create(&self, console: &mut dyn Console, package: &str, name: &str) -> Result<String> {
        write_verified(self, console, package, &Some(name.to_owned()))?;
        app_id(console, package)
    }

    /// The declarations the open form shows, refused unless `--accept` names each.
    fn shown(&self, console: &mut dyn Console) -> Result<Prepared> {
        let mut prepared = Prepared {
            ticked: Vec::new(),
            not_asked: Vec::new(),
        };
        let mut missing = Vec::new();
        for (term, control) in &TERMS {
            let shown = match control {
                Some(control) => console.present(control)?.is_some(),
                None => false,
            };
            let named = self.accepted.contains(&term.name);
            match (shown, named) {
                (true, true) => prepared.ticked.push(*term),
                (true, false) => missing.push(*term),
                (false, true) => prepared.not_asked.push(term.name),
                (false, false) => {}
            }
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
