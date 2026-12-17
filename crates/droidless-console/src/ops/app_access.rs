//! App access: whether reviewers need a sign-in, and the logins they use.
//!
//! The page data (`testingCredentials:startupData`, "On the wire → Page data reads") holds field 1:
//! `1.1` is 1 when access is restricted, each `1.2` a login (`2` username, `4` instructions, `5`
//! name). A login's field `3` is its password, in plain text: its bytes arrive in droidless's
//! process with the rest of the answer, but droidless never decodes the field, so no value read
//! back holds a password, and `1.3` (likely the Android testing-consent switch) is not read
//! either.
//!
//! The form's recorded controls pick restricted or not and add a login; none edits or removes a
//! login the Console holds. So droidless writes the restriction and adds new logins, and a changed
//! or removed login is the step's checklist ([`AppAccess::writes`]). The testing-consent switch is
//! never touched.

use droidless_core::{Error, Result, Secret, Stage};
use droidless_store::WebStep;
use droidless_store::declarations::app_access_checklist;

use super::{SAVE, app_page, by_hand, unwritable};
use crate::rpc::CONSOLE_FIX;
use crate::{Any, Console, Control, Message, Operation, Rpc};

/// The page of the form, below the app's pages.
const PAGE: &str = "app-content/testing-credentials";
/// The page-data read, and the type it answers.
const STARTUP: &str = "appContent/testingCredentials";
pub(crate) const STARTUP_TYPE: &str =
    "play.console.apps.api.appcontent.TestingCredentialsPageStartupData";

/// The radio of "all or some functionality is restricted".
const RESTRICTED: Control = Control {
    name: "restricted access radio",
    selectors: &[r#"[debug-id="login-required-expandable-section"] material-radio"#],
};
/// The radio of "all functionality is available without special access".
const UNRESTRICTED: Control = Control {
    name: "unrestricted access radio",
    selectors: &[r#"[debug-id="login-not-required-expandable-section"] material-radio"#],
};
/// The button that opens the overlay of a new login.
const ADD: Control = Control {
    name: "add login button",
    selectors: &[r#"[debug-id="add-credential-button"]"#],
};
const NAME: Control = Control {
    name: "login name field",
    selectors: &[r#"[debug-id="name-input"]"#],
};
const USERNAME: Control = Control {
    name: "login username field",
    selectors: &[r#"[debug-id="username-input"]"#],
};
const PASSWORD: Control = Control {
    name: "login password field",
    selectors: &[r#"[debug-id="password-input"]"#],
};
const INSTRUCTIONS: Control = Control {
    name: "login instructions field",
    selectors: &[r#"[debug-id="additional-details-input"]"#],
};
/// "No other information is required to access my app", ticked for a login without instructions.
const NO_INSTRUCTIONS: Control = Control {
    name: "no instructions needed checkbox",
    selectors: &[r#"[debug-id="no-additional-details-required-checkbox"]"#],
};
/// The overlay's Add, which puts the login on the page; the page's Save then saves it.
const APPLY: Control = Control {
    name: "login apply button",
    selectors: &[r#"[debug-id="apply-button"]"#],
};

/// Whether the app's review needs a sign-in, and the reviewers' logins.
#[derive(Debug, Clone, Default)]
pub struct Access {
    pub restricted: bool,
    pub logins: Vec<ReviewerLogin>,
}

/// One reviewer's login. Its password is set only on a login droidless sends; the Console's is
/// never read, and equality ignores it.
#[derive(Debug, Clone, Default)]
pub struct ReviewerLogin {
    pub name: String,
    pub username: String,
    pub instructions: String,
    /// The password to fill; `Debug` shows it as `<redacted>`.
    pub password: Option<Secret>,
}

impl ReviewerLogin {
    /// The fields equality compares: everything but the password.
    fn key(&self) -> (&str, &str, &str) {
        (&self.username, &self.name, &self.instructions)
    }
}

impl PartialEq for ReviewerLogin {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

impl Eq for ReviewerLogin {}

impl PartialEq for Access {
    /// The same restriction and the same logins in any order; passwords are not compared.
    fn eq(&self, other: &Self) -> bool {
        self.restricted == other.restricted && sorted_keys(self) == sorted_keys(other)
    }
}

impl Eq for Access {}

/// The compared fields of each login, in a fixed order.
fn sorted_keys(access: &Access) -> Vec<(&str, &str, &str)> {
    let mut keys: Vec<(&str, &str, &str)> = access.logins.iter().map(ReviewerLogin::key).collect();
    keys.sort_unstable();
    keys
}

impl Access {
    /// What `declarations.appAccess` of `play/app.yml` declares, with no password.
    #[must_use]
    pub fn declared(declared: &droidless_manifest::AppAccess) -> Access {
        Access {
            restricted: declared.restricted,
            logins: declared
                .logins
                .iter()
                .map(|login| ReviewerLogin {
                    name: login.name.clone(),
                    username: login.username.clone(),
                    instructions: login.instructions.clone(),
                    password: None,
                })
                .collect(),
        }
    }

    /// Whether a login with `username` is among the logins.
    fn holds(&self, username: &str) -> bool {
        self.logins.iter().any(|login| login.username == username)
    }
}

/// App access, read from its page's data and written through its form.
#[derive(Debug, Clone, Copy, Default)]
pub struct AppAccess;

impl AppAccess {
    /// Whether droidless writes `want` over `held`: every held login stays as it is, `--resend-logins`
    /// (`resend`) names no held login, and logins come only with restricted access. Anything else
    /// is the step's checklist, as no recorded control edits or removes a login.
    #[must_use]
    pub fn writes(&self, held: Option<&Access>, want: &Access, resend: bool) -> bool {
        let held_logins = held.map_or(&[][..], |held| held.logins.as_slice());
        let kept = held_logins.iter().all(|login| want.logins.contains(login));
        let resent = resend
            && held.is_some_and(|held| want.logins.iter().any(|login| held.holds(&login.username)));
        let open_with_logins = !want.restricted && !want.logins.is_empty();
        kept && !resent && !open_with_logins
    }

    /// The value to write for `declared`, with the password of each login the Console does not
    /// hold yet (by username), from `lookup` given the login's store entry or variable. A held
    /// login gets no password: droidless does not send it again.
    ///
    /// # Errors
    ///
    /// Fails as `lookup` does, and in the `config` stage when a new login has no password, before
    /// anything is written.
    pub fn resolve(
        &self,
        declared: &droidless_manifest::AppAccess,
        held: Option<&Access>,
        lookup: &mut dyn FnMut(&str) -> Result<Option<Secret>>,
    ) -> Result<Access> {
        let mut want = Access::declared(declared);
        for (login, from) in want.logins.iter_mut().zip(&declared.logins) {
            if held.is_some_and(|held| held.holds(&login.username)) {
                continue;
            }
            let entry = from.password_entry_name();
            let Some(password) = lookup(entry)? else {
                return Err(Error::new(
                    Stage::Config,
                    format!("the reviewer login {} has no password", login.name),
                )
                .with_fix(format!(
                    "droidless secrets import {entry}, or set it in the environment"
                )));
            };
            login.password = Some(password);
        }
        Ok(want)
    }

    /// Adds `login` through the form's overlay: Add shows once restricted is picked, and the
    /// overlay goes once applied.
    fn add(console: &mut dyn Console, login: &ReviewerLogin, password: &Secret) -> Result<()> {
        console.wait_for(&ADD)?;
        console.press(&ADD)?;
        console.wait_for(&NAME)?;
        console.fill(&NAME, &login.name)?;
        console.fill(&USERNAME, &login.username)?;
        console.fill_secret(&PASSWORD, password)?;
        if login.instructions.is_empty() {
            console.set_checked(&NO_INSTRUCTIONS, true)?;
        } else {
            console.fill(&INSTRUCTIONS, &login.instructions)?;
        }
        console.press(&APPLY)?;
        // The overlay closes some time after Apply; the next press would meet it as a dialog.
        console.wait_gone(&NAME)
    }
}

/// A login of the page data. Field 3, the password, is never read.
fn login(message: &Message) -> Result<ReviewerLogin> {
    let Some(username) = message.string(2)?.filter(|username| !username.is_empty()) else {
        return Err(Error::new(
            Stage::ConsoleShape,
            "a reviewer login of the Console's app access has no username",
        )
        .with_fix(CONSOLE_FIX));
    };
    Ok(ReviewerLogin {
        name: message.string(5)?.unwrap_or_default(),
        username,
        instructions: message.string(4)?.unwrap_or_default(),
        password: None,
    })
}

impl Operation for AppAccess {
    /// `None` while the app has not answered.
    type Value = Option<Access>;
    const ID: &'static str = "web:app-access";

    fn name(&self) -> &'static str {
        "app access"
    }

    fn page(&self, app: &str) -> String {
        app_page(app, PAGE)
    }

    fn read(&self, console: &mut dyn Console, app: &str) -> Result<Option<Access>> {
        let rpc = Rpc::startup_data(STARTUP, console.developer(), app);
        let data = Any::from_answer(&console.read(&rpc)?, STARTUP_TYPE)?;
        let Some(access) = data.message(1)? else {
            return Ok(None);
        };
        let restricted = match access.varint(1) {
            None | Some(0) => false,
            Some(1) => true,
            Some(other) => {
                return Err(Error::new(
                    Stage::ConsoleShape,
                    format!("the Console answered app access's restriction with {other}, which droidless has not seen"),
                )
                .with_fix(CONSOLE_FIX));
            }
        };
        let logins = access
            .messages(2)?
            .iter()
            .map(login)
            .collect::<Result<Vec<_>>>()?;
        Ok(Some(Access { restricted, logins }))
    }

    /// Picks restricted or not, adds each login that carries a password (a new one), and saves.
    fn write(&self, console: &mut dyn Console, app: &str, want: &Option<Access>) -> Result<()> {
        let Some(want) = want else {
            return Err(unwritable("unanswered app access"));
        };
        let new: Vec<(&ReviewerLogin, &Secret)> = want
            .logins
            .iter()
            .filter_map(|login| login.password.as_ref().map(|password| (login, password)))
            .collect();
        if !want.restricted && !new.is_empty() {
            return Err(by_hand(
                "droidless adds reviewer logins only when access is restricted; add them in the Play Console",
                &self.checklist(Some(console.developer())),
            ));
        }
        let radio = if want.restricted {
            RESTRICTED
        } else {
            UNRESTRICTED
        };
        console.open(&self.page(app))?;
        console.wait_for(&radio)?;
        console.set_checked(&radio, true)?;
        for (login, password) in new {
            Self::add(console, login, password)?;
        }
        console.press(&SAVE)
    }

    fn checklist(&self, developer: Option<&str>) -> WebStep {
        app_access_checklist(developer)
    }

    /// The controls the page shows on load; the overlay's show only once Add is pressed, and Add
    /// only while access is restricted.
    fn controls(&self) -> &'static [Control] {
        &[RESTRICTED, UNRESTRICTED, SAVE]
    }

    fn behind_a_press(&self) -> &'static [&'static str] {
        &["the add login button", "the login overlay's fields"]
    }
}

#[cfg(test)]
#[path = "app_access_test.rs"]
mod tests;
