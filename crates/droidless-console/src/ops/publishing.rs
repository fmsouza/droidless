//! The Publishing overview: whether saved changes wait to be sent for review, read from its page
//! data. Sending them is a step by hand until the Send control and its confirm dialog are recorded.
//!
//! The page data was recorded only with nothing waiting ("Page data reads"): `1.1` managed
//! publishing (1 is off; another value is shown as on, never relied on), `12.1` not named, `18` an opaque token and `21` the last publish time.
//! Any other top-level field means something waits that droidless cannot name yet. Field 18 is
//! never read: only its number is looked at.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use droidless_core::{Error, Result, Stage};
use droidless_store::declarations::review_send_checklist;

use super::by_hand;
use crate::rpc::CONSOLE_FIX;
use crate::{Any, Console, Probe, Rpc};

/// The page-data read, and the type it answers ("On the wire → Page data reads").
const STARTUP: &str = "publishing";
pub(crate) const STARTUP_TYPE: &str =
    "play.console.apps.api.publishing.PublishingPageStartupDataResponse";

/// The top-level fields of the page data with nothing waiting.
const RECORDED: [u32; 4] = [1, 12, 18, 21];

/// Managed publishing's value when it is off, the one value seen.
const MANAGED_OFF: u64 = 1;

/// Managed publishing, as the page data gives it. It is only shown, never relied on: `send`
/// decides by the pending changes alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Managed {
    /// The value `1`, which the page showed as "Managed publishing off".
    Off,
    /// Any other value, kept as the Console gave it; not yet seen.
    On(u64),
}

/// Whether changes wait in the Publishing overview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pending {
    /// The page data holds only the fields it holds with nothing waiting.
    Nothing,
    /// It holds more: changes wait, which droidless cannot list yet.
    Unlisted,
}

/// The Publishing overview as droidless reads it. Whether a release is in review, and the last
/// rejection, are not in the page data droidless has seen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Publishing {
    /// Managed publishing; `None` when the page data does not give it.
    pub managed: Option<Managed>,
    /// When the app was last published; `None` when it never was.
    pub last_published: Option<SystemTime>,
    pub pending: Pending,
}

/// Reads the Publishing overview of the app `app` (its Console ID) from the page's data.
///
/// # Errors
///
/// Fails in the `web` stage (exit 25) when the answer is not the overview's page data, or holds a
/// publish time droidless cannot read; and as the read does.
pub fn read_publishing(console: &mut dyn Console, app: &str) -> Result<Publishing> {
    let rpc = Rpc::startup_data(STARTUP, console.developer(), app);
    let data = Any::from_answer(&console.read(&rpc)?, STARTUP_TYPE)?;
    let managed = match data.message(1)?.and_then(|managed| managed.varint(1)) {
        None | Some(0) => None,
        Some(MANAGED_OFF) => Some(Managed::Off),
        Some(other) => Some(Managed::On(other)),
    };
    let last_published = match data.message(21)? {
        Some(time) => Some(
            time.varint(1)
                .and_then(|seconds| UNIX_EPOCH.checked_add(Duration::from_secs(seconds)))
                .ok_or_else(|| {
                    Error::new(
                        Stage::ConsoleShape,
                        "the Console's last publish time is not a time droidless can read",
                    )
                    .with_fix(CONSOLE_FIX)
                })?,
        ),
        None => None,
    };
    let pending = if data.numbers().iter().all(|n| RECORDED.contains(n)) {
        Pending::Nothing
    } else {
        Pending::Unlisted
    };
    Ok(Publishing {
        managed,
        last_published,
        pending,
    })
}

/// Reads the Publishing overview as `live-check` does: its read only, since the overview has no
/// recorded control. It opens and presses nothing.
pub fn probe_publishing(console: &mut dyn Console, app: &str) -> Probe {
    let (read_ok, message) = match read_publishing(console, app) {
        Ok(_) => (true, None),
        Err(error) => (false, Some(error.to_string())),
    };
    Probe {
        id: "web:publishing",
        read_ok,
        controls_missing: Vec::new(),
        fallbacks: Vec::new(),
        message,
    }
}

/// Sends the app's waiting changes for review, from its Publishing overview. With nothing
/// waiting it does nothing and gives the overview. The Send control and its confirm dialog are
/// not recorded, so with changes waiting nothing is pressed and the step is refused with its
/// checklist.
///
/// # Errors
///
/// Fails in the `web` stage (exit 24) with the checklist when changes wait, and as
/// [`read_publishing`] does.
pub fn send_for_review(console: &mut dyn Console, app: &str) -> Result<Publishing> {
    let publishing = read_publishing(console, app)?;
    match publishing.pending {
        Pending::Nothing => Ok(publishing),
        Pending::Unlisted => Err(by_hand(
            "changes wait in the Publishing overview, and droidless cannot send them for review yet; nothing was pressed",
            &review_send_checklist(Some(console.developer())),
        )),
    }
}

#[cfg(test)]
#[path = "publishing_test.rs"]
mod tests;
