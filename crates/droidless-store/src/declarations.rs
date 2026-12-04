//! The checklist step of each app-content declaration: what a person does in the Play Console
//! when droidless cannot, and what the Console operations hand over when a write is refused.

use crate::web::{ConsolePage, WebStep, console_url};

/// Where every declaration's page is reached from.
const APP_CONTENT: &str = "Open the app, then Policy and programs, App content";

/// A declaration's step: open App content, then `what`.
fn declaration(title: &str, what: &str, developer: Option<&str>) -> WebStep {
    WebStep {
        title: title.to_owned(),
        steps: vec![APP_CONTENT.to_owned(), what.to_owned()],
        console: console_url(developer, ConsolePage::AppList),
        verify: None,
    }
}

/// Setting the privacy policy's address.
#[must_use]
pub fn privacy_policy_checklist(developer: Option<&str>) -> WebStep {
    declaration(
        "Set the privacy policy",
        "Open Privacy policy, enter the policy's address and save",
        developer,
    )
}

/// Declaring whether the app contains ads.
#[must_use]
pub fn ads_checklist(developer: Option<&str>) -> WebStep {
    declaration(
        "Declare ads",
        "Open Ads, answer whether the app contains ads and save",
        developer,
    )
}

/// Declaring whether the app uses the advertising ID.
#[must_use]
pub fn advertising_id_checklist(developer: Option<&str>) -> WebStep {
    declaration(
        "Declare the advertising ID",
        "Open Advertising ID, answer whether the app uses it and save",
        developer,
    )
}

/// Declaring whether the app is a government app.
#[must_use]
pub fn government_apps_checklist(developer: Option<&str>) -> WebStep {
    declaration(
        "Declare a government app",
        "Open Government apps, answer whether the app is one and save",
        developer,
    )
}

/// Declaring the app's financial features.
#[must_use]
pub fn financial_features_checklist(developer: Option<&str>) -> WebStep {
    declaration(
        "Declare the financial features",
        "Open Financial features, tick each feature the app offers, or None, and save",
        developer,
    )
}

/// Declaring the app's health features.
#[must_use]
pub fn health_checklist(developer: Option<&str>) -> WebStep {
    declaration(
        "Declare the health features",
        "Open Health apps, tick each health feature the app offers, or that it is not a health app, and save",
        developer,
    )
}

/// Declaring whether the app is a news app.
#[must_use]
pub fn news_checklist(developer: Option<&str>) -> WebStep {
    declaration(
        "Declare a news app",
        "Open News apps, answer whether the app is one and save",
        developer,
    )
}

#[cfg(test)]
#[path = "declarations_test.rs"]
mod tests;
