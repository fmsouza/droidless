//! `droidless store …`: the Play listing, kept as files under `play/`.

use droidless_core::{Error, Result, Stage};
use droidless_manifest::{Finding, Parts, Severity, errors, load, load_project, validate as check};
use serde_json::json;

use crate::cli::StoreValidateArgs;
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
    let play_dir = context.play_dir();
    let Some(dir) = load(&play_dir)? else {
        return Err(Error::new(
            Stage::Config,
            format!("{} does not exist", play_dir.display()),
        )
        .with_fix("run droidless store pull to make it from Play"));
    };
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
