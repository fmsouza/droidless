//! The privacy policy's address: read from its page's data, written through its form.

use droidless_core::Result;
use droidless_store::WebStep;
use droidless_store::declarations::privacy_policy_checklist;

use super::{SAVE, app_page, unwritable};
use crate::{Any, Console, Control, Operation, Rpc};

/// The page of the form, below the app's pages.
const PAGE: &str = "app-content/privacy-policy";
/// The page-data read, and the type it answers ("On the wire → Page data reads").
const STARTUP: &str = "appContent/privacyPolicy";
pub(crate) const STARTUP_TYPE: &str =
    "play.console.apps.api.appcontent.PrivacyPolicyPageStartupData";

const URL: Control = Control {
    name: "privacy policy field",
    selectors: &[r#"[debug-id="privacy-policy-url-input"]"#],
};

/// The privacy policy's address; `None` while the app has none.
#[derive(Debug, Clone, Copy, Default)]
pub struct PrivacyPolicy;

impl Operation for PrivacyPolicy {
    type Value = Option<String>;
    const ID: &'static str = "web:privacy-policy";

    fn name(&self) -> &'static str {
        "the privacy policy"
    }

    fn page(&self, app: &str) -> String {
        app_page(app, PAGE)
    }

    /// Field 1.1 of the page data is the address.
    fn read(&self, console: &mut dyn Console, app: &str) -> Result<Option<String>> {
        let rpc = Rpc::startup_data(STARTUP, console.developer(), app);
        let data = Any::from_answer(&console.read(&rpc)?, STARTUP_TYPE)?;
        let url = match data.message(1)? {
            Some(policy) => policy.string(1)?,
            None => None,
        };
        Ok(url.filter(|url| !url.is_empty()))
    }

    fn write(&self, console: &mut dyn Console, app: &str, want: &Option<String>) -> Result<()> {
        let Some(url) = want else {
            return Err(unwritable("an empty privacy policy"));
        };
        console.open(&self.page(app))?;
        console.wait_for(&URL)?;
        console.fill(&URL, url)?;
        console.press(&SAVE)
    }

    fn checklist(&self, developer: Option<&str>) -> WebStep {
        privacy_policy_checklist(developer)
    }

    fn controls(&self) -> &'static [Control] {
        &[URL, SAVE]
    }
}

#[cfg(test)]
#[path = "privacy_policy_test.rs"]
mod tests;
