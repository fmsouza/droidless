//! `droidless provision …`: what the account lacks for a project.

use droidless_console::{CreateApp, Operation};
use droidless_core::{Error, Result, Stage};
use droidless_manifest::{Finding, Parts, PlayDir, ProjectFile, errors, load_for};
use droidless_play::Play;
use droidless_store::provision::{
    Applied, ApplyOptions, CredentialSeen, Observed, ProvisionPlan, apply as apply_steps,
    create_app_checklist, observe_play, plan as plan_provision,
};

use super::apps::{NewApp, make};
use super::store::{findings_of, line};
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
/// `--dry-run` asks nothing and sends nothing.
///
/// # Errors
///
/// Fails as `provision plan` does; in the `account` stage when a blocker stands, naming it; in
/// the `input` stage when the question cannot be asked; and with the stage of the step that
/// failed, after printing what was done.
pub(crate) fn apply(context: &mut Context<'_>, args: &ProvisionApplyArgs) -> Result<()> {
    let mut found = read(context)?;
    if create_app(context, args, &found)? {
        found = read(context)?;
    }
    if let Some(blocker) = found.plan.blockers.first() {
        context.ui.message(&human(&found.plan));
        return Err(Error::new(
            Stage::Account,
            format!("provision apply cannot start: {}", blocker.cause),
        )
        .with_fix(blocker.fix.clone()));
    }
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

/// The `app` web step, run before the plan's blockers refuse (pre-flight 15): with a Play Console
/// session, `--name`, `--language` and `--accept`, and the app step blocking, creates the app
/// through the Console unless the developer already lists the package (then the access step is
/// what is missing). Whether it created the app, so the account is read again. Without any of
/// these, or under `--dry-run`, the step stays a checklist.
fn create_app(context: &mut Context<'_>, args: &ProvisionApplyArgs, found: &Read) -> Result<bool> {
    let (Some(name), Some(language)) = (&args.name, &args.language) else {
        return Ok(false);
    };
    let blocked = found
        .plan
        .blockers
        .iter()
        .any(|blocker| blocker.area == "app");
    if !blocked
        || args.accept.accept.is_empty()
        || args.dry.dry_run
        || context.console_session()?.is_none()
    {
        return Ok(false);
    }
    let op = CreateApp::new(args.kind.game, args.kind.paid, &args.accept.accept)?;
    let step = create_app_checklist(context.developer()?);
    let mut console = context.console(&step)?;
    if op.read(&mut *console, &found.app)?.is_some() {
        return Ok(false);
    }
    let new = NewApp {
        package: &found.app,
        name,
        language,
    };
    let made = make(context, console, &op, &new, false)?;
    if let Some(app_id) = &made.app_id {
        context.ui.message(&format!(
            "Created {} as Console app {app_id}.",
            made.package_name
        ));
    }
    Ok(true)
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
