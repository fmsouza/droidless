//! What every `[web]` operation is: a read of a value, a write of it through the Console's form,
//! and the checklist a person follows when droidless cannot.

use droidless_core::{Error, Result, Stage};
use droidless_store::{WebStep, WriteFailed};

use crate::{Console, Control};

/// One thing droidless reads and writes in the Play Console.
pub trait Operation {
    /// What the Console holds for the operation.
    type Value: PartialEq + std::fmt::Debug;

    /// The operation's identifier in `live-check`, `web:<op>`.
    const ID: &'static str;

    /// What messages call the operation.
    fn name(&self) -> &'static str;

    /// The page of the app's form, as `Console::open` takes it.
    fn page(&self, app: &str) -> String;

    /// Reads the value the Console holds for `app`.
    ///
    /// # Errors
    ///
    /// Fails as the Console's read does, and in the `web` stage (exit 25) on a shape it does not
    /// know.
    fn read(&self, console: &mut dyn Console, app: &str) -> Result<Self::Value>;

    /// Fills the form with `want` and saves it, without checking the outcome.
    ///
    /// # Errors
    ///
    /// Fails as the Console's steps do.
    fn write(&self, console: &mut dyn Console, app: &str, want: &Self::Value) -> Result<()>;

    /// `write`, telling whether the form had saved part of `want` when it failed: a form that
    /// saves as it goes (a stepper) overrides it. By default nothing is saved before `write`
    /// returns.
    ///
    /// # Errors
    ///
    /// As `write`.
    fn write_saving(
        &self,
        console: &mut dyn Console,
        app: &str,
        want: &Self::Value,
    ) -> std::result::Result<(), WriteFailed> {
        self.write(console, app, want).map_err(WriteFailed::from)
    }

    /// What a person does by hand instead: the step of the store's checklist for this operation.
    fn checklist(&self, developer: Option<&str>) -> WebStep;

    /// The controls the form is made of, which `probe` looks for.
    fn controls(&self) -> &'static [Control];

    /// What the form shows only after a press, which `probe` never presses and so cannot look
    /// for (a dialog's fields, a picker); named for `live-check` to say it did not probe them.
    fn behind_a_press(&self) -> &'static [&'static str] {
        &[]
    }
}

/// Writes `want`, waits for the save, reads it back and refuses when the Console shows another
/// value.
///
/// # Errors
///
/// Fails as the write and the read do, and in the `web` stage (exit 26) when the read-back
/// differs from `want`.
pub fn write_verified<O: Operation>(
    op: &O,
    console: &mut dyn Console,
    app: &str,
    want: &O::Value,
) -> Result<()> {
    write_and_verify(op, console, app, want).map_err(|failed| failed.error)
}

/// `write_verified`, telling whether the form was saved before it failed: once the write has
/// pressed Save, a failure of the wait or the read-back leaves a value that may have landed. A
/// saved notice that does not show within its wait is not a failure: the read-back decides.
///
/// # Errors
///
/// As `write_verified`.
pub fn write_and_verify<O: Operation>(
    op: &O,
    console: &mut dyn Console,
    app: &str,
    want: &O::Value,
) -> std::result::Result<(), WriteFailed> {
    op.write_saving(console, app, want)?;
    let after_save = |error| WriteFailed { error, saved: true };
    let _notice_shown = console.wait_saved().map_err(after_save)?;
    let got = op.read(console, app).map_err(after_save)?;
    if &got == want {
        return Ok(());
    }
    let fix = op.checklist(Some(console.developer())).instructions();
    let cause = format!("{}: sent {want:?}, the Console shows {got:?}", op.name());
    Err(after_save(
        Error::new(Stage::WebWrite, cause.replace(" — ", ": ")).with_fix(fix),
    ))
}

/// What `probe` found of one operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    pub id: &'static str,
    /// Whether the read answered in a shape droidless knows.
    pub read_ok: bool,
    /// The controls no selector of which matches.
    pub controls_missing: Vec<&'static str>,
    /// The controls found only by a later selector, with its index.
    pub fallbacks: Vec<(&'static str, usize)>,
    /// Why the read, the page or a control check failed.
    pub message: Option<String>,
}

/// Reads the operation, opens its page, waits for its first control to show and looks for each
/// of its controls. It presses and fills nothing, so it changes nothing in the Console.
pub fn probe<O: Operation>(op: &O, console: &mut dyn Console, app: &str) -> Probe {
    let mut found = Probe {
        id: O::ID,
        read_ok: true,
        controls_missing: Vec::new(),
        fallbacks: Vec::new(),
        message: None,
    };
    if let Err(error) = op.read(console, app) {
        found.read_ok = false;
        found.message = Some(error.to_string());
    }
    if let Err(error) = console.open(&op.page(app)) {
        found.message.get_or_insert_with(|| error.to_string());
        found.controls_missing = op.controls().iter().map(|control| control.name).collect();
        return found;
    }
    if let Some(first) = op.controls().first()
        && let Err(error) = console.wait_for(first)
    {
        found.message.get_or_insert_with(|| error.to_string());
    }
    for control in op.controls() {
        match console.present(control) {
            Ok(Some(0)) => {}
            Ok(Some(index)) => found.fallbacks.push((control.name, index)),
            Ok(None) => found.controls_missing.push(control.name),
            Err(error) => {
                found.controls_missing.push(control.name);
                found.message.get_or_insert_with(|| error.to_string());
            }
        }
    }
    found
}

#[cfg(test)]
#[path = "operation_test.rs"]
mod tests;
