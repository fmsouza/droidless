//! The one call of the Play Developer Reporting API that M3 makes, `apps.search`: the apps the
//! account can see. Its discovery document is not pinned, so the call is written here by hand.

use droidless_core::Result;
use droidless_http::{Method, Paging, Request, Url};
use serde::Deserialize;

use crate::client::{Play, decode_value, named};

/// The OAuth scope of the Play Developer Reporting API.
const SCOPE: &str = "https://www.googleapis.com/auth/playdeveloperreporting";
/// `apps.search`, a page as large as Google allows.
const SEARCH: &str =
    "https://playdeveloperreporting.googleapis.com/v1beta1/apps:search?pageSize=1000";

/// An app the account can see, as `apps.search` names it.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportingApp {
    pub package_name: String,
    pub display_name: Option<String>,
}

/// One page of `apps.search`; a page without apps has no `apps` field.
#[derive(Debug, Deserialize)]
struct SearchPage {
    #[serde(default)]
    apps: Vec<ReportingApp>,
}

impl Play {
    /// Every app the account can see, from every page of `apps.search`.
    ///
    /// # Errors
    ///
    /// Fails in the `account` stage when Google answers other than 2xx, with a shape droidless
    /// does not know, or after `limit` pages.
    pub fn search_apps(&self, limit: usize) -> Result<Vec<ReportingApp>> {
        let first = Request::new(Method::Get, Url::parse(SEARCH)?);
        let named = named(&first);
        let mut apps = Vec::new();
        for page in self.pages(&first, limit, Paging::PageToken, &[SCOPE])? {
            let page: SearchPage = decode_value(&named, page)?;
            apps.extend(page.apps);
        }
        Ok(apps)
    }
}

#[cfg(test)]
#[path = "reporting_test.rs"]
mod tests;
