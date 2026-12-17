//! `declarations:` in `play/app.yml`: the app-content answers only the Play Console holds.
//!
//! The names are droidless's own; their mapping to the Console's fields and policy ids lives in
//! `droidless-console`, never in a user's file.

use serde::{Deserialize, Serialize};

use crate::content_rating::CONTENT_RATING;

/// The store entry or variable a reviewer login's password is in when the login names none.
pub const DEMO_PASSWORD_ENTRY: &str = "DROIDLESS_DEMO_PASSWORD";

/// The financial features `financialFeatures` may name, in the form's order: each choice's
/// `debug-id` without `POLICY_RESPONSE_CHOICE_ID_FINANCE_`, in lower case (the research
/// document's "Forms → Policy choices"). The form's None is not a name: `[]` is none.
pub const FINANCIAL_FEATURES: &[&str] = &[
    "personal_loan_direct_lender",
    "loan_facilitator",
    "payday_loans",
    "banking",
    "line_of_credit",
    "earned_waged_advances",
    "microfinance_banks",
    "mobile_payments",
    "money_transfer",
    "rewards",
    "buy_now_pay_later",
    "crypto_wallet",
    "crypto_exchange",
    "nft_trading",
    "stock_trading",
    "crowdfunding",
    "prediction_markets",
    "credit_report",
    "advice",
    "insurance",
    "other",
];

/// The health features `healthFeatures` may name, in the form's order: each choice's `debug-id`
/// without `POLICY_RESPONSE_CHOICE_ID_`, then without a leading `HEALTH_`, in lower case. The
/// form's "not a health app" is not a name: `[]` is none.
pub const HEALTH_FEATURES: &[&str] = &[
    "activity_tracking",
    "nutrition_weight_management",
    "cycle_tracking",
    "sleep_tracking",
    "stress_management",
    "diseases_conditions_management",
    "clinical_decision_support",
    "disease_prevention_public_health",
    "first_aid_emergency",
    "healthcare_services_management",
    "medical_device",
    "mental_health",
    "medical_reference_education",
    "medication_management",
    "physical_therapy_rehabilitation",
    "reproductive_health",
    "research",
    "other",
];

/// The app-content declarations. A key left out is not managed by droidless.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Declarations {
    /// The privacy policy's address.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub privacy_policy: Option<String>,
    /// Whether the app contains ads.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ads: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_access: Option<AppAccess>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_audience: Option<TargetAudience>,
    /// Whether the app uses the advertising ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub advertising_id: Option<bool>,
    /// Whether the app is a government app.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub government_app: Option<bool>,
    /// The financial features, by the names of [`FINANCIAL_FEATURES`]; empty for none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub financial_features: Option<Vec<String>>,
    /// The health features, by the names of [`HEALTH_FEATURES`]; empty for none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health_features: Option<Vec<String>>,
    /// Whether the app is a news app.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub news: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_rating: Option<ContentRating>,
}

/// Whether the app needs a sign-in to review, and the logins the reviewers use.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AppAccess {
    pub restricted: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub logins: Vec<Login>,
}

/// A reviewer's login. The file names where its password is, never the password.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Login {
    pub name: String,
    pub username: String,
    /// The store entry or variable that holds the password; [`DEMO_PASSWORD_ENTRY`] when absent.
    #[serde(rename = "passwordSecret", skip_serializing_if = "Option::is_none")]
    pub password_entry: Option<String>,
    pub instructions: String,
}

impl Login {
    /// The store entry or variable that holds the password.
    #[must_use]
    pub fn password_entry_name(&self) -> &str {
        self.password_entry
            .as_deref()
            .unwrap_or(DEMO_PASSWORD_ENTRY)
    }
}

/// The ages the app is for, and whether it could appeal to children.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TargetAudience {
    pub ages: Vec<AgeGroup>,
    pub appeals_to_children: bool,
}

/// An age band of the target-audience form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum AgeGroup {
    #[serde(rename = "5-")]
    FiveAndUnder,
    #[serde(rename = "6-8")]
    SixToEight,
    #[serde(rename = "9-12")]
    NineToTwelve,
    #[serde(rename = "13-15")]
    ThirteenToFifteen,
    #[serde(rename = "16-17")]
    SixteenToSeventeen,
    #[serde(rename = "18+")]
    EighteenPlus,
}

impl AgeGroup {
    /// Every band, youngest first, as the form lists them.
    pub const ALL: [AgeGroup; 6] = [
        Self::FiveAndUnder,
        Self::SixToEight,
        Self::NineToTwelve,
        Self::ThirteenToFifteen,
        Self::SixteenToSeventeen,
        Self::EighteenPlus,
    ];
}

/// The content-rating questionnaire: the contact address, the IARC category, and the file (in
/// `play/`) that holds the answers, which is always `content-rating.yml`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ContentRating {
    pub email: String,
    pub category: String,
    pub answers: String,
}

impl Declarations {
    /// What is wrong with the declarations, one message each.
    #[must_use]
    pub fn validate(&self) -> Vec<String> {
        let lists = [
            (
                "financialFeatures",
                &self.financial_features,
                FINANCIAL_FEATURES,
            ),
            ("healthFeatures", &self.health_features, HEALTH_FEATURES),
        ];
        let mut problems = Vec::new();
        for (key, names, allowed) in lists {
            for name in names.iter().flatten() {
                if !allowed.contains(&name.as_str()) {
                    problems.push(format!(
                        "declarations.{key} names {name}, which is not a choice droidless knows; write [] for none, or name {}",
                        allowed.join(", ")
                    ));
                }
            }
        }
        if let Some(rating) = &self.content_rating
            && rating.answers != CONTENT_RATING
        {
            problems.push(format!(
                "declarations.contentRating.answers names {}; droidless reads the answers only from play/{CONTENT_RATING}, so write answers: {CONTENT_RATING}",
                rating.answers
            ));
        }
        problems
    }
}

#[cfg(test)]
#[path = "declarations_test.rs"]
mod tests;
