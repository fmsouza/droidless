//! `droidless apps …`: the apps the account can see, and an app's contact details.

use std::sync::Arc;

use droidless_console::{Console, CreateApp, Prepared};
use droidless_core::{Error, Result, Stage};
use droidless_play::generated::edits::details;
use droidless_play::types::AppDetails;
use droidless_play::{Change, CommitOptions, PAGE_LIMIT};
use serde::Serialize;
use serde_json::json;

use droidless_store::provision::create_app_checklist;
use droidless_store::{ConsolePage, WebStep, console_url};

use crate::cli::{AcceptArgs, AppsCreateArgs, AppsListArgs, AppsUpdateArgs, NewAppKind};
use crate::context::{Context, refuse_non_package};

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

/// `droidless apps create`: checks that the developer has no app with the package, opens Play
/// Console's create form and prints the link of each declaration it will tick (only those
/// `--accept` names), then asks before creating, since a Console app cannot be deleted. It fills
/// the form, waits for the app to appear in the developer's list and prints its Console ID; then
/// sets the default language through the Play Developer API, since the form's language list is not
/// one droidless can choose from. `--dry-run` checks the package and the declarations, asks
/// nothing and changes nothing.
///
/// # Errors
///
/// Fails in the `usage` stage when the package is not a package name, a declaration the form
/// shows is not named, or `--no-input` is given without `--yes`; in the `account` stage when the
/// package is already an app of the developer; in the `input` stage when the question cannot be
/// asked; as the Console session and its write do; and as the API does when the language is not
/// set, naming the app that was created.
pub(crate) fn create(context: &mut Context<'_>, args: &AppsCreateArgs) -> Result<()> {
    refuse_non_package(&args.package)?;
    let op = create_op(context, &args.kind, &args.accept)?;
    let dry_run = args.dry.dry_run;
    let interaction = context.settings.interaction;
    if !dry_run && interaction.no_input && !interaction.yes {
        return Err(Error::new(
            Stage::Usage,
            "apps create asks before it creates an app, and --no-input forbids asking",
        )
        .with_fix("add --yes to create the app without being asked"));
    }
    let step = create_app_checklist(context.developer()?);
    let mut console = context.console(&step)?;
    let new = NewApp {
        package: &args.package,
        name: &args.name,
        language: &args.language,
    };
    let prepared = prepare_new(context, &mut *console, &op, &new)?;
    let mut made = Made {
        package_name: new.package.to_owned(),
        app_id: None,
        name: new.name.to_owned(),
        default_language: new.language.to_owned(),
        accepted: prepared.ticked.iter().map(|term| term.name).collect(),
        not_asked: prepared.not_asked,
        dry_run,
    };
    if dry_run {
        let human = format!(
            "Would create {} ({}); nothing was sent.",
            made.package_name, made.name
        );
        return context.ui.result(&human, &made);
    }
    let developer = console.developer().to_owned();
    if !context.confirm(&create_question(&new, &developer))? {
        drop(console);
        return context.ui.result("Nothing was created.", &made);
    }
    let app_id = create_new(context, console, &op, &new)?;
    let human = format!(
        "Created {} as Console app {app_id}.\nDefault language: {}",
        made.package_name, made.default_language
    );
    made.app_id = Some(app_id);
    context.ui.result(&human, &made)
}

/// The operation that creates an app of `kind` with the declarations `accept` names, waiting
/// through the command's clock and sleeper.
///
/// # Errors
///
/// Fails in the `usage` stage when a name of `accept` is not a declaration of the create form.
pub(crate) fn create_op(
    context: &Context<'_>,
    kind: &NewAppKind,
    accept: &AcceptArgs,
) -> Result<CreateApp> {
    CreateApp::new(
        kind.game,
        kind.paid,
        &accept.accept,
        Arc::clone(&context.seams.clock),
        Arc::clone(&context.seams.sleeper),
    )
}

/// The one question before an app is created.
pub(crate) fn create_question(new: &NewApp<'_>, developer: &str) -> String {
    format!(
        "Create app {} ({}) on developer {developer}? Play Console apps cannot be deleted.",
        new.name, new.package
    )
}

/// The app record `create_new` creates.
pub(crate) struct NewApp<'a> {
    pub(crate) package: &'a str,
    pub(crate) name: &'a str,
    pub(crate) language: &'a str,
}

/// What `apps create` did.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Made {
    package_name: String,
    /// The Console's ID of the new app; `None` when nothing was created.
    app_id: Option<String>,
    name: String,
    default_language: String,
    /// The declarations ticked, or to be ticked.
    accepted: Vec<&'static str>,
    /// The `--accept` names the form did not ask for, which tick nothing.
    not_asked: Vec<&'static str>,
    dry_run: bool,
}

/// Checks `new` against the developer's apps and the create form ([`CreateApp::prepare`]), and
/// prints the link of each declaration to be ticked and each `--accept` name the form does not ask
/// for. It changes nothing.
///
/// # Errors
///
/// As [`CreateApp::prepare`].
pub(crate) fn prepare_new(
    context: &mut Context<'_>,
    console: &mut dyn Console,
    op: &CreateApp,
    new: &NewApp<'_>,
) -> Result<Prepared> {
    let prepared = op.prepare(console, new.package)?;
    for term in &prepared.ticked {
        context
            .ui
            .message(&format!("--accept {}: {}", term.name, term.link));
    }
    for name in &prepared.not_asked {
        context
            .ui
            .message(&format!("--accept {name}: not asked by the Console"));
    }
    Ok(prepared)
}

/// Creates `new` through `console`'s create form, closes the Console, and sets the default
/// language through the API: the Console ID of the new app.
///
/// # Errors
///
/// As [`CreateApp::create`]; and with the API's stage when the language is not set, naming the
/// app created and the command that sets it.
pub(crate) fn create_new(
    context: &Context<'_>,
    mut console: Box<dyn Console>,
    op: &CreateApp,
    new: &NewApp<'_>,
) -> Result<String> {
    let app_id = op.create(&mut *console, new.package, new.name)?;
    drop(console);
    set_new_language(context, new, &app_id)?;
    Ok(app_id)
}

/// Sets the default language of `new`, just created as the Console app `app_id`, through the API.
///
/// # Errors
///
/// With the API's stage when the language is not set, naming the app created and the command
/// that sets it.
pub(crate) fn set_new_language(
    context: &Context<'_>,
    new: &NewApp<'_>,
    app_id: &str,
) -> Result<()> {
    set_language(context, new.package, new.language).map_err(|error| {
        Error::new(
            error.stage(),
            format!(
                "created {} as Console app {app_id}, but its default language was not set: {}",
                new.package,
                error.cause()
            ),
        )
        .with_fix(format!(
            "droidless apps update --app {} --default-language {}",
            new.package, new.language
        ))
    })
}

/// Sets the app's default language through the API, committing only when it differs.
fn set_language(context: &Context<'_>, package: &str, language: &str) -> Result<()> {
    context
        .play()?
        .change(package, CommitOptions::default(), |edit| {
            let current = edit.call(details::get(edit.package(), edit.id())?)?;
            if current.default_language.as_deref() == Some(language) {
                return Ok(Change::Discard(()));
            }
            let patch = AppDetails {
                default_language: Some(language.to_owned()),
                ..AppDetails::default()
            };
            edit.call(details::patch(edit.package(), edit.id(), &patch)?)?;
            Ok(Change::Commit(()))
        })?;
    Ok(())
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
