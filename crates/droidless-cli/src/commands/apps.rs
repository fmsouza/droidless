//! `droidless apps …`: the apps the account can see, and an app's contact details.

use droidless_core::{Error, Result, Stage};
use droidless_play::generated::edits::details;
use droidless_play::types::AppDetails;
use droidless_play::{Change, PAGE_LIMIT};
use serde_json::json;

use droidless_store::{ConsolePage, WebStep, console_url};

use crate::cli::{AppsListArgs, AppsUpdateArgs};
use crate::context::Context;

/// What `show` prints for a detail the app does not have.
const NOT_SET: &str = "(not set)";

/// `droidless apps list`: every app the account can see, by package name; with `--web`, the apps
/// the Play Console shows, with their Console IDs.
///
/// # Errors
///
/// Fails as the credential does, and in the `account` stage when Google refuses the search; with
/// `--web`, as the Console session does.
pub(crate) fn list(context: &mut Context<'_>, args: &AppsListArgs) -> Result<()> {
    if args.web {
        return list_web(context);
    }
    let mut apps = context.play()?.search_apps(PAGE_LIMIT)?;
    apps.sort_by(|a, b| a.package_name.cmp(&b.package_name));
    let human = if apps.is_empty() {
        "No apps found.".to_owned()
    } else {
        apps.iter()
            .map(|app| match &app.display_name {
                Some(name) => format!("{}  {name}", app.package_name),
                None => app.package_name.clone(),
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    context.ui.result(&human, &json!({ "apps": apps }))
}

/// `droidless apps list --web`: the Console's own list, by package name.
fn list_web(context: &mut Context<'_>) -> Result<()> {
    let step = WebStep {
        title: String::from("List the apps of the developer account"),
        steps: vec![String::from("Open Play Console, then All apps")],
        console: console_url(context.developer()?, ConsolePage::AppList),
        verify: None,
    };
    let mut console = context.console(&step)?;
    let mut apps = droidless_console::app_summaries(&mut *console)?;
    apps.sort_by(|a, b| a.package.cmp(&b.package));
    let human = if apps.is_empty() {
        "No apps found.".to_owned()
    } else {
        apps.iter()
            .map(|app| format!("{}  {}  {}", app.package, app.app_id, app.name))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let listed: Vec<_> = apps
        .iter()
        .map(|app| json!({"packageName": app.package, "appId": app.app_id, "name": app.name}))
        .collect();
    context.ui.result(&human, &json!({ "apps": listed }))
}

/// `droidless apps show`: the app's contact details and default language, read in an edit that
/// is then deleted.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, and in the `account` stage when Google
/// refuses the edit or the read.
pub(crate) fn show(context: &mut Context<'_>) -> Result<()> {
    let app = context.require_app()?.to_owned();
    let found = context.play()?.read(&app, |edit| {
        edit.call(details::get(edit.package(), edit.id())?)
    })?;
    let mut lines = vec![app.clone()];
    for (label, value) in [
        ("email", &found.contact_email),
        ("website", &found.contact_website),
        ("phone", &found.contact_phone),
        ("default language", &found.default_language),
    ] {
        lines.push(format!(
            "  {label:<16}  {}",
            value.as_deref().unwrap_or(NOT_SET)
        ));
    }
    context.ui.result(
        &lines.join("\n"),
        &json!({ "packageName": app, "details": found }),
    )
}

/// One detail `update` changes: its name in Google's `AppDetails`, the option's word for it, what
/// it was and what it becomes.
#[derive(Debug, serde::Serialize)]
struct DetailChange {
    field: &'static str,
    #[serde(skip)]
    label: &'static str,
    from: Option<String>,
    to: String,
}

/// `droidless apps update`: changes the details whose option differs from what Google holds,
/// sending only those, and commits; nothing is sent when nothing differs or under `--dry-run`.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or without any detail to change, and in the
/// `account` stage when Google refuses the edit, the change or the commit.
pub(crate) fn update(context: &mut Context<'_>, args: &AppsUpdateArgs) -> Result<()> {
    let app = context.require_app()?.to_owned();
    if args.email.is_none()
        && args.website.is_none()
        && args.phone.is_none()
        && args.default_language.is_none()
    {
        return Err(Error::new(
            Stage::Usage,
            "give at least one of --email, --website, --phone, --default-language",
        )
        .with_fix("name the detail to change"));
    }
    let dry_run = args.dry.dry_run;
    let changed = context
        .play()?
        .change(&app, args.commit.options(), |edit| {
            let current = edit.call(details::get(edit.package(), edit.id())?)?;
            let (patch, changes) = differences(&current, args);
            if changes.is_empty() || dry_run {
                return Ok(Change::Discard(changes));
            }
            edit.call(details::patch(edit.package(), edit.id(), &patch)?)?;
            Ok(Change::Commit(changes))
        })?;
    let committed = changed.committed.is_some();
    let changes = changed.value;
    let human = if changes.is_empty() {
        "Nothing to change.".to_owned()
    } else {
        let verb = if dry_run { "Would change" } else { "Changed" };
        let mut lines = vec![format!("{verb} {app}:")];
        lines.extend(changes.iter().map(|change| {
            format!(
                "  {}: {} -> {}",
                change.label,
                change.from.as_deref().unwrap_or(NOT_SET),
                change.to
            )
        }));
        lines.join("\n")
    };
    context.ui.result(
        &human,
        &json!({
            "packageName": app,
            "changes": changes,
            "dryRun": dry_run,
            "committed": committed,
        }),
    )
}

/// The details of `args` that differ from `current`: as a patch that holds only them, and as the
/// list of changes. A detail Google leaves out counts as empty.
fn differences(current: &AppDetails, args: &AppsUpdateArgs) -> (AppDetails, Vec<DetailChange>) {
    let mut patch = AppDetails::default();
    let mut changes = Vec::new();
    let wanted = [
        (
            "contactEmail",
            "email",
            &current.contact_email,
            &args.email,
            &mut patch.contact_email,
        ),
        (
            "contactWebsite",
            "website",
            &current.contact_website,
            &args.website,
            &mut patch.contact_website,
        ),
        (
            "contactPhone",
            "phone",
            &current.contact_phone,
            &args.phone,
            &mut patch.contact_phone,
        ),
        (
            "defaultLanguage",
            "default language",
            &current.default_language,
            &args.default_language,
            &mut patch.default_language,
        ),
    ];
    for (field, label, from, to, sent) in wanted {
        let Some(to) = to else { continue };
        if from.as_deref().unwrap_or_default() == to {
            continue;
        }
        *sent = Some(to.clone());
        changes.push(DetailChange {
            field,
            label,
            from: from.clone(),
            to: to.clone(),
        });
    }
    (patch, changes)
}

#[cfg(test)]
#[path = "apps_test.rs"]
mod tests;
