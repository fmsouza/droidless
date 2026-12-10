//! What a Console step does: read through a call inside the page, open a page, fill its form,
//! press its controls and wait for its save.

use std::path::{Path, PathBuf};

use droidless_core::{Result, Secret};
use serde_json::Value;

use crate::{Control, Rpc};

/// The Play Console of one developer account, as the operations drive it.
pub trait Console {
    /// The developer account's ID.
    fn developer(&self) -> &str;
    /// Sends `rpc` from inside the Console page, and returns its JSON body.
    fn read(&mut self, rpc: &Rpc) -> Result<Value>;
    /// Opens the page at `path` below the developer's `/console/u/0/developers/{dev}/`, in
    /// English (`hl=en`).
    fn open(&mut self, path: &str) -> Result<()>;
    /// Puts `text` into the field.
    fn fill(&mut self, control: &Control, text: &str) -> Result<()>;
    /// Puts `text` into the field and presses Enter in it, as a field that takes one entry at a
    /// time (an address of an email list) is given each.
    ///
    /// # Errors
    ///
    /// Fails in the `web` stage (exit 25) naming the control when no selector matches; Enter is
    /// then not pressed.
    fn enter(&mut self, control: &Control, text: &str) -> Result<()>;
    /// Puts the secret into the field; it appears in no script, error or record.
    fn fill_secret(&mut self, control: &Control, text: &Secret) -> Result<()>;
    /// Reads the checkbox's state, and clicks it only if that differs from `on`.
    fn set_checked(&mut self, control: &Control, on: bool) -> Result<()>;
    /// As [`set_checked`](Self::set_checked), for the one checkbox of `control` whose
    /// `aria-label` is `label`: a row named by the user's own data, such as an email list's name,
    /// which is the same in every language. The label is quoted for CSS.
    ///
    /// # Errors
    ///
    /// Fails in the `web` stage (exit 25) naming the control and the label when no checkbox has
    /// it, and as `set_checked` does.
    fn set_checked_labelled(&mut self, control: &Control, label: &str, on: bool) -> Result<()>;
    /// Clicks the one element of `control` whose `aria-label` ends with `label_end`: an option of
    /// a picker named by the user's own data, such as an app's `{name}, {package}`, which is the
    /// same in every language. The text is quoted for CSS.
    ///
    /// # Errors
    ///
    /// Fails in the `web` stage (exit 25) naming the control and the text when no element has
    /// such a label, and as [`press`](Self::press) does on a dialog in the way.
    fn pick(&mut self, control: &Control, label_end: &str) -> Result<()>;
    /// Clicks the control.
    fn press(&mut self, control: &Control) -> Result<()>;
    /// The index of the control's first selector that matches a visible element, or `None` when
    /// none does.
    fn present(&mut self, control: &Control) -> Result<Option<usize>>;
    /// The text the control shows, as a person reads it (its rendered text, trimmed): a read-out
    /// such as the store settings' category. It selects the control by its selectors only.
    ///
    /// # Errors
    ///
    /// Fails in the `web` stage (exit 25) naming the control when no selector matches.
    fn text(&mut self, control: &Control) -> Result<String>;
    /// Waits for the control to show, as a form's controls do some time after its page loads,
    /// and returns the index of its first selector that matches.
    ///
    /// # Errors
    ///
    /// Fails in the `web` stage (exit 25) naming the control and the page when it has not shown
    /// by the end of the form wait.
    fn wait_for(&mut self, control: &Control) -> Result<usize>;
    /// Waits for the control to go, as an overlay's do some time after it is applied: the mirror
    /// of [`wait_for`](Self::wait_for).
    ///
    /// # Errors
    ///
    /// Fails in the `web` stage (exit 25) naming the control and the page when it still shows at
    /// the end of the form wait.
    fn wait_gone(&mut self, control: &Control) -> Result<()>;
    /// Waits for the page to confirm its save, and returns whether its saved notice showed
    /// within the wait. A notice that never shows is not an error: the read-back after the save
    /// decides whether it took.
    ///
    /// # Errors
    ///
    /// Fails in the `session` stage (exit 24) when the page lands on Google's sign-in, and in the
    /// `web` stage (exit 25) when a dialog droidless does not expect opens.
    fn wait_saved(&mut self) -> Result<bool>;
    /// Clicks the control, and returns the file it downloads into `dir`.
    fn download(&mut self, control: &Control, dir: &Path) -> Result<PathBuf>;
}
