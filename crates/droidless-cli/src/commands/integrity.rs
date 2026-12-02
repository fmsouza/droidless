//! `droidless integrity show|link`: checklists until droidless has a Play Console session (D20).

use droidless_core::Result;
use droidless_store::{ConsolePage, WebStep, console_url};

use crate::context::Context;

/// What every refusal of `integrity` names.
const WHAT: &str = "Play Integrity";
/// Where both checklists start.
const PAGE: &str = "Open the app in Play Console, then Release › App integrity";

/// `droidless integrity show`: where Play Console shows the Play Integrity settings.
///
/// # Errors
///
/// Always: in the `web` stage with the checklist, or in the `config` stage when `droidless.yml`
/// cannot be read for the developer.
pub(crate) fn show(context: &mut Context<'_>) -> Result<()> {
    let step = WebStep {
        title: String::from("See the Play Integrity settings"),
        steps: vec![
            String::from(PAGE),
            String::from(
                "Under Play Integrity API, see the linked Cloud project and choose Settings",
            ),
        ],
        console: console_url(context.developer()?, ConsolePage::AppList),
        verify: None,
    };
    Err(step.refusal(WHAT))
}

/// `droidless integrity link`: how to link a Google Cloud project to Play Integrity.
///
/// # Errors
///
/// Always, as [`show`] does.
pub(crate) fn link(context: &mut Context<'_>) -> Result<()> {
    let step = WebStep {
        title: String::from("Link a Cloud project to Play Integrity"),
        steps: vec![
            String::from(PAGE),
            String::from("Under Play Integrity API, choose Link a Cloud project"),
            String::from(
                "Choose the Google Cloud project the app calls the Play Integrity API from",
            ),
        ],
        console: console_url(context.developer()?, ConsolePage::AppList),
        verify: None,
    };
    Err(step.refusal(WHAT))
}

#[cfg(test)]
#[path = "integrity_test.rs"]
mod tests;
