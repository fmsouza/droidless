//! `droidless provision …`: what the account lacks for a project.

use droidless_core::{Error, Result, Stage};
use droidless_manifest::{ProjectFile, load};
use droidless_store::provision::{
    CredentialSeen, Observed, ProvisionPlan, observe_play, plan as plan_provision,
};

use crate::context::Context;

/// The entry that holds the upload key unless `droidless.yml` names another (D26).
const DEFAULT_UPLOAD_KEY: &str = "DROIDLESS_UPLOAD_KEYSTORE";

/// `droidless provision plan`: reads the credential, Play (one edit, deleted) and the secret
/// store's list, and prints what the project lacks area by area. It changes nothing, takes no
/// sign-in and exits 0 whatever it found: a missing credential or an app that does not open is a
/// blocker in the plan, not a failure.
///
/// # Errors
///
/// Fails in the `usage` stage without a valid `--app` or with `--config`, in the `config` stage
/// when `droidless.yml` or `play/` cannot be read, and in the `account` stage when Google refuses
/// a read for a reason other than the credential, or the app not opening.
pub(crate) fn plan(context: &mut Context<'_>) -> Result<()> {
    context.require_no_overlay()?;
    let app = context.require_app()?.to_owned();
    let developer = context.developer()?.map(str::to_owned);
    let project = context.project_file()?.cloned();
    let local = load(&context.play_dir())?;
    let workers = context.seams.media_workers;
    let (api_access, app_opens, play) = match context.play() {
        Err(error) => (missing(&error), None, None),
        Ok(client) => {
            match observe_play(&client, &app, local.as_ref(), project.as_ref(), workers) {
                Ok(Some(seen)) => (CredentialSeen::Works, Some(true), Some(seen)),
                Ok(None) => (CredentialSeen::Works, Some(false), None),
                Err(error) if refused_key(&error) => (missing(&error), None, None),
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
    context.ui.result(&human(&plan), &plan)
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
