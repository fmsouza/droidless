//! The checklist of a step only a person can do in the Play Console.

use droidless_core::{Error, Stage};
use serde::Serialize;

/// The separator of an error's cause and fix, which a step's own text must not repeat.
const DASH: &str = " — ";

/// What a step of the Play Console is and how to check it afterwards (D21).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WebStep {
    pub title: String,
    /// What to do, in order; the menu path is in the text.
    pub steps: Vec<String>,
    /// Where to start.
    pub console: String,
    /// How droidless sees the step done afterwards; absent when it cannot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verify: Option<String>,
}

impl WebStep {
    /// The refusal of a step a Play Console session automates when none is held (D20): `what`, a
    /// singular noun phrase, needs the session, and the fix is this checklist. A ` — ` of the
    /// step's own text is written as `: `, so the error holds one.
    #[must_use]
    pub fn refusal(&self, what: &str) -> Error {
        Error::new(
            Stage::WebSession,
            format!(
                "{what} needs a Play Console session; sign in with droidless auth login, or do it by hand"
            )
            .replace(DASH, ": "),
        )
        .with_fix(self.instructions())
    }

    /// The refusal of a command whose step droidless does not take in the Play Console yet (D20):
    /// `what`, a singular noun phrase, is done by hand, and the fix is this checklist. A session
    /// would not help, so it names none.
    #[must_use]
    pub fn not_automated(&self, what: &str) -> Error {
        Error::new(
            Stage::WebSession,
            format!("droidless does not automate {what} in the Play Console yet; do it by hand")
                .replace(DASH, ": "),
        )
        .with_fix(self.instructions())
    }

    /// The step as one line for an error's fix: its title, its steps and where to start. A ` — `
    /// of the step's own text is written as `: `, so the error holds one.
    #[must_use]
    pub fn instructions(&self) -> String {
        format!(
            "{}: {}; start at {}",
            self.title,
            self.steps.join("; "),
            self.console
        )
        .replace(DASH, ": ")
    }
}

/// A page of the Play Console that is reached without the app's own id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsolePage {
    AppList,
    UsersAndPermissions,
}

const CONSOLE: &str = "https://play.google.com/console";

/// The address of `page` in the developer's Console; the Console itself without a developer id.
///
/// The app's own address needs an id the API does not give, so the menu path is in the steps.
#[must_use]
pub fn console_url(developer: Option<&str>, page: ConsolePage) -> String {
    let Some(developer) = developer.filter(|id| is_id(id)) else {
        return String::from(CONSOLE);
    };
    let page = match page {
        ConsolePage::AppList => "app-list",
        ConsolePage::UsersAndPermissions => "users-and-permissions",
    };
    format!("{CONSOLE}/u/0/developers/{developer}/{page}")
}

/// Whether `text` can sit in a URL path as it is.
fn is_id(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
#[path = "web_test.rs"]
mod tests;
