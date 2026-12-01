//! `droidless store …`: the Play listing, kept as files under `play/`.

use droidless_core::{Error, Result, Stage};
use droidless_manifest::{
    Finding, Parts, PlayDir, Severity, errors, load, load_project, validate as check,
};
use droidless_store::{PushOptions, RenderOptions, StorePlan, render};
use serde_json::json;

use crate::cli::{StorePushArgs, StoreValidateArgs};
use crate::context::Context;

/// `droidless store validate`: checks `play/` against Play's limits. It sends no request and
/// reads no credential. With errors, the findings are printed and the command ends in the
/// `listing` stage.
///
/// # Errors
///
/// Fails in the `usage` stage with `--config` or a part that is not one, in the `config` stage
/// when `play/` does not exist or a file of it cannot be read, and in the `listing` stage when
/// the findings include an error.
pub(crate) fn validate(context: &mut Context<'_>, args: &StoreValidateArgs) -> Result<()> {
    context.require_no_overlay()?;
    let dir = load_play(context)?;
    let project = load_project(&context.project_dir())?;
    let parts = Parts::only(&args.parts.only)?;
    let findings = check(&dir, project.as_ref(), &parts);
    let problems = errors(&findings);
    let mut human: Vec<String> = findings.iter().map(line).collect();
    if problems == 0 {
        human.push("play/ is valid.".to_owned());
    }
    context.ui.result(
        &human.join("\n"),
        &json!({"ok": problems == 0, "findings": findings}),
    )?;
    if problems > 0 {
        return Err(
            Error::new(Stage::Listing, format!("play/ has {problems} problem(s)"))
                .with_fix("fix them, then run droidless store validate again"),
        );
    }
    Ok(())
}

/// `play/`, read; a project without one is a config error.
fn load_play(context: &Context<'_>) -> Result<PlayDir> {
    let play_dir = context.play_dir();
    load(&play_dir)?.ok_or_else(|| {
        Error::new(
            Stage::Config,
            format!("{} does not exist", play_dir.display()),
        )
        .with_fix("run droidless store pull to make it from Play")
    })
}

/// `droidless store push`: shows what differs between `play/` and Play, asks before deleting
/// anything, then sends the differences in one edit and commits it. Nothing is read from Google
/// before `play/` has been checked.
///
/// # Errors
///
/// Fails in the `usage` stage with `--config`, a part that is not one, or an `--app` other than
/// the one `play/app.yml` is for; in the `config` stage when `play/` does not exist; in the
/// `listing` stage when `play/` has an error or the plan would delete the default language; in
/// the `input` stage when a deletion needs an answer that cannot be asked; and in the `account`
/// stage when Google refuses a request.
pub(crate) fn push(context: &mut Context<'_>, args: &StorePushArgs) -> Result<()> {
    context.require_no_overlay()?;
    let dir = load_play(context)?;
    let app = context.listing_app(dir.app.as_ref())?;
    let project = load_project(&context.project_dir())?;
    let parts = Parts::only(&args.parts.only)?;
    let findings = check(&dir, project.as_ref(), &parts);
    for finding in &findings {
        context.ui.message(&line(finding));
    }
    let problems = errors(&findings);
    if problems > 0 {
        return Err(
            Error::new(Stage::Listing, format!("play/ has {problems} problem(s)"))
                .with_fix("fix them, then run droidless store push again"),
        );
    }
    let commit = args.commit.options();
    let options = PushOptions {
        parts,
        prune: args.prune,
        dry_run: args.dry.dry_run,
        commit,
        workers: context.seams.media_workers,
    };
    let play = context.play()?;
    let random = std::sync::Arc::clone(&context.seams.random);
    let hold_review = commit.hold_review;
    let mut approve = |plan: &StorePlan| -> Result<bool> {
        let shown = render(
            plan,
            RenderOptions {
                dry_run: false,
                hold_review,
            },
        );
        context.ui.message(&shown);
        let deletions = plan.deletions();
        if deletions == 0 {
            return Ok(true);
        }
        context.confirm(&format!(
            "Delete {deletions} item(s) that exist only on Play?"
        ))
    };
    let pushed = droidless_store::push(&play, &app, &dir, &options, &mut approve, &*random)?;
    for warning in &pushed.warnings {
        context.ui.message(warning);
    }
    let sent_for_review = pushed.committed && !hold_review;
    let human = if options.dry_run {
        render(
            &pushed.plan,
            RenderOptions {
                dry_run: true,
                hold_review,
            },
        )
    } else {
        pushed_text(&pushed, &app, hold_review)
    };
    context.ui.result(
        &human,
        &json!({
            "packageName": pushed.plan.package_name,
            "changes": pushed.plan.changes,
            "remoteOnly": pushed.plan.remote_only,
            "notChecked": pushed.plan.not_checked,
            "warnings": pushed.warnings,
            "uploaded": pushed.uploaded,
            "dryRun": options.dry_run,
            "committed": pushed.committed,
            "sentForReview": sent_for_review,
            "dataSafetySent": pushed.data_safety_sent,
        }),
    )
}

/// What a push that was not a dry run did, in a sentence or two.
fn pushed_text(pushed: &droidless_store::Pushed, app: &str, hold_review: bool) -> String {
    if pushed.declined {
        return "Sent nothing.".to_owned();
    }
    let mut parts: Vec<String> = Vec::new();
    if pushed.committed {
        let count = pushed.plan.in_edit();
        parts.push(if hold_review {
            format!(
                "Committed {count} change(s) to {app}; they stay out of review until you send them in Play Console."
            )
        } else {
            format!("Committed {count} change(s) to {app}; they go to review.")
        });
    }
    if pushed.data_safety_sent {
        parts.push("Sent the data safety form.".to_owned());
    }
    if pushed.uploaded > 0 {
        parts.push(format!("Uploaded {} image(s).", pushed.uploaded));
    }
    if parts.is_empty() {
        return "Nothing to send.".to_owned();
    }
    parts.join(" ")
}

/// One finding as a line: its severity, its path and its message.
fn line(finding: &Finding) -> String {
    let severity = match finding.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
    };
    format!("{severity}  {}  {}", finding.path, finding.message)
}

#[cfg(test)]
#[path = "store_test.rs"]
mod tests;
