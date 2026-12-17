//! The data safety form: exported as the CSV Play Console makes of it. The Play API can send the
//! form but not read it, so a pull takes the Console's own export.

use std::path::{Path, PathBuf};

use droidless_core::Result;

use super::app_page;
use crate::{Console, Control, Probe};

/// The page of the form, below the app's pages ("Forms").
const PAGE: &str = "app-content/data-privacy-security";

/// The control that downloads the form as a CSV ("Forms"). Seen, never pressed: if it opens a
/// dialog instead of downloading, the page console's refusal names that dialog (exit 25).
const EXPORT: Control = Control {
    name: "data safety export button",
    selectors: &[r#"[debug-id="button-export-csv"]"#],
};

/// Exports the data safety form of the app `app` (its Console ID) into `dir`, and returns the
/// downloaded file: opens the form's page, waits for its export control, presses it and waits for
/// the download.
///
/// # Errors
///
/// Fails in the `web` stage (exit 25) when the export control does not show, and as the page and
/// its download do.
pub fn export_data_safety(console: &mut dyn Console, app: &str, dir: &Path) -> Result<PathBuf> {
    console.open(&app_page(app, PAGE))?;
    console.wait_for(&EXPORT)?;
    console.download(&EXPORT, dir)
}

/// Looks for the export control on the form's page, as `live-check` does: opens the page, waits
/// for the control and checks where it is found. It presses and downloads nothing.
pub fn probe_data_safety_export(console: &mut dyn Console, app: &str) -> Probe {
    let mut found = Probe {
        id: "web:data-safety",
        read_ok: true,
        controls_missing: Vec::new(),
        fallbacks: Vec::new(),
        message: None,
    };
    if let Err(error) = console.open(&app_page(app, PAGE)) {
        found.message = Some(error.to_string());
        found.controls_missing.push(EXPORT.name);
        return found;
    }
    if let Err(error) = console.wait_for(&EXPORT) {
        found.message = Some(error.to_string());
    }
    match console.present(&EXPORT) {
        Ok(Some(0)) => {}
        Ok(Some(index)) => found.fallbacks.push((EXPORT.name, index)),
        Ok(None) => found.controls_missing.push(EXPORT.name),
        Err(error) => {
            found.controls_missing.push(EXPORT.name);
            found.message.get_or_insert_with(|| error.to_string());
        }
    }
    found
}

#[cfg(test)]
#[path = "data_safety_test.rs"]
mod tests;
