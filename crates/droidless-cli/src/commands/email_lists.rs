//! `droidless testers lists …`: the developer's email lists of testers, through the Play Console
//! session. Listing reads them; creating fills the create-list dialog of a track's Testers tab and
//! reads the list back; changing a list's addresses is a step by hand in M6.

use droidless_console::{CreateEmailList, app_id, console_track, email_lists, write_verified};
use droidless_core::{Error, Result, Stage, quoted};
use droidless_play::call::segment;
use droidless_store::declarations::{
    email_list_checklist, email_list_update_checklist, email_lists_checklist,
};
use serde_json::json;

use super::{address, checklist_lines};
use crate::cli::{ListsCreate, ListsUpdate};
use crate::context::Context;

/// How much of a typed address or name an error shows.
const MAX_SHOWN: usize = 60;

/// `address` or `addresses` for `count`.
fn addresses_noun(count: usize) -> &'static str {
    if count == 1 { "address" } else { "addresses" }
}

/// The addresses typed, each checked to be an email address, before anything opens.
///
/// # Errors
///
/// Fails in the `usage` stage naming the first that is not one.
pub(super) fn emails(typed: &[String]) -> Result<Vec<String>> {
    typed
        .iter()
        .map(|text| {
            address(text, || {
                Error::new(
                    Stage::Usage,
                    format!("\"{}\" is not an email address", quoted(text, MAX_SHOWN)),
                )
                .with_fix("give each tester as an email address, such as tester@example.com")
            })
            .map(str::to_owned)
        })
        .collect()
}

/// A list's name as typed, refused when it is blank.
///
/// # Errors
///
/// Fails in the `usage` stage when the name is empty or only spaces.
pub(super) fn list_name(typed: &str) -> Result<&str> {
    if typed.trim().is_empty() {
        return Err(Error::new(Stage::Usage, "an email list's name is empty")
            .with_fix("give the list's name as Play Console shows it"));
    }
    Ok(typed)
}

/// `droidless testers lists list`: every email list of the developer, with its addresses.
///
/// # Errors
///
/// Fails in the `web` stage without a session (with the checklist), and as the read does.
pub(crate) fn list(context: &mut Context<'_>) -> Result<()> {
    let step = email_lists_checklist(context.developer()?);
    let mut console = context.console(&step)?;
    let developer = console.developer().to_owned();
    let lists = email_lists(&mut *console)?;
    let human = if lists.is_empty() {
        "No email lists.".to_owned()
    } else {
        lists
            .iter()
            .map(|list| {
                let count = usize::try_from(list.count).unwrap_or(usize::MAX);
                let made = if list.google_made {
                    "  (made by Google)"
                } else {
                    ""
                };
                format!("{}  {count} {}{made}", list.name, addresses_noun(count))
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let document: Vec<_> = lists
        .iter()
        .map(|list| {
            json!({
                "id": list.id,
                "name": list.name,
                "count": list.count,
                "addresses": list.addresses,
                "googleMade": list.google_made,
            })
        })
        .collect();
    context
        .ui
        .result(&human, &json!({"developer": developer, "lists": document}))
}

/// `droidless testers lists create`: a new list, made in the create-list dialog of `--track`'s
/// Testers tab and read back. The addresses are checked before anything opens; the name, the app
/// and the track are read before the form, which `--dry-run` does not open.
///
/// # Errors
///
/// Fails in the `usage` stage with an address that is not one, a blank name, no `--app` or a
/// track the app does not have; in the `account` stage when a list has the name already; in the
/// `web` stage without a session, on a dialog droidless does not expect (exit 25) or when the
/// list does not read back (exit 26).
pub(crate) fn create(context: &mut Context<'_>, args: &ListsCreate) -> Result<()> {
    let name = list_name(&args.name)?.to_owned();
    let typed = emails(&args.addresses)?;
    segment("track", &args.track)?;
    let package = context.require_app()?.to_owned();
    let dry_run = args.dry.dry_run;
    let step = email_list_checklist(context.developer()?, &name);
    let mut console = context.console(&step)?;
    let developer = console.developer().to_owned();
    if email_lists(&mut *console)?
        .iter()
        .any(|list| list.name == name)
    {
        return Err(Error::new(
            Stage::Account,
            format!("developer {developer} already has an email list named {name}"),
        )
        .with_fix(format!(
            "change its addresses with droidless testers lists update \"{}\" --add <address>, or choose another name",
            quoted(&name, MAX_SHOWN)
        )));
    }
    let app = app_id(&mut *console, &package)?;
    let track = console_track(&mut *console, &app, &args.track)?;
    let op = CreateEmailList::new(&name, &typed, &track.id);
    let addresses = op.wanted().unwrap_or_default();
    let count = addresses.len();
    if !dry_run {
        write_verified(&op, &mut *console, &app, &op.wanted())?;
    }
    let verb = if dry_run { "Would create" } else { "Created" };
    context.ui.result(
        &format!(
            "{verb} the email list {name} with {count} {}.",
            addresses_noun(count)
        ),
        &json!({
            "name": name,
            "addresses": addresses,
            "track": args.track,
            "dryRun": dry_run,
            "created": !dry_run,
        }),
    )
}

/// `droidless testers lists update`: no control of the Console changes a list's addresses yet,
/// so it checks the addresses and prints the step by hand; nothing opens and nothing is written.
///
/// # Errors
///
/// Fails in the `usage` stage with a blank name or an address that is not one.
pub(crate) fn update(context: &mut Context<'_>, args: &ListsUpdate) -> Result<()> {
    let name = list_name(&args.name)?;
    let add = emails(&args.add)?;
    let remove = emails(&args.remove)?;
    let step = email_list_update_checklist(context.developer()?, name);
    let mut human =
        "droidless does not change an email list's addresses yet; do it by hand in Play Console:"
            .to_owned();
    if !add.is_empty() {
        human.push_str(&format!("\n  Add: {}", add.join(", ")));
    }
    if !remove.is_empty() {
        human.push_str(&format!("\n  Remove: {}", remove.join(", ")));
    }
    human.push('\n');
    human.push_str(&checklist_lines(&step));
    context.ui.result(
        &human,
        &json!({
            "name": name,
            "add": add,
            "remove": remove,
            "byHand": true,
            "dryRun": args.dry.dry_run,
            "checklist": step,
        }),
    )
}

#[cfg(test)]
#[path = "email_lists_test.rs"]
mod tests;
