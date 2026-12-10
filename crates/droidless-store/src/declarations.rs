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

/// Saying whether reviewers need a sign-in, and giving them the logins.
#[must_use]
pub fn app_access_checklist(developer: Option<&str>) -> WebStep {
    declaration(
        "Give the reviewers access",
        "Open App access, choose whether parts of the app are restricted, add, change or remove each reviewer login as play/app.yml lists it, with its password, and save",
        developer,
    )
}

/// Choosing the ages the app is for, and whether it could appeal to children.
#[must_use]
pub fn target_audience_checklist(developer: Option<&str>) -> WebStep {
    declaration(
        "Set the target audience",
        "Open Target audience and content, tick the age groups play/app.yml lists, answer whether the app could appeal to children, and press Next until it saves",
        developer,
    )
}

/// Exporting the data safety form as a CSV, for `store data-safety pull --from`: the Play API can
/// send the form but not read it.
#[must_use]
pub fn data_safety_checklist(developer: Option<&str>) -> WebStep {
    declaration(
        "Export the data safety form",
        "Open Data safety, export it as a CSV, then run droidless store data-safety pull --from <file>",
        developer,
    )
}

/// Answering every app-content declaration `play/app.yml` lists: what `--only declarations` hands
/// over without a session.
#[must_use]
pub fn declarations_checklist(developer: Option<&str>) -> WebStep {
    declaration(
        "Answer the app-content declarations",
        "Answer each declaration play/app.yml lists, as it lists it, and save each page",
        developer,
    )
}

/// Choosing the store category and tags.
#[must_use]
pub fn settings_checklist(developer: Option<&str>) -> WebStep {
    WebStep {
        title: "Set the category and tags".to_owned(),
        steps: vec![
            "Open the app, then Grow users, Store presence, Store settings".to_owned(),
            "Choose the category and the tags play/app.yml lists, and save".to_owned(),
        ],
        console: console_url(developer, ConsolePage::AppList),
        verify: None,
    }
}

/// Filling the IARC questionnaire and applying the rating it gives.
#[must_use]
pub fn content_rating_checklist(developer: Option<&str>) -> WebStep {
    declaration(
        "Fill the content-rating questionnaire",
        "Open Content rating, start a new questionnaire, give the email address and category of play/app.yml and the answers of play/content-rating.yml, accept the IARC terms, submit, and apply the rating",
        developer,
    )
}

/// Where a testing track's tabs are reached from.
fn track_menu(track: &str) -> String {
    format!("Open the app, then Test and release, Testing, and the track {track}")
}

/// A testing track's step: open the track, then `steps`.
fn track_step(title: String, track: &str, steps: &[&str], developer: Option<&str>) -> WebStep {
    let mut all = vec![track_menu(track)];
    all.extend(steps.iter().map(|step| (*step).to_owned()));
    WebStep {
        title,
        steps: all,
        console: console_url(developer, ConsolePage::AppList),
        verify: None,
    }
}

/// Seeing the developer's email lists of testers.
#[must_use]
pub fn email_lists_checklist(developer: Option<&str>) -> WebStep {
    WebStep {
        title: "See the email lists".to_owned(),
        steps: vec![
            "Open the app, then Test and release, Testing, Closed testing, and a track's Testers tab"
                .to_owned(),
            "Read the email lists in its table".to_owned(),
        ],
        console: console_url(developer, ConsolePage::AppList),
        verify: None,
    }
}

/// Creating the email list `name` of testers, from a closed track's Testers tab.
#[must_use]
pub fn email_list_checklist(developer: Option<&str>, name: &str) -> WebStep {
    WebStep {
        title: format!("Create the email list {name}"),
        steps: vec![
            "Open the app, then Test and release, Testing, Closed testing, and a track's Testers tab"
                .to_owned(),
            "Choose Create email list, enter its name and its addresses, and create it".to_owned(),
        ],
        console: console_url(developer, ConsolePage::AppList),
        verify: Some("droidless testers lists list shows the list".to_owned()),
    }
}

/// Changing the addresses of the email list `name`.
#[must_use]
pub fn email_list_update_checklist(developer: Option<&str>, name: &str) -> WebStep {
    WebStep {
        title: format!("Change the addresses of the email list {name}"),
        steps: vec![
            "Open the app, then Test and release, Testing, Closed testing, and a track's Testers tab"
                .to_owned(),
            format!("Open the email list {name}, add and remove the addresses, and save it"),
        ],
        console: console_url(developer, ConsolePage::AppList),
        verify: Some("droidless testers lists list shows the list's addresses".to_owned()),
    }
}

/// Ticking the email lists that test the track `track`.
#[must_use]
pub fn track_lists_checklist(developer: Option<&str>, track: &str) -> WebStep {
    track_step(
        format!("Set the email lists that test {track}"),
        track,
        &[
            "Open the Testers tab, tick the email lists that test it and untick the others, and save",
        ],
        developer,
    )
}

/// Choosing the countries of the track `track`.
#[must_use]
pub fn track_countries_checklist(developer: Option<&str>, track: &str) -> WebStep {
    track_step(
        format!("Set the countries of {track}"),
        track,
        &[
            "Open the Countries / regions tab and choose Edit countries / regions",
            "Tick the countries to add, untick those to remove, and save",
        ],
        developer,
    )
}

/// Making the track `track` take its countries from production.
#[must_use]
pub fn track_sync_checklist(developer: Option<&str>, track: &str) -> WebStep {
    track_step(
        format!("Sync the countries of {track} with production"),
        track,
        &["Open the Countries / regions tab, choose to use production's countries, and save"],
        developer,
    )
}

/// Seeing what waits in the app's Publishing overview to be sent for review.
#[must_use]
pub fn review_status_checklist(developer: Option<&str>) -> WebStep {
    WebStep {
        title: "See what waits for review".to_owned(),
        steps: vec![
            "Open the app, then Publishing overview".to_owned(),
            "Read the changes listed there as ready to send for review".to_owned(),
        ],
        console: console_url(developer, ConsolePage::AppList),
        verify: None,
    }
}

/// Sending the app's saved changes for review, from its Publishing overview.
#[must_use]
pub fn review_send_checklist(developer: Option<&str>) -> WebStep {
    WebStep {
        title: "Send the changes for review".to_owned(),
        steps: vec![
            "Open the app, then Publishing overview".to_owned(),
            "Choose Send changes for review, and confirm".to_owned(),
        ],
        console: console_url(developer, ConsolePage::AppList),
        verify: Some("droidless release review status shows nothing waiting".to_owned()),
    }
}

#[cfg(test)]
#[path = "declarations_test.rs"]
mod tests;
