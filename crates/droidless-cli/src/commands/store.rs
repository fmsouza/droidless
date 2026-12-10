//! `droidless store …`: the Play listing, kept as files under `play/`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use droidless_console::{ConsoleWebParts, WebOptions, app_id, export_data_safety, read_tag_cache};
use droidless_core::{Error, Result, Stage, fs};
use droidless_manifest::{
    AppFile, DATA_SAFETY, DATA_SAFETY_LOCK, Finding, Parts, PlayDir, ProjectFile, Severity,
    WebPart, data_safety_findings, errors, load, load_app, load_for, render_data_safety_lock,
    sha256_hex, validate as check, validate_tags,
};
use droidless_store::declarations::data_safety_checklist;
use droidless_store::{
    Action, PullItem, PullOptions, Pulled, PushOptions, RenderOptions, SESSION_PARTS, Sorted,
    StorePlan, WebChange, WebParts, WebState, WebStep, WriteFailed, by_hand_lines,
    catalog_findings, render, web_checklist,
};
use serde_json::json;

use crate::cli::{DataSafetyPullArgs, DryRun, StorePullArgs, StorePushArgs, StoreValidateArgs};
use crate::context::Context;

/// `droidless store validate`: checks `play/` against Play's limits, and `play/app.yml`'s tags
/// against the tag list the last Play Console session read (the tag cache). It sends no request
/// and reads no credential. With errors, the findings are printed and the command ends in the
/// `listing` stage.
///
/// # Errors
///
/// Fails in the `usage` stage with a part that is not one, in the `config` stage
/// when `play/` does not exist or a file of it or the tag cache cannot be read, and in the
/// `listing` stage when
/// the findings include an error.
pub(crate) fn validate(context: &mut Context<'_>, args: &StoreValidateArgs) -> Result<()> {
    let parts = Parts::only(&args.parts.only)?;
    let dir = load_play(context, &parts)?;
    let project = context.project_file()?.cloned();
    let mut findings = findings_of(&dir, project.as_ref(), &parts);
    if let Some(app) = &dir.app
        && parts.web(Some(app)).contains(&WebPart::Settings)
    {
        let known = read_tag_cache(&context.dirs.cache)?;
        findings.extend(validate_tags(app, known.as_deref()));
    }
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

/// What `store validate` finds in `dir`: the manifest's checks, then the catalog files' against
/// Google's schemas, so it finds what push refuses (pre-flight 30).
pub(crate) fn findings_of(
    dir: &PlayDir,
    project: Option<&ProjectFile>,
    parts: &Parts,
) -> Vec<Finding> {
    let mut findings = check(dir, project, parts);
    findings.extend(catalog_findings(dir, parts));
    findings
}

/// `play/`, read with the catalog files `parts` asks for; a project without one is a config error.
fn load_play(context: &Context<'_>, parts: &Parts) -> Result<PlayDir> {
    let play_dir = context.play_dir()?;
    load_for(&play_dir, parts)?.ok_or_else(|| {
        Error::new(
            Stage::Config,
            format!("{} does not exist", play_dir.display()),
        )
        .with_fix("run droidless store pull to make it from Play")
    })
}

/// The Play Console session's web parts, when a part of `selected` needs one and a session is
/// held. Without a session, a part `--only` named (`named`) is refused; one selected by
/// `play/app.yml`'s keys alone is left out, and the plan notes it. A session that turns out
/// gone when it is opened (Google shows its sign-in, or a challenge under `--no-input`) is no
/// session, and so is a session file that cannot be read, with a note naming it.
///
/// # Errors
///
/// Fails in the `web` stage with the part's checklist when `--only` names a part that needs a
/// session and none is held, and as the session's opening does: in the `web` stage only when
/// `--only` was given; without `--only`, a Console of a shape droidless does not know names
/// `--only` in its fix (`verb` is what the command does with the parts).
fn open_web(
    context: &mut Context<'_>,
    named: &[String],
    selected: &[WebPart],
    options: WebOptions,
    verb: &str,
) -> Result<Option<ConsoleWebParts>> {
    let Some(first) = selected
        .iter()
        .copied()
        .find(|part| SESSION_PARTS.contains(part))
    else {
        return Ok(None);
    };
    let developer = context.developer()?.map(str::to_owned);
    let step = web_checklist(first, developer.as_deref());
    let held = match context.console_session() {
        Ok(held) => held,
        Err(error) if named.is_empty() => {
            context.ui.message(&format!(
                "Note: the Play Console's parts are left out, since the session file cannot be \
                 read ({}); run droidless auth login to sign in again.",
                error.cause()
            ));
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    if held.is_none() {
        if named.is_empty() {
            return Ok(None);
        }
        return Err(step.refusal(&format!("the {} part", first.as_str())));
    }
    match context.console(&step) {
        Ok(console) => Ok(Some(ConsoleWebParts::new(console, options).with_tag_cache(
            context.dirs.cache.clone(),
            Arc::clone(&context.seams.random),
        ))),
        Err(error) if error.stage() == Stage::WebSession && named.is_empty() => Ok(None),
        Err(error) if named.is_empty() => Err(leave_web_out(error, verb)),
        Err(error) => Err(error),
    }
}

/// `error`, when it is the Console's shape, with a fix that also says how to leave the Play
/// Console's parts out, so a push or pull that named no part can still `verb` the others.
fn leave_web_out(error: Error, verb: &str) -> Error {
    if error.stage() != Stage::ConsoleShape {
        return error;
    }
    let hint = format!(
        "or leave the Play Console's parts out: name the parts to {verb} with --only, such as \
         --only text,media"
    );
    let fix = match error.fix() {
        Some(fix) => format!("{fix}; {hint}"),
        None => hint,
    };
    error.with_fix(fix)
}

/// The session's web parts in a push or pull that named no part (`verb` set): a Console read of
/// a shape droidless does not know names `--only` in its fix, as `leave_web_out` does.
struct Hinted<'a> {
    parts: &'a mut ConsoleWebParts,
    verb: Option<&'static str>,
}

impl WebParts for Hinted<'_> {
    fn covers(&self, part: WebPart) -> bool {
        self.parts.covers(part)
    }

    fn read(&mut self, package: &str, part: WebPart) -> Result<WebState> {
        let read = self.parts.read(package, part);
        match self.verb {
            Some(verb) => read.map_err(|error| leave_web_out(error, verb)),
            None => read,
        }
    }

    fn sort(&self, held: &WebState, want: &WebState, changes: Vec<WebChange>) -> Sorted {
        self.parts.sort(held, want, changes)
    }

    fn write(
        &mut self,
        package: &str,
        change: &WebChange,
        want: &WebState,
    ) -> std::result::Result<(), WriteFailed> {
        self.parts.write(package, change, want)
    }
}

/// Looks up, before anything is sent, the password of each reviewer login the push will add:
/// a missing one stops the push with nothing written (Review Focus 5).
///
/// # Errors
///
/// Fails in the `config` stage when a login to add has no password, and as the Console's reads
/// and the secret store do.
pub(super) fn resolve_logins(
    context: &Context<'_>,
    web: &mut ConsoleWebParts,
    package: &str,
    parts: &Parts,
    app: Option<&AppFile>,
) -> Result<()> {
    let Some(declared) = app.and_then(|app| app.declarations.as_ref()) else {
        return Ok(());
    };
    if !parts.web(app).contains(&WebPart::Declarations) {
        return Ok(());
    }
    let developer = context.developer()?.map(str::to_owned);
    let resolver = context.account_resolver();
    web.resolve_logins(package, declared, &mut |entry| {
        Ok(resolver
            .resolve(entry, developer.as_deref())?
            .map(|found| found.as_password()))
    })
}

/// `droidless store push`: shows what differs between `play/` and Play, and with a Play Console
/// session the Console's declarations, asks before deleting anything, then sends the differences
/// in one edit and commits it, then writes the Console's changes one at a time. Nothing is read
/// from Google before `play/` has been checked.
///
/// # Errors
///
/// Fails in the `usage` stage with a part that is not one, or an `--app` other than
/// the one `play/app.yml` is for; in the `config` stage when `play/` does not exist or a reviewer
/// login to add has no password; in the `listing` stage when `play/` has an error or the plan
/// would delete the default language; in the `input` stage when a deletion needs an answer that
/// cannot be asked; in the `account` stage when Google refuses a request; and in the `web` stage
/// when `--only` names the declarations without a session, or a Console step fails, naming what
/// already landed.
pub(crate) fn push(context: &mut Context<'_>, args: &StorePushArgs) -> Result<()> {
    let parts = Parts::only(&args.parts.only)?;
    let dir = load_play(context, &parts)?;
    let app = context.listing_app(dir.app.as_ref())?;
    let project = context.project_file()?.cloned();
    let findings = findings_of(&dir, project.as_ref(), &parts);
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
    let web_options = WebOptions {
        resend_logins: args.resend_logins,
        resend_rating: args.resend_rating,
    };
    let plain = args.parts.only.is_empty();
    let mut web = open_web(
        context,
        &args.parts.only,
        &parts.web(dir.app.as_ref()),
        web_options,
        "send",
    )?;
    if let Some(web) = web.as_mut()
        && !args.dry.dry_run
    {
        resolve_logins(context, web, &app, &parts, dir.app.as_ref()).map_err(|error| {
            if plain {
                leave_web_out(error, "send")
            } else {
                error
            }
        })?;
    }
    let mut web = web.as_mut().map(|parts| Hinted {
        parts,
        verb: plain.then_some("send"),
    });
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
        match question(plan.deletions(), plan.deactivations()) {
            Some(question) => context.confirm(&question),
            None => Ok(true),
        }
    };
    let pushed = droidless_store::push(
        &play,
        &app,
        &dir,
        &options,
        &mut approve,
        &*random,
        web.as_mut().map(|web| web as &mut dyn WebParts),
    )?;
    for warning in &pushed.warnings {
        context.ui.message(warning);
    }
    // The warnings of the validation come first, then those of the uploads.
    let warnings: Vec<String> = findings
        .iter()
        .filter(|finding| finding.severity == Severity::Warning)
        .map(line)
        .chain(pushed.warnings.iter().cloned())
        .collect();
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
            "warnings": warnings,
            "findings": findings,
            "uploaded": pushed.uploaded,
            "dryRun": options.dry_run,
            "committed": pushed.committed,
            "sentForReview": sent_for_review,
            "dataSafetySent": pushed.data_safety_sent,
            "catalogSent": pushed.catalog_sent,
            "webChanges": pushed.plan.web_changes,
            "webSent": pushed.web_sent,
            "byHand": pushed.plan.by_hand,
            "notes": pushed.plan.notes,
        }),
    )
}

/// What a push asks before it drops what only Play holds or stops new buyers (D8); `None` when
/// it does neither.
fn question(deletions: usize, deactivations: usize) -> Option<String> {
    const STOPS: &str = "base plan(s), offer(s) or purchase option(s)";
    match (deletions, deactivations) {
        (0, 0) => None,
        (deleted, 0) => Some(format!("Delete {deleted} item(s) that exist only on Play?")),
        (0, stopped) => Some(format!(
            "Deactivate {stopped} {STOPS}, which new buyers then cannot buy?"
        )),
        (deleted, stopped) => Some(format!(
            "Delete {deleted} item(s) that exist only on Play, and deactivate {stopped} {STOPS}?"
        )),
    }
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
    if pushed.catalog_sent > 0 {
        parts.push(format!(
            "Sent {} product and subscription request(s).",
            pushed.catalog_sent
        ));
    }
    if pushed.uploaded > 0 {
        parts.push(format!("Uploaded {} image(s).", pushed.uploaded));
    }
    if pushed.web_sent > 0 {
        parts.push(format!(
            "Saved {} change(s) in the Play Console.",
            pushed.web_sent
        ));
    }
    if parts.is_empty() {
        // Nothing changed, but Play may hold what `play/` lacks, or have gone unchecked.
        return render(
            &pushed.plan,
            RenderOptions {
                dry_run: false,
                hold_review,
            },
        );
    }
    // What is left to do by hand comes after what was done.
    let mut lines = vec![parts.join(" ")];
    lines.extend(by_hand_lines(&pushed.plan.by_hand));
    lines.join("\n")
}

/// `droidless store pull`: writes Play's listing into `play/`, and with a Play Console session the
/// Console's declarations into `play/app.yml`, asking before it replaces or removes a local file
/// that differs. Files `play/` holds that the listing does not own stay.
///
/// # Errors
///
/// Fails in the `usage` stage with a part that is not one, no app or an `--app` other
/// than the one `play/app.yml` is for; in the `config` stage when an earlier pull left a directory
/// that needs a person or a file cannot be read or written; in the `input` stage when a
/// replacement needs an answer that cannot be asked; in the `account` stage when Google or an
/// image host refuses a request; and in the `web` stage when `--only` names the declarations
/// without a session, or a Console read fails.
pub(crate) fn pull(context: &mut Context<'_>, args: &StorePullArgs) -> Result<()> {
    let play_dir = context.play_dir()?;
    let local_app = load_app(&play_dir)?;
    let app = context.listing_app(local_app.as_ref())?;
    let options = PullOptions {
        parts: Parts::only(&args.parts.only)?,
        dry_run: args.dry.dry_run,
        workers: context.seams.media_workers,
    };
    let mut web = open_web(
        context,
        &args.parts.only,
        &options.parts.web_with(local_app.as_ref(), &SESSION_PARTS),
        WebOptions::default(),
        "pull",
    )?;
    let mut web = web.as_mut().map(|parts| Hinted {
        parts,
        verb: args.parts.only.is_empty().then_some("pull"),
    });
    let play = context.play()?;
    let random = std::sync::Arc::clone(&context.seams.random);
    let mut approve = |lost: &[&PullItem]| -> Result<bool> {
        for item in lost {
            let mark = if item.action == Action::Delete {
                '-'
            } else {
                '~'
            };
            context.ui.message(&format!("  {mark} {}", item.path));
        }
        context.confirm(&format!(
            "Replace or remove {} local file(s) that differ from Play?",
            lost.len()
        ))
    };
    let pulled = droidless_store::pull(
        &play,
        &app,
        &play_dir,
        &options,
        &mut approve,
        &*random,
        web.as_mut().map(|web| web as &mut dyn WebParts),
    )?;
    for name in &pulled.removed {
        context
            .ui
            .message(&format!("Removed the unfinished pull {name}."));
    }
    for item in &pulled.plan.not_checked {
        context.ui.message(&format!(
            "Not checked: {}: {} ({})",
            item.part, item.reason, item.console
        ));
    }
    for warning in &pulled.plan.warnings {
        context.ui.message(warning);
    }
    for note in &pulled.plan.notes {
        context.ui.message(&format!("Note: {note}"));
    }
    context.ui.result(
        &pulled_text(&pulled, options.dry_run),
        &json!({
            "packageName": app,
            "items": pulled.plan.items,
            "notChecked": pulled.plan.not_checked,
            "warnings": pulled.plan.warnings,
            "notes": pulled.plan.notes,
            "removed": pulled.removed,
            "dryRun": options.dry_run,
            "changed": pulled.changed,
        }),
    )
}

/// What a pull did or would do: a line per item, then a sentence.
fn pulled_text(pulled: &Pulled, dry_run: bool) -> String {
    let mut lines: Vec<String> = pulled
        .plan
        .items
        .iter()
        .map(|item| {
            let mark = match item.action {
                Action::Create => '+',
                Action::Update => '~',
                Action::Delete => '-',
            };
            format!("{mark} {}", item.path)
        })
        .collect();
    let count = pulled.plan.items.len();
    lines.push(if count == 0 {
        "play/ already matches Play.".to_owned()
    } else if pulled.declined {
        "Changed nothing.".to_owned()
    } else if dry_run {
        format!("Would pull {count} change(s) into play/.")
    } else {
        format!("Pulled {count} change(s) into play/.")
    });
    lines.join("\n")
}

/// The most a data safety export may hold.
const EXPORT_LIMIT: u64 = 1024 * 1024;

/// `droidless store data-safety pull`: copies the data safety form, as the CSV Play Console
/// exports, into `play/data-safety.csv` and records its hash. The Play API cannot read the form:
/// with `--from` the CSV is a file the user exported; without it, the Play Console session exports
/// it into a fresh private folder under `<cache>/console/download`, which is removed again
/// whatever happens. An existing CSV is replaced without a question.
///
/// # Errors
///
/// Fails in the `usage` stage with an export over 1 MiB, in the `web` stage without `--from` and
/// without a session, and as the session's export does, in the `config` stage when a file cannot
/// be read or written, and in the `listing` stage when the CSV has an error.
pub(crate) fn data_safety_pull(context: &mut Context<'_>, args: &DataSafetyPullArgs) -> Result<()> {
    match &args.from {
        Some(from) => copy_export(context, from, "pull --from", args.dry.dry_run),
        None => pull_from_console(context, args.dry.dry_run),
    }
}

/// Exports the form through the Play Console session into a fresh download folder, copies it as
/// `--from` does, then removes the folder; its removal is the error only when the rest worked.
fn pull_from_console(context: &mut Context<'_>, dry_run: bool) -> Result<()> {
    let step = data_safety_checklist(context.developer()?);
    if context.console_session()?.is_none() {
        return Err(step.refusal("exporting the data safety form"));
    }
    let package = context.require_app()?.to_owned();
    let dir = download_dir(context)?;
    let pulled = export_into(context, &step, &package, &dir)
        .and_then(|file| copy_export(context, &file, "pull", dry_run));
    let removed = fs::remove_tree(&dir);
    pulled?;
    removed.map(drop)
}

/// The export's download folder: `<cache>/console/download/<16 hex>`, created private.
fn download_dir(context: &Context<'_>) -> Result<PathBuf> {
    let mut name = [0_u8; 8];
    context.seams.random.fill(&mut name)?;
    let name: String = name.iter().map(|byte| format!("{byte:02x}")).collect();
    let dir = context
        .dirs
        .cache
        .join("console")
        .join("download")
        .join(name);
    fs::create_private_dir(&dir)?;
    Ok(dir)
}

/// Opens the session, finds the app's Console ID and exports its form into `dir`; the browser is
/// closed before the file is read.
fn export_into(
    context: &mut Context<'_>,
    step: &WebStep,
    package: &str,
    dir: &Path,
) -> Result<PathBuf> {
    let mut console = context.console(step)?;
    let app = app_id(&mut *console, package)?;
    export_data_safety(&mut *console, &app, dir)
}

/// Copies the exported CSV at `from` into `play/data-safety.csv` and records its hash, after its
/// size and findings are checked: `--from`'s path, and the session's. `command` is what a finding's
/// fix says to run again.
fn copy_export(context: &mut Context<'_>, from: &Path, command: &str, dry_run: bool) -> Result<()> {
    let mut export = fs::open(from)?;
    if export.len() > EXPORT_LIMIT {
        return Err(Error::new(
            Stage::Usage,
            format!("{} is larger than 1 MiB", from.display()),
        )
        .with_fix("pass the CSV Play Console exported"));
    }
    let bytes = export.read_at(0, usize::try_from(EXPORT_LIMIT).unwrap_or(usize::MAX))?;
    let shown = format!("play/{DATA_SAFETY}");
    refuse_findings(context, &data_safety_findings(&bytes, &shown), command)?;
    let play_dir = context.play_dir()?;
    let target = play_dir.join(DATA_SAFETY);
    let existing = fs::read_optional(&target)?;
    let sha256 = sha256_hex(&bytes);
    let changed = existing.as_deref() != Some(bytes.as_slice());
    if !dry_run {
        let random = std::sync::Arc::clone(&context.seams.random);
        fs::create_dirs(&play_dir)?;
        fs::write_atomic(&target, &bytes, &*random)?;
        fs::write_atomic(
            &play_dir.join(DATA_SAFETY_LOCK),
            render_data_safety_lock(&sha256).as_bytes(),
            &*random,
        )?;
    }
    if changed && existing.is_some() {
        let verb = if dry_run { "Would replace" } else { "Replaced" };
        context.ui.message(&format!("{verb} {shown}."));
    }
    let human = match (dry_run, changed) {
        (true, true) => format!("Would copy {} byte(s) into {shown}.", bytes.len()),
        (true, false) | (false, false) => format!("{shown} already matches the export."),
        (false, true) => format!("Copied {} byte(s) into {shown}.", bytes.len()),
    };
    context.ui.result(
        &human,
        &json!({
            "file": shown,
            "sha256": sha256,
            "bytes": bytes.len(),
            "dryRun": dry_run,
            "changed": changed,
        }),
    )
}

/// `droidless store data-safety push`: sends `play/data-safety.csv` as it is, always (it is the
/// explicit form), and records its hash.
///
/// # Errors
///
/// Fails in the `usage` stage with an `--app` other than the one `play/app.yml` is
/// for, in the `config` stage when the CSV does not exist or a file cannot be read or written,
/// in the `listing` stage when the CSV has an error, in the `account` stage when Google refuses
/// the form, and in the `config` stage when Google accepted it but its lock cannot be written.
pub(crate) fn data_safety_push(context: &mut Context<'_>, dry: &DryRun) -> Result<()> {
    let play_dir = context.play_dir()?;
    let dir = load(&play_dir)?;
    // A missing `play/` and a missing CSV are the same answer: there is no form to send.
    let (Some(dir), Some(file)) = (
        dir.as_ref(),
        dir.as_ref().and_then(|dir| dir.data_safety.as_ref()),
    ) else {
        return Err(Error::new(
            Stage::Config,
            format!("play/{DATA_SAFETY} does not exist"),
        )
        .with_fix(
            "export the form from Play Console and run droidless store data-safety pull --from <file>",
        ));
    };
    let project = context.project_file()?.cloned();
    let parts = Parts::only(&["data-safety".to_owned()])?;
    refuse_findings(context, &check(dir, project.as_ref(), &parts), "push")?;
    let app = context.listing_app(dir.app.as_ref())?;
    let sha256 = file.sha256.clone();
    if !dry.dry_run {
        let play = context.play()?;
        let random = std::sync::Arc::clone(&context.seams.random);
        droidless_store::send_data_safety(&play, &app, dir, &*random)?;
    }
    let human = if dry.dry_run {
        format!("Would send play/{DATA_SAFETY} to {app}.")
    } else {
        format!("Sent the data safety form to {app}.")
    };
    context.ui.result(
        &human,
        &json!({
            "packageName": app,
            "file": format!("play/{DATA_SAFETY}"),
            "sha256": sha256,
            "sent": !dry.dry_run,
            "dryRun": dry.dry_run,
        }),
    )
}

/// Prints `findings`; with an error among them, ends in the `listing` stage.
fn refuse_findings(context: &mut Context<'_>, findings: &[Finding], command: &str) -> Result<()> {
    for finding in findings {
        context.ui.message(&line(finding));
    }
    let problems = errors(findings);
    if problems > 0 {
        return Err(Error::new(
            Stage::Listing,
            format!("play/{DATA_SAFETY} has {problems} problem(s)"),
        )
        .with_fix(format!(
            "fix it, then run droidless store data-safety {command} again"
        )));
    }
    Ok(())
}

/// One finding as a line: its severity, its path and its message.
pub(crate) fn line(finding: &Finding) -> String {
    let severity = match finding.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
    };
    format!("{severity}  {}  {}", finding.path, finding.message)
}

#[cfg(test)]
#[path = "store_test.rs"]
mod tests;
