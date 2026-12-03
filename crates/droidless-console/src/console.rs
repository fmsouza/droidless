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
    /// Puts the secret into the field; it appears in no script, error or record.
    fn fill_secret(&mut self, control: &Control, text: &Secret) -> Result<()>;
    /// Reads the checkbox's state, and clicks it only if that differs from `on`.
    fn set_checked(&mut self, control: &Control, on: bool) -> Result<()>;
    /// Clicks the control.
    fn press(&mut self, control: &Control) -> Result<()>;
    /// The index of the control's first selector that matches a visible element, or `None` when
    /// none does.
    fn present(&mut self, control: &Control) -> Result<Option<usize>>;
    /// Waits for the page to confirm its save.
    fn wait_saved(&mut self) -> Result<()>;
    /// Clicks the control, and returns the file it downloads into `dir`.
    fn download(&mut self, control: &Control, dir: &Path) -> Result<PathBuf>;
}
