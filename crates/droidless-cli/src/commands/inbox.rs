//! `droidless inbox list|show`: checklists until droidless has a Play Console session (D20).

use droidless_core::{Result, quoted};
use droidless_store::{ConsolePage, WebStep, console_url};

use crate::cli::InboxMessage;
use crate::context::Context;

/// What every refusal of `inbox` names.
const WHAT: &str = "the Console inbox";
/// Where both checklists start.
const INBOX: &str = "Open Play Console, then its Inbox";
/// How much of a typed message ID the checklist shows.
const MAX_SHOWN: usize = 60;

/// `droidless inbox list`: where Play Console lists its messages.
///
/// # Errors
///
/// Always: in the `web` stage with the checklist, or in the `config` stage when `droidless.yml`
/// cannot be read for the developer.
pub(crate) fn list(context: &mut Context<'_>) -> Result<()> {
    let step = WebStep {
        title: String::from("Read the Console inbox"),
        steps: vec![String::from(INBOX)],
        console: console_url(context.developer()?, ConsolePage::AppList),
        verify: None,
    };
    Err(step.refusal(WHAT))
}

/// `droidless inbox show <id>`: where Play Console shows one message.
///
/// # Errors
///
/// Always, as [`list`] does.
pub(crate) fn show(context: &mut Context<'_>, args: &InboxMessage) -> Result<()> {
    let step = WebStep {
        title: String::from("Read a message of the Console inbox"),
        steps: vec![
            String::from(INBOX),
            format!("Open the message {}", quoted(&args.id, MAX_SHOWN)),
        ],
        console: console_url(context.developer()?, ConsolePage::AppList),
        verify: None,
    };
    Err(step.refusal(WHAT))
}

#[cfg(test)]
#[path = "inbox_test.rs"]
mod tests;
