//! `droidless promo-codes`: a checklist until droidless has a Play Console session (D20).

use droidless_core::Result;
use droidless_store::{ConsolePage, WebStep, console_url};

use crate::context::Context;

/// `droidless promo-codes`: Play's API makes no promo codes, so this prints nothing and fails
/// with the Console's steps.
///
/// # Errors
///
/// Always: in the `web` stage with the checklist, or in the `config` stage when `droidless.yml`
/// cannot be read for the developer.
pub(crate) fn checklist(context: &mut Context<'_>) -> Result<()> {
    let step = WebStep {
        title: String::from("Create promo codes"),
        steps: vec![
            String::from("Open the app in Play Console, then Monetize with Play › Promo codes"),
            String::from("Create a promotion for a one-time product or a subscription"),
            String::from("Download the codes once Play has made them"),
        ],
        console: console_url(context.developer()?, ConsolePage::AppList),
        verify: None,
    };
    Err(step.refusal("the promo codes page"))
}

#[cfg(test)]
#[path = "promo_codes_test.rs"]
mod tests;
