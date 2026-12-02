//! The Play Developer Reporting API's `apps.search`, sent through its generated call: the apps
//! the account can see.

use droidless_core::Result;
use serde::Deserialize;

use crate::client::{Play, decode_value, named};
use crate::generated::reporting::apps::{SearchParams, search};

/// The largest page `apps.search` gives.
const PAGE_SIZE: i32 = 1000;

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
        let call = search(&SearchParams {
            page_size: Some(PAGE_SIZE),
            page_token: None,
        })?;
        let named = named(&call.request);
        let mut apps = Vec::new();
        for page in self.pages(&call, limit)? {
            let page: SearchPage = decode_value(&named, page)?;
            apps.extend(page.apps);
        }
        Ok(apps)
    }
}

#[cfg(test)]
#[path = "reporting_test.rs"]
mod tests;
