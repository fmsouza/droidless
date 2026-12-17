//! Whether the app contains ads: read from its page's data, written through its form.
//!
//! The page data's field 1 is the answer, an enum: `1` is no ads, the value the Portavia run's
//! write left ("On the wire → Known from the Portavia run"). No other value has been seen, so any
//! other is exit 25, and droidless writes only "no ads".

use droidless_core::{Error, Result, Stage};
use droidless_store::WebStep;
use droidless_store::declarations::ads_checklist;

use super::{SAVE, app_page, by_hand, unwritable};
use crate::rpc::CONSOLE_FIX;
use crate::{Any, Console, Control, Operation, Rpc};

/// The page of the form, below the app's pages.
const PAGE: &str = "app-content/ads-declaration";
/// The page-data read, and the type it answers ("On the wire → Page data reads").
const STARTUP: &str = "appContent/adsDeclaration";
pub(crate) const STARTUP_TYPE: &str =
    "play.console.apps.api.appcontent.AdsDeclarationPageStartupData";

/// The answer "no ads".
const NO_ADS: u64 = 1;

/// The second radio of the group, which the app read showed checked while the answer was `1`
/// ("Forms"); the radios carry no `debug-id` of their own.
const NO: Control = Control {
    name: "no ads radio",
    selectors: &[r#"[debug-id="contains-ads-radio-group"] material-radio:nth-of-type(2)"#],
};

/// Whether the app contains ads; `None` while it is not answered.
#[derive(Debug, Clone, Copy, Default)]
pub struct Ads;

impl Ads {
    /// Whether droidless writes `want`: only "no ads", the one answer whose read-back is known.
    #[must_use]
    pub fn writes(&self, want: &Option<bool>) -> bool {
        *want == Some(false)
    }
}

impl Operation for Ads {
    type Value = Option<bool>;
    const ID: &'static str = "web:ads";

    fn name(&self) -> &'static str {
        "the ads declaration"
    }

    fn page(&self, app: &str) -> String {
        app_page(app, PAGE)
    }

    /// No field 1 (protobuf leaves out a 0) is no answer yet.
    fn read(&self, console: &mut dyn Console, app: &str) -> Result<Option<bool>> {
        let rpc = Rpc::startup_data(STARTUP, console.developer(), app);
        let data = Any::from_answer(&console.read(&rpc)?, STARTUP_TYPE)?;
        match data.varint(1) {
            None | Some(0) => Ok(None),
            Some(NO_ADS) => Ok(Some(false)),
            Some(other) => Err(Error::new(
                Stage::ConsoleShape,
                format!("the Console answered the ads declaration with {other}, which droidless has not seen"),
            )
            .with_fix(CONSOLE_FIX)),
        }
    }

    fn write(&self, console: &mut dyn Console, app: &str, want: &Option<bool>) -> Result<()> {
        match want {
            Some(false) => {}
            Some(true) => {
                return Err(by_hand(
                    "droidless declares ads only as \"no ads\"; declare that the app contains ads in the Play Console",
                    &self.checklist(Some(console.developer())),
                ));
            }
            None => return Err(unwritable("an unanswered ads declaration")),
        }
        console.open(&self.page(app))?;
        console.wait_for(&NO)?;
        console.set_checked(&NO, true)?;
        console.press(&SAVE)
    }

    fn checklist(&self, developer: Option<&str>) -> WebStep {
        ads_checklist(developer)
    }

    fn controls(&self) -> &'static [Control] {
        &[NO, SAVE]
    }
}

#[cfg(test)]
#[path = "ads_test.rs"]
mod tests;
