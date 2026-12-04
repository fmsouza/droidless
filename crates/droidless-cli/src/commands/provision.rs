//! `droidless provision …`: what the account lacks for a project.

use droidless_console::{Console, CreateApp, app_summaries};
use droidless_core::{Error, Result, Stage};
use droidless_manifest::{Finding, Parts, PlayDir, ProjectFile, errors, load_for};
use droidless_play::Play;
use droidless_store::provision::{
    Applied, ApplyOptions, CredentialSeen, Observed, ProvisionPlan, apply as apply_steps,
    invite_checklist, observe_play, plan as plan_provision,
};

use super::apps::{NewApp, create_op, create_question, prepare_new, set_new_language};
use super::store::{findings_of, line};
use super::users::{WebInvite, api_account_email, invite_through_console};
use crate::cli::ProvisionApplyArgs;
use crate::context::Context;

/// The entry that holds the upload key unless `droidless.yml` names another (D26).
const DEFAULT_UPLOAD_KEY: &str = "DROIDLESS_UPLOAD_KEYSTORE";

/// What one read of the project and the account found.
struct Read {
    app: String,
    /// The Play client the read used, when there is a credential.
    client: Option<Play>,
    project: Option<ProjectFile>,
    local: Option<PlayDir>,
    plan: ProvisionPlan,
}

/// Reads the credential, Play (one edit, deleted) and the secret store's list, and makes the
/// plan. A missing credential or an app that does not open is a blocker in the plan, not an
/// error; a locked vault whose passphrase may not be asked is an error.
fn read(context: &mut Context<'_>) -> Result<Read> {
    let app = context.require_app()?.to_owned();
    let developer = context.developer()?.map(str::to_owned);
    let project = context.project_file()?.cloned();
    // The catalog files are read for each part whose directory `play/` holds (D22).
    let play_dir = context.play_dir()?;
    let local = load_for(&play_dir, &Parts::all())?;
    if let Some(dir) = &local {
        refuse_catalog_problems(context, dir, project.as_ref())?;
    }
    let workers = context.seams.media_workers;
    let (client, api_access, app_opens, play) = match context.play() {
        // A locked vault that may not be asked for its passphrase holds a credential: no blocker.
        Err(error) if error.stage() == Stage::Input => return Err(error),
        Err(error) => (None, missing(&error), None, None),
        Ok(client) => {
            match observe_play(&client, &app, local.as_ref(), project.as_ref(), workers) {
                Ok(Some(seen)) => (Some(client), CredentialSeen::Works, Some(true), Some(seen)),
                Ok(None) => (Some(client), CredentialSeen::Works, Some(false), None),
                Err(error) if refused_key(&error) => (None, missing(&error), None, None),
                Err(error) => return Err(error),
            }
        }
    };
    let upload_key = play
        .is_some()
        .then(|| holds_upload_key(context, project.as_ref(), developer.as_deref()))
        .flatten();
    let observed = Observed {
        api_access,
        app_opens,
        upload_key,
        play,
    };
    let plan = plan_provision(developer.as_deref(), project.as_ref(), &observed);
    Ok(Read {
        app,
        client,
        project,
        local,
        plan,
    })
}

/// The catalog files' findings, as `store validate` and `store push` find them (D24,
/// pre-flight 30), printed; with an error among them, the read ends in the `listing` stage before
/// Google is asked, so apply never sends a file push would refuse.
fn refuse_catalog_problems(
    context: &mut Context<'_>,
    dir: &PlayDir,
    project: Option<&ProjectFile>,
) -> Result<()> {
    let findings: Vec<Finding> = findings_of(dir, project, &Parts::all())
        .into_iter()
        .filter(|finding| finding.part.is_some_and(|part| part.is_catalog()))
        .collect();
    for finding in &findings {
        context.ui.message(&line(finding));
    }
    let problems = errors(&findings);
    if problems > 0 {
        return Err(
            Error::new(Stage::Listing, format!("play/ has {problems} problem(s)"))
                .with_fix("fix them, then run droidless store validate"),
        );
    }
    Ok(())
}

/// `droidless provision plan`: prints what the project lacks area by area. It changes nothing,
/// takes no sign-in and exits 0 whatever it found in the account. A missing credential or an app
/// that does not open is a blocker in the plan, not a failure; a catalog file with an error stops it.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app`, in the `config` stage
/// when `droidless.yml` or `play/` cannot be read, in the `listing` stage when a catalog file has
/// an error finding (as `store validate`), in the `account` stage when Google refuses a read for a
/// reason other than the credential, or the app not opening, and in the `input` stage when the
/// credential is in a locked vault whose passphrase may not be asked.
pub(crate) fn plan(context: &mut Context<'_>) -> Result<()> {
    let found = read(context)?;
    context.ui.result(&human(&found.plan), &found.plan)
}

/// `droidless provision apply`: makes the plan the way `provision plan` does, then, after one
/// question, does the `listing`, `data-safety`, `testing` and `products` steps droidless can do
/// itself and stops at the first failure. Manual and `[web]` steps stay listed; nothing is
/// deleted or deactivated on Play.
///
/// With a Play Console session, the `access` and `app` steps run first (pre-flight 15): an app
/// the developer lists gets the API account invited; an app it lacks is created first when
/// `--name`, `--language` and `--accept` are given. The one question covers them; then droidless
/// reads the account again and does the rest without asking twice.
/// `--dry-run` asks nothing and sends nothing.
///
/// # Errors
///
/// Fails as `provision plan` does; in the `usage` stage when an `--accept` name is not a
/// declaration; in the `account` stage when a blocker stands, naming it; in the `input` stage
/// when the question cannot be asked; as `apps create` does; and with the stage of the step that
/// failed, after printing what was done.
pub(crate) fn apply(context: &mut Context<'_>, args: &ProvisionApplyArgs) -> Result<()> {
    let op = if args.accept.accept.is_empty() {
        None
    } else {
        Some(create_op(context, &args.kind, &args.accept)?)
    };
    note_missing_create_flags(context, args);
    let found = read(context)?;
    if let Some(pending) = pending_web(context, args, op, &found)? {
        return web_then_apply(context, args, found, pending);
    }
    refuse_blocker(context, &found.plan)?;
    let count = found.plan.to_do().len();
    if count == 0 || args.dry.dry_run {
        let mut text = human(&found.plan);
        if count > 0 {
            text.push_str(&format!(
                "\nDry run: {count} step(s) would be applied; nothing was sent."
            ));
        }
        let unsent = Applied::unsent(found.plan, args.dry.dry_run);
        return context.ui.result(&text, &unsent);
    }
    context.ui.message(&human(&found.plan));
    if !context.confirm(&format!("Apply {count} step(s) to {}?", found.app))? {
        let unsent = Applied::unsent(found.plan, false);
        return context.ui.result("Nothing was applied.", &unsent);
    }
    run_steps(context, args, found)
}

/// Refuses on the plan's first blocker, after printing the plan.
fn refuse_blocker(context: &mut Context<'_>, plan: &ProvisionPlan) -> Result<()> {
    let Some(blocker) = plan.blockers.first() else {
        return Ok(());
    };
    context.ui.message(&human(plan));
    Err(Error::new(
        Stage::Account,
        format!("provision apply cannot start: {}", blocker.cause),
    )
    .with_fix(blocker.fix.clone()))
}

/// Does the plan's steps, prints what was done and fails with the step that failed.
fn run_steps(context: &mut Context<'_>, args: &ProvisionApplyArgs, found: Read) -> Result<()> {
    let options = ApplyOptions {
        commit: args.commit.options(),
        workers: context.seams.media_workers,
    };
    let random = std::sync::Arc::clone(&context.seams.random);
    let Some(client) = found.client else {
        return Err(
            Error::new(Stage::Run, "provision apply lost its Play client")
                .with_fix("report this as a bug"),
        );
    };
    let mut applied = apply_steps(
        &client,
        &found.app,
        found.local.as_ref(),
        found.project.as_ref(),
        found.plan,
        &options,
        &*random,
    );
    context.ui.result(&applied_text(&applied), &applied)?;
    match applied.failed.take() {
        Some(failed) => Err(failed.source),
        None => Ok(()),
    }
}

/// The flags that create the app, when some but not all are given: a note naming the missing
/// ones, since the app step then stays a checklist.
fn note_missing_create_flags(context: &mut Context<'_>, args: &ProvisionApplyArgs) {
    let flags = [
        ("--name", args.name.is_some()),
        ("--language", args.language.is_some()),
        ("--accept", !args.accept.accept.is_empty()),
    ];
    let given: Vec<&str> = flags
        .iter()
        .filter(|(_, on)| *on)
        .map(|(f, _)| *f)
        .collect();
    let missing: Vec<&str> = flags
        .iter()
        .filter(|(_, on)| !*on)
        .map(|(f, _)| *f)
        .collect();
    if given.is_empty() || missing.is_empty() {
        return;
    }
    context.ui.message(&format!(
        "Note: {} given without {}: droidless creates the app only with all three, so the app step stays a checklist",
        given.join(", "),
        missing.join(", ")
    ));
}

/// The `access` and `app` web steps droidless will do once the question is answered: the
/// Console, the API account's address, and the app to create first when the developer does not
/// list it.
struct PendingWeb {
    console: Box<dyn Console>,
    email: String,
    create: Option<PendingCreate>,
}

/// What to create.
struct PendingCreate {
    op: CreateApp,
    name: String,
    language: String,
}

/// The `access` and `app` web steps, when they can run (pre-flight 15): the app step blocks, it
/// is not a dry run, and a session is held. Opens the Console and reads the developer's apps.
/// With the package listed, the step is the invitation of the API account, unless the Console
/// already lists the account for the app; without it, the app is created first when `--name`,
/// `--language` and `--accept` are given (the create form is checked and the declarations' links
/// printed), else the steps stay checklists. It changes nothing.
fn pending_web(
    context: &mut Context<'_>,
    args: &ProvisionApplyArgs,
    op: Option<CreateApp>,
    found: &Read,
) -> Result<Option<PendingWeb>> {
    let blocked = found
        .plan
        .blockers
        .iter()
        .any(|blocker| blocker.area == "app");
    if !blocked || args.dry.dry_run {
        return Ok(None);
    }
    if context.console_session()?.is_none() {
        context.ui.message(
            "Note: no Play Console session, so the access and app steps stay checklists; run droidless auth login",
        );
        return Ok(None);
    }
    let email = api_account_email(context)?;
    let step = invite_checklist(context.developer()?);
    let mut console = context.console(&step)?;
    let listed = app_summaries(&mut *console)?
        .iter()
        .any(|summary| summary.package == found.app);
    if listed {
        if invite_through_console(&mut *console, &email, &found.app, true)? == WebInvite::Already {
            context.ui.message(&format!(
                "Note: {email} already has access to {} in Play Console; Google says a new grant can take a while to reach the API",
                found.app
            ));
            return Ok(None);
        }
        return Ok(Some(PendingWeb {
            console,
            email,
            create: None,
        }));
    }
    let (Some(op), Some(name), Some(language)) = (op, &args.name, &args.language) else {
        return Ok(None);
    };
    let new = NewApp {
        package: &found.app,
        name,
        language,
    };
    prepare_new(context, &mut *console, &op, &new)?;
    Ok(Some(PendingWeb {
        console,
        email,
        create: Some(PendingCreate {
            op,
            name: name.clone(),
            language: language.clone(),
        }),
    }))
}

/// Asks the one question, which covers creating the app and inviting the API account; then
/// creates the app, invites the account, sets the new app's language, reads the account again and
/// applies the rest of the plan without asking again.
fn web_then_apply(
    context: &mut Context<'_>,
    args: &ProvisionApplyArgs,
    found: Read,
    pending: PendingWeb,
) -> Result<()> {
    let PendingWeb {
        mut console,
        email,
        create,
    } = pending;
    let package = found.app.clone();
    let developer = console.developer().to_owned();
    let mut text = human(&found.plan);
    let question = match &create {
        Some(create) => {
            text.push_str(&format!(
                "\nFirst: app  create  {package} [web], through Play Console"
            ));
            let new = NewApp {
                package: &package,
                name: &create.name,
                language: &create.language,
            };
            format!(
                "{} Then invite {email} to it through Play Console and apply the plan to {package}?",
                create_question(&new, &developer)
            )
        }
        None => format!(
            "Invite {email} to {package} through Play Console, then apply the plan to {package}?"
        ),
    };
    text.push_str(&format!(
        "\nFirst: access  invite  {email} [web], through Play Console; then the plan is made again and applied"
    ));
    context.ui.message(&text);
    if !context.confirm(&question)? {
        drop(console);
        let unsent = Applied::unsent(found.plan, false);
        return context.ui.result("Nothing was applied.", &unsent);
    }
    let created = match &create {
        Some(create) => {
            let app_id = create.op.create(&mut *console, &package, &create.name)?;
            context
                .ui
                .message(&format!("Created {package} as Console app {app_id}."));
            Some(app_id)
        }
        None => None,
    };
    invite_through_console(&mut *console, &email, &package, false)?;
    context.ui.message(&format!(
        "Invited {email} to {package} through Play Console."
    ));
    drop(console);
    if let (Some(create), Some(app_id)) = (&create, &created) {
        let new = NewApp {
            package: &package,
            name: &create.name,
            language: &create.language,
        };
        set_new_language(context, &new, app_id)?;
    }
    let found = read(context)?;
    refuse_blocker(context, &found.plan)?;
    if found.plan.to_do().is_empty() {
        let text = human(&found.plan);
        let unsent = Applied::unsent(found.plan, false);
        return context.ui.result(&text, &unsent);
    }
    context.ui.message(&human(&found.plan));
    run_steps(context, args, found)
}

/// What an apply did: the steps done, the failure, and the steps left.
fn applied_text(applied: &Applied) -> String {
    let mut lines = vec![format!("Done: {} step(s).", applied.done.len())];
    for step in &applied.done {
        lines.push(format!(
            "  {}  {}  {}",
            step.area, step.action, step.subject
        ));
    }
    if let Some(failed) = &applied.failed {
        lines.push(format!(
            "Failed: {}  {}  {}",
            failed.step.area, failed.step.action, failed.step.subject
        ));
    }
    if !applied.left.is_empty() {
        lines.push(String::from("Left"));
        for step in &applied.left {
            let web = if step.web { " [web]" } else { "" };
            lines.push(format!(
                "  {}  {}  {}{web}",
                step.area, step.action, step.subject
            ));
        }
    }
    lines.join("\n")
}

fn missing(error: &Error) -> CredentialSeen {
    CredentialSeen::Missing(error.cause().to_owned())
}

/// Whether `error` is Google's refusal of the stored key at the token endpoint, which is not an
/// answer to a Play call: a `cloud` blocker, not an exit (pre-flight N10).
fn refused_key(error: &Error) -> bool {
    error.stage() == Stage::Account
        && error.status().is_none()
        && error.cause().starts_with("Google refused")
}

/// Whether the secret store lists the upload key's entry, with or without `@<developer>`;
/// `None` when it cannot be listed (the step is then manual and not checked). Only the list is
/// read, never a value.
fn holds_upload_key(
    context: &Context<'_>,
    project: Option<&ProjectFile>,
    developer: Option<&str>,
) -> Option<bool> {
    let name = project
        .and_then(|file| file.signing.as_ref())
        .and_then(|signing| signing.upload_key.as_deref())
        .unwrap_or(DEFAULT_UPLOAD_KEY);
    let (store, _) = context.store().ok()?;
    let entries = store.list().ok()?;
    let with_developer = developer.map(|id| format!("{name}@{id}"));
    Some(entries.iter().any(|entry| {
        let held = entry.name.as_str();
        held == name || with_developer.as_deref() == Some(held)
    }))
}

/// The steps one per line, then the drift, the blockers and the notes.
fn human(plan: &ProvisionPlan) -> String {
    let mut lines = Vec::new();
    for step in &plan.steps {
        let mut line = format!("{}  {}  {}", step.area, step.action, step.subject);
        if step.web {
            line.push_str(" [web]");
        }
        if step.checked {
            line.push_str(" (checked)");
        }
        lines.push(line);
        if !step.details.is_empty() {
            lines.push(format!("    {}", step.details));
        }
    }
    if !plan.drift.is_empty() {
        lines.push(String::from("Drift"));
        for drift in &plan.drift {
            lines.push(format!(
                "  {}  {}  {} \u{2014} {}",
                drift.area, drift.subject, drift.details, drift.fix
            ));
        }
    }
    if !plan.blockers.is_empty() {
        lines.push(String::from("Blockers"));
        for blocker in &plan.blockers {
            lines.push(format!(
                "  {}  {} \u{2014} {}",
                blocker.area, blocker.cause, blocker.fix
            ));
        }
    }
    if !plan.notes.is_empty() {
        lines.push(String::from("Notes"));
        lines.extend(plan.notes.iter().map(|note| format!("  {note}")));
    }
    if plan.to_do().is_empty() && plan.blockers.is_empty() {
        lines.push(String::from("Nothing to do."));
    }
    lines.join("\n")
}

#[cfg(test)]
#[path = "provision_test.rs"]
mod tests;
