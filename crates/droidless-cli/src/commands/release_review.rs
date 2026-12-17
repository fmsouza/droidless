//! `droidless release review …`: the changes waiting in Play Console's Publishing overview, read
//! through the session, and sending them for review. The overview's page data was recorded only
//! with nothing waiting, so droidless says that changes wait without listing them, and sending
//! them is a step by hand in M6: `send` presses nothing.

use droidless_console::{
    Console, Managed, Pending, Publishing, app_id, read_publishing, send_for_review,
};
use droidless_core::{Error, Result, rfc3339};
use droidless_store::WebStep;
use droidless_store::declarations::{review_send_checklist, review_status_checklist};
use serde_json::{Value, json};

use crate::cli::ReleaseReviewSendArgs;
use crate::context::Context;

/// What `status` says when changes wait that droidless cannot list.
const UNLISTED: &str =
    "Changes are waiting in the Publishing overview; droidless cannot list them yet.";
/// What both commands say when nothing waits.
const NOTHING: &str = "Nothing waits to be sent for review.";

/// The app's package and the Console, opened through the session; `step` is the refusal's
/// checklist when no session is held.
fn open(context: &mut Context<'_>, step: &WebStep) -> Result<(String, Box<dyn Console>)> {
    let package = context.require_app()?.to_owned();
    let console = context.console(step)?;
    Ok((package, console))
}

/// The pending changes as `--json` gives them: `[]` when nothing waits, `null` when changes wait
/// that droidless cannot list.
fn pending_json(pending: Pending) -> Value {
    match pending {
        Pending::Nothing => json!([]),
        Pending::Unlisted => Value::Null,
    }
}

/// `droidless release review status`: whether managed publishing is on, when the app was last
/// published, and whether changes wait to be sent for review. Nothing is opened or pressed.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or developer, in the `web` stage without a
/// session (with the checklist), and as the reads do.
pub(crate) fn status(context: &mut Context<'_>) -> Result<()> {
    let step = review_status_checklist(context.developer()?);
    let (package, mut console) = open(context, &step)?;
    let app = app_id(&mut *console, &package)?;
    let Publishing {
        managed,
        last_published,
        pending,
    } = read_publishing(&mut *console, &app)?;
    let managed_line = match managed {
        Some(Managed::On(value)) => format!("on ({value})"),
        Some(Managed::Off) => "off".to_owned(),
        None => "not shown".to_owned(),
    };
    let published = last_published.map(rfc3339);
    let human = format!(
        "Managed publishing: {managed_line}\nLast published: {}\n{}",
        published.as_deref().unwrap_or("never"),
        match pending {
            Pending::Nothing => NOTHING,
            Pending::Unlisted => UNLISTED,
        }
    );
    context.ui.result(
        &human,
        &json!({
            "packageName": package,
            "managedPublishing": managed.map(|managed| matches!(managed, Managed::On(_))),
            "lastPublished": published,
            "pending": pending_json(pending),
            "inReview": null,
            "lastRejection": null,
        }),
    )
}

/// `droidless release review send`: sends the waiting changes for review. With nothing waiting it
/// says so and exits 0. With changes waiting it presses nothing and is refused with the checklist,
/// with or without `--dry-run`: the Send control is not recorded yet.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or developer; in the `web` stage without a
/// session, or with changes waiting (exit 24, with the checklist); and as the reads do.
pub(crate) fn send(context: &mut Context<'_>, args: &ReleaseReviewSendArgs) -> Result<()> {
    let publishing = send_waiting(context)?;
    let package = context.require_app()?.to_owned();
    context.ui.result(
        NOTHING,
        &json!({
            "packageName": package,
            "sent": false,
            "pending": pending_json(publishing.pending),
            "dryRun": args.dry.dry_run,
        }),
    )
}

/// What `release submit` ends with when its release waits to be sent for review (`waits`, the
/// store's `web` refusal) and a session is held: `review send` runs, and its refusal (changes
/// waiting, exit 24 with its checklist) or failure is the command's. When the overview shows
/// nothing waiting, the release's own refusal `waits` stands.
pub(crate) fn send_for_submit(context: &mut Context<'_>, waits: Error) -> Error {
    match send_waiting(context) {
        Ok(_) => waits,
        Err(error) => error,
    }
}

/// `review send` without its output: the overview, when nothing waits.
fn send_waiting(context: &mut Context<'_>) -> Result<Publishing> {
    let step = review_send_checklist(context.developer()?);
    let (package, mut console) = open(context, &step)?;
    let app = app_id(&mut *console, &package)?;
    send_for_review(&mut *console, &app)
}

#[cfg(test)]
#[path = "release_review_test.rs"]
mod tests;
