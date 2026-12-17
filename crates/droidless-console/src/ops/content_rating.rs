//! The content rating: the IARC questionnaire's answers, and the ratings they give.
//!
//! The Console gives no read of a filled questionnaire (the research document's "Settled", item
//! 6), only the ratings of the submitted one: `contentRating/filledQuestionnaireOverviews`
//! answers each authority's rating and descriptors. So this operation reads the resulting rating.
//!
//! The questionnaire's form opens only through "start new questionnaire" and its controls are not
//! recorded, so droidless does not write it ([`ContentRating::writes`] is false): it stays the
//! step's checklist. What a write needs first is here already: the IARC terms are accepted only
//! with `--accept iarc-terms` for an app's first rating, and answers given for another version of
//! the questionnaire are refused.

use std::collections::BTreeMap;

use droidless_core::{Error, Result, Stage};
use droidless_manifest::{CONTENT_RATING, ContentRatingFile};
use droidless_store::WebStep;
use droidless_store::declarations::content_rating_checklist;
use serde_json::Value;

use super::{app_page, by_hand};
use crate::rpc::CONSOLE_FIX;
use crate::{Console, Control, Host, Operation, Rpc};

/// The overview page, below the app's pages.
const PAGE: &str = "app-content/content-rating-overview";

/// The overview's button that starts a questionnaire, the only way into the form.
const START: Control = Control {
    name: "start new questionnaire button",
    selectors: &[r#"[debug-id="start-new-questionnaire-button"]"#],
};

/// The rating the submitted questionnaire gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rating {
    /// The contact address the questionnaire gave.
    pub email: Option<String>,
    /// Each authority's rating, by authority, then region.
    pub ratings: Vec<AuthorityRating>,
}

/// One rating authority's rating of the app.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct AuthorityRating {
    /// The Console's number for the authority.
    pub authority: u64,
    pub region: Option<String>,
    /// The rating, as the Console words it (`PEGI 3`).
    pub rating: String,
    /// The content descriptors, sorted.
    pub descriptors: Vec<String>,
}

/// The content rating, read as the rating it gave; the questionnaire is filled by hand.
#[derive(Debug, Clone, Copy, Default)]
pub struct ContentRating {
    /// Whether `--accept iarc-terms` was given.
    pub iarc_terms: bool,
}

impl ContentRating {
    /// Whether droidless fills the questionnaire: not until its form's controls are recorded.
    #[must_use]
    pub fn writes(&self) -> bool {
        false
    }

    /// The answers of `file` for the Console's questionnaire `version`.
    ///
    /// # Errors
    ///
    /// Fails in the `web` stage (exit 25), naming both versions, when the file answers another
    /// version of the questionnaire.
    pub fn answers_for<'f>(
        &self,
        file: &'f ContentRatingFile,
        version: &str,
    ) -> Result<&'f BTreeMap<u32, Vec<u32>>> {
        if file.questionnaire == version {
            return Ok(&file.answers);
        }
        Err(Error::new(
            Stage::ConsoleShape,
            format!(
                "the Console's content-rating questionnaire is version {version}, and play/{CONTENT_RATING} answers version {}",
                file.questionnaire
            ),
        )
        .with_fix(format!(
            "answer questionnaire {version} in play/{CONTENT_RATING}, and set questionnaire: \"{version}\""
        )))
    }

    /// The refusal of a first rating without the IARC terms accepted.
    fn terms_not_accepted() -> Error {
        Error::new(
            Stage::Usage,
            "the app's first content rating needs the IARC terms of use accepted",
        )
        .with_fix(
            "read the IARC terms in the Play Console's content-rating questionnaire, then pass --accept iarc-terms if you accept them",
        )
    }
}

fn shape(cause: &str) -> Error {
    Error::new(Stage::ConsoleShape, cause).with_fix(CONSOLE_FIX)
}

/// One authority's rating: `1` the authority, `4` the rating, `6` the region, `7` the
/// descriptors.
fn authority_rating(value: &Value) -> Result<AuthorityRating> {
    let authority = match value.get("1") {
        Some(Value::Number(number)) => number.as_u64(),
        Some(Value::String(text)) => text.parse().ok(),
        _ => None,
    };
    let rating = value.get("4").and_then(Value::as_str);
    let (Some(authority), Some(rating)) = (authority, rating) else {
        return Err(shape(
            "a rating of the Console's content rating lacks its authority or its rating",
        ));
    };
    let mut descriptors = match value.get("7") {
        None => Vec::new(),
        Some(Value::Array(list)) => list
            .iter()
            .map(|item| item.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| shape("a content-rating descriptor is not text"))?,
        Some(_) => return Err(shape("the content-rating descriptors are not a list")),
    };
    descriptors.sort();
    Ok(AuthorityRating {
        authority,
        region: value.get("6").and_then(Value::as_str).map(str::to_owned),
        rating: rating.to_owned(),
        descriptors,
    })
}

impl Operation for ContentRating {
    /// `None` while no questionnaire has been submitted.
    type Value = Option<Rating>;
    const ID: &'static str = "web:content-rating";

    fn name(&self) -> &'static str {
        "the content rating"
    }

    fn page(&self, app: &str) -> String {
        app_page(app, PAGE)
    }

    /// The first submitted questionnaire's ratings; an answer without the list (protobuf-JSON
    /// leaves out an empty one) is no rating yet.
    fn read(&self, console: &mut dyn Console, app: &str) -> Result<Option<Rating>> {
        let rpc = Rpc {
            host: Host::Apps,
            method: "GET",
            path: format!(
                "v1/developers/{}/apps/{app}/contentRating/filledQuestionnaireOverviews?filter=submitted",
                console.developer()
            ),
            body: None,
        };
        let answer = console.read(&rpc)?;
        let Some(answer) = answer.as_object() else {
            return Err(shape("the content-rating answer is not an object"));
        };
        let submitted = match answer.get("1") {
            None => return Ok(None),
            Some(Value::Array(list)) => list,
            Some(_) => return Err(shape("the submitted questionnaires are not a list")),
        };
        let Some(latest) = submitted.first() else {
            return Ok(None);
        };
        let mut ratings = match latest.get("10") {
            None => Vec::new(),
            Some(Value::Array(list)) => list
                .iter()
                .map(authority_rating)
                .collect::<Result<Vec<_>>>()?,
            Some(_) => return Err(shape("the content ratings are not a list")),
        };
        ratings.sort();
        Ok(Some(Rating {
            email: latest.get("2").and_then(Value::as_str).map(str::to_owned),
            ratings,
        }))
    }

    /// Refuses a first rating without the IARC terms accepted (usage), and otherwise hands over
    /// the checklist: the questionnaire's form is not recorded.
    fn write(&self, console: &mut dyn Console, app: &str, _want: &Option<Rating>) -> Result<()> {
        if !self.iarc_terms && self.read(console, app)?.is_none() {
            return Err(Self::terms_not_accepted());
        }
        Err(by_hand(
            "droidless does not fill the content-rating questionnaire yet; fill it in the Play Console",
            &self.checklist(Some(console.developer())),
        ))
    }

    fn checklist(&self, developer: Option<&str>) -> WebStep {
        content_rating_checklist(developer)
    }

    fn controls(&self) -> &'static [Control] {
        &[START]
    }
}

#[cfg(test)]
#[path = "content_rating_test.rs"]
mod tests;
