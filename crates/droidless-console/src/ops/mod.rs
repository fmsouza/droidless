//! The Console's operations: one module per form droidless fills.

use droidless_core::{Error, Stage};
use droidless_store::WebStep;

use crate::Control;

pub(crate) mod ads;
pub(crate) mod app_access;
pub(crate) mod content_rating;
pub(crate) mod countries;
pub(crate) mod create_app;
pub(crate) mod data_safety;
pub(crate) mod email_lists;
pub(crate) mod invite;
pub(crate) mod policy;
pub(crate) mod privacy_policy;
pub(crate) mod publishing;
pub(crate) mod settings;
pub(crate) mod target_audience;
pub(crate) mod track_testers;

/// Binary protobuf for the operations' tests: the page data a `:startupData` read answers.
#[cfg(test)]
pub(crate) use crate::answers as encode;

/// The Save button of an app page's publishing bar ("Forms").
pub(crate) const SAVE: Control = Control {
    name: "Save button",
    selectors: &[r#"[debug-id="main-button"]"#],
};

/// The app's page at `page`, as `Console::open` takes it.
pub(crate) fn app_page(app: &str, page: &str) -> String {
    format!("app/{app}/{page}")
}

/// The refusal of an answer droidless does not write, because no read-back could check it: a
/// person gives it in the Console, so the fix is the step's checklist (exit 24, as without a
/// session).
pub(crate) fn by_hand(cause: &str, step: &WebStep) -> Error {
    Error::new(Stage::WebSession, cause.replace(" — ", ": ")).with_fix(step.instructions())
}

/// The refusal of a value no `app.yml` gives the operation: a bug in its caller.
pub(crate) fn unwritable(what: &str) -> Error {
    Error::new(Stage::Run, format!("droidless cannot write {what}"))
        .with_fix("report this as a bug")
}

/// `a`, `a and b`, `a, b and c`.
pub(crate) fn names<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let names: Vec<&str> = names.collect();
    match names.split_last() {
        None => String::new(),
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}
