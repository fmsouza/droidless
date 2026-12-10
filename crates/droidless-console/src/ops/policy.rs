//! The policy declarations of App content that the Console asks as one questionnaire each:
//! advertising ID, government apps, financial features and health.
//!
//! The read is `policyDeclarations:startupData` for the declaration's type ("On the wire → Policy
//! declarations (read)"). Its answers carry option ids, while the forms name their choices by
//! `debug-id`; only the "no" and "none" answers are matched to both ("Policy choices and their
//! ids"), so those are the only answers droidless writes. Any other answer is the step's checklist.
//! The news declaration's type was never seen, so it has no operation.

use droidless_core::{Error, Result, Stage};
use droidless_store::WebStep;
use droidless_store::declarations::{
    advertising_id_checklist, financial_features_checklist, government_apps_checklist,
    health_checklist,
};
use serde_json::json;

use super::{SAVE, app_page, by_hand, names, unwritable};
use crate::rpc::CONSOLE_FIX;
use crate::{Any, Console, Control, Message, Operation, Rpc, app_ref};

/// The page-data read, and the type it answers.
const STARTUP: &str = "appContent/policyDeclarations";
pub(crate) const STARTUP_TYPE: &str =
    "play.console.apps.api.appcontent.PolicyDeclarationPagesStartupData";

/// The "No" radio of a yes-or-no declaration's form.
const NO: Control = Control {
    name: "No radio",
    selectors: &[r#"[debug-id="no-radio"]"#],
};
/// The stepper's Next, which checks the questions answered so far; on the last step it saves
/// ("Ruling (Task 11, stepper save)").
const NEXT: Control = Control {
    name: "Next button",
    selectors: &[r#"[debug-id="next-button"]"#],
};
/// The financial features' "None", option 130 in the read.
const NO_FINANCE: Control = Control {
    name: "no financial features checkbox",
    selectors: &[r#"[debug-id="POLICY_RESPONSE_CHOICE_ID_FINANCE_NONE"]"#],
};
/// The health form's "not a health app", option 330 in the read.
const NOT_HEALTH: Control = Control {
    name: "not a health app checkbox",
    selectors: &[r#"[debug-id="POLICY_RESPONSE_CHOICE_ID_NOT_HEALTH_APP"]"#],
};

/// A policy declaration droidless reads and, for its "no" or "none" answer, writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyId {
    /// Whether the app uses the advertising ID: `declarations.advertisingId`.
    AdvertisingId,
    /// Whether the app is a government app: `declarations.governmentApp`.
    GovernmentApps,
    /// `declarations.financialFeatures`.
    FinancialFeatures,
    /// `declarations.healthFeatures`.
    Health,
}

impl PolicyId {
    pub const ALL: [PolicyId; 4] = [
        Self::AdvertisingId,
        Self::GovernmentApps,
        Self::FinancialFeatures,
        Self::Health,
    ];

    /// The declaration's type in the policy read.
    pub(crate) fn kind(self) -> u64 {
        match self {
            Self::AdvertisingId => 6,
            Self::GovernmentApps => 10,
            Self::FinancialFeatures => 20,
            Self::Health => 26,
        }
    }

    /// The id of the question droidless reads.
    pub(crate) fn question(self) -> u64 {
        match self {
            Self::AdvertisingId => 66,
            Self::GovernmentApps => 78,
            Self::FinancialFeatures => 87,
            Self::Health => 185,
        }
    }

    /// For a feature declaration, the option id of its "none" answer and the form's control
    /// for it; `None` for a yes-or-no one.
    pub(crate) fn none(self) -> Option<(u64, Control)> {
        match self {
            Self::AdvertisingId | Self::GovernmentApps => None,
            Self::FinancialFeatures => Some((130, NO_FINANCE)),
            Self::Health => Some((330, NOT_HEALTH)),
        }
    }

    /// The form's page, below the app's pages.
    fn page(self) -> &'static str {
        match self {
            Self::AdvertisingId => "app-content/ad-id-declaration",
            Self::GovernmentApps => "app-content/government-apps",
            Self::FinancialFeatures => "app-content/finance",
            Self::Health => "app-content/health",
        }
    }
}

/// What the Console holds for a policy declaration, or what droidless wants it to hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyAnswer {
    /// The app has not answered the declaration.
    Unanswered,
    /// A yes-or-no declaration's answer.
    Answer(bool),
    /// A feature declaration's features, by the names `play/app.yml` uses; empty for none.
    Features(Vec<String>),
    /// Features set in the Console that droidless cannot name, by the read's option ids. No
    /// value of `play/app.yml` equals it.
    SetInConsole(Vec<u64>),
}

/// One policy declaration, read through the policy read and written through its form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    pub id: PolicyId,
}

impl Policy {
    /// Whether droidless writes `want`: the "no" answer of a yes-or-no declaration, or "none" of
    /// a feature declaration. Any other is the step's checklist.
    #[must_use]
    pub fn writes(&self, want: &PolicyAnswer) -> bool {
        match (self.id.none(), want) {
            (None, PolicyAnswer::Answer(false)) => true,
            (Some(_), PolicyAnswer::Features(features)) => features.is_empty(),
            _ => false,
        }
    }

    /// The answer to the declaration's question in `answer`, a recorded answer.
    fn parse(self, answer: &Message) -> Result<PolicyAnswer> {
        match self.id.none() {
            None => {
                let Some(value) = answer.message(9)? else {
                    return Err(self.shape("is not a yes-or-no answer"));
                };
                match value.varint(1) {
                    None | Some(0) => Ok(PolicyAnswer::Answer(false)),
                    Some(1) => Ok(PolicyAnswer::Answer(true)),
                    Some(other) => Err(self.shape(&format!("answers {other}"))),
                }
            }
            Some((none, _)) => {
                let Some(options) = answer.message(6)? else {
                    return Err(self.shape("is not a list of options"));
                };
                let ids = options.packed_varints(1)?;
                if ids == [none] {
                    Ok(PolicyAnswer::Features(Vec::new()))
                } else {
                    Ok(PolicyAnswer::SetInConsole(ids))
                }
            }
        }
    }

    /// A refusal of the recorded answer: it `what`.
    fn shape(self, what: &str) -> Error {
        Error::new(
            Stage::ConsoleShape,
            format!(
                "the Console's answer to {} (question {}) {what}",
                self.name(),
                self.id.question()
            ),
        )
        .with_fix(CONSOLE_FIX)
    }
}

/// The policy read of declaration `id` of `app`.
pub(crate) fn rpc(id: PolicyId, developer: &str, app: &str) -> Rpc {
    Rpc::startup_data_with(
        STARTUP,
        json!({"13": {"1": app_ref(developer, app), "2": id.kind()}}),
    )
}

impl Operation for Policy {
    type Value = PolicyAnswer;
    const ID: &'static str = "web:policy";

    fn name(&self) -> &'static str {
        match self.id {
            PolicyId::AdvertisingId => "the advertising ID declaration",
            PolicyId::GovernmentApps => "the government apps declaration",
            PolicyId::FinancialFeatures => "the financial features declaration",
            PolicyId::Health => "the health declaration",
        }
    }

    fn page(&self, app: &str) -> String {
        app_page(app, self.id.page())
    }

    /// The answer to the question is the declaration's own answer (field 1) or one of every
    /// answer the app has given (field 3); none is no answer yet.
    fn read(&self, console: &mut dyn Console, app: &str) -> Result<PolicyAnswer> {
        let rpc = rpc(self.id, console.developer(), app);
        let data = Any::from_answer(&console.read(&rpc)?, STARTUP_TYPE)?;
        let question = self.id.question();
        let answers = data.message(1)?.into_iter().chain(data.messages(3)?);
        for answer in answers {
            if answer.varint(1) == Some(question) {
                return self.parse(&answer);
            }
        }
        Ok(PolicyAnswer::Unanswered)
    }

    fn write(&self, console: &mut dyn Console, app: &str, want: &PolicyAnswer) -> Result<()> {
        let control = match (self.id.none(), want) {
            (None, PolicyAnswer::Answer(false)) => NO,
            (Some((_, none)), PolicyAnswer::Features(features)) if features.is_empty() => none,
            (None, PolicyAnswer::Answer(true)) => {
                return Err(by_hand(
                    &format!(
                        "droidless writes {} only as No; choose Yes in the Play Console",
                        self.name()
                    ),
                    &self.checklist(Some(console.developer())),
                ));
            }
            (Some(_), PolicyAnswer::Features(features)) => {
                return Err(by_hand(
                    &format!(
                        "droidless writes {} only as none; tick {} in the Play Console",
                        self.name(),
                        names(features.iter().map(String::as_str))
                    ),
                    &self.checklist(Some(console.developer())),
                ));
            }
            _ => return Err(unwritable(&format!("{} as {want:?}", self.name()))),
        };
        console.open(&self.page(app))?;
        console.wait_for(&control)?;
        console.set_checked(&control, true)?;
        // A stepper saves with Next on its last step, as target audience does; the others have
        // a Save button.
        let save = if self.id.none().is_some() { NEXT } else { SAVE };
        console.press(&save)
    }

    fn checklist(&self, developer: Option<&str>) -> WebStep {
        match self.id {
            PolicyId::AdvertisingId => advertising_id_checklist(developer),
            PolicyId::GovernmentApps => government_apps_checklist(developer),
            PolicyId::FinancialFeatures => financial_features_checklist(developer),
            PolicyId::Health => health_checklist(developer),
        }
    }

    fn controls(&self) -> &'static [Control] {
        match self.id {
            PolicyId::AdvertisingId | PolicyId::GovernmentApps => &[NO, SAVE],
            PolicyId::FinancialFeatures => &[NO_FINANCE, NEXT],
            PolicyId::Health => &[NOT_HEALTH, NEXT],
        }
    }
}

#[cfg(test)]
#[path = "policy_test.rs"]
mod tests;
