//! `droidless provision …`: what the account lacks for a project.

use std::collections::BTreeSet;
use std::sync::Arc;

use droidless_console::{
    Console, ConsoleTrack, ConsoleWebParts, CreateApp, CreateEmailList, EmailList, Invitation,
    InviteAccount, TrackLists, WebOptions, app_id, app_summaries, console_tracks, email_lists,
    write_verified,
};
use droidless_core::{Error, Result, Stage};
use droidless_manifest::{Finding, Parts, PlayDir, ProjectFile, WebPart, errors, load_for};
use droidless_play::Play;
use droidless_store::provision::{
    Applied, ApplyOptions, ConsoleSeen, CredentialSeen, DeclarationsSeen, Failed, Observed,
    ProvisionPlan, TesterList, TestersSeen, app_content_checklist, apply as apply_steps,
    invite_checklist, observe_play, plan as plan_provision, testers_seen, with_console,
};
use droidless_store::{PushOptions, Pushed};

use super::apps::{NewApp, create_op, create_question, prepare_new, set_new_language};
use super::store::{findings_of, line, resolve_logins};
use super::users::{
    WebInvite, account_wide_note, api_account_email, invite_through_console, without_the_app,
};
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
/// reads the account again and does the rest without asking twice. After the API's steps, the
/// session saves the declarations `play/app.yml` declares and puts an email list of the internal
/// testers on the internal track; without a session those steps stay checklists.
/// `--dry-run` asks nothing and sends nothing; with a session it reads the Play Console, as
/// `store push --dry-run` does, so it counts the steps the session would do.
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
    let mut found = read(context)?;
    if let Some(pending) = pending_web(context, args, op, &found)? {
        return web_then_apply(context, args, found, pending);
    }
    refuse_blocker(context, &found.plan)?;
    let work = console_work(context, args, &mut found, None)?;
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
    run_steps(context, args, found, work)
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

/// Does the plan's steps, the API's first, then the Play Console's in `work` (the declarations,
/// then the internal testers), prints what was done and fails with the step that failed.
fn run_steps(
    context: &mut Context<'_>,
    args: &ProvisionApplyArgs,
    found: Read,
    work: Option<ConsoleWork>,
) -> Result<()> {
    let options = ApplyOptions {
        commit: args.commit.options(),
        workers: context.seams.media_workers,
    };
    let random = Arc::clone(&context.seams.random);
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
    if let Some(mut work) = work
        && applied.failed.is_none()
    {
        let target = Target {
            client: &client,
            package: &found.app,
            local: found.local.as_ref(),
        };
        run_console(context, args, &target, &mut work, &mut applied);
    }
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
/// Console, the API account's address, and what comes first.
struct PendingWeb {
    console: Box<dyn Console>,
    email: String,
    first: WebFirst,
}

/// What `provision apply` does in Play Console before the API apply.
enum WebFirst {
    /// The developer lists the app and the users read does not list the account: invite it.
    Invite,
    /// The developer lacks the app: create it, then the access step as the users read found it
    /// before the question.
    Create {
        create: PendingCreate,
        access: AccessAfterCreate,
    },
}

/// The access step once the app is created, from the users read before the question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AccessAfterCreate {
    /// The account is not listed: invite it.
    Invite,
    /// The account is listed with account-wide permissions, taken to cover the new app.
    AccountWide,
    /// The account is listed without permissions for the app: the step stays by hand, and
    /// droidless stops after the create (exit 24).
    ByHand,
}

/// What to create.
struct PendingCreate {
    op: CreateApp,
    name: String,
    language: String,
}

/// The `access` and `app` web steps, when they can run (pre-flight 15): the app step blocks, it
/// is not a dry run, and a session is held. Opens the Console, reads the developer's apps and
/// where the API account stands among its users, before any question.
/// - With the package listed, the step is the invitation of the account, unless the users read
///   lists it already (for the app, account-wide, or without the app: a note says which, and the
///   access step stays as the plan shows it).
/// - Without it, the app is created first when `--name`, `--language` and `--accept` are given
///   (the create form is checked and the declarations' links printed); an account listed without
///   the app does not stop the create, since nobody can grant an app that does not exist yet.
/// - Else the steps stay checklists.
///
/// It changes nothing.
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
    let developer = console.developer().to_owned();
    let package = &found.app;
    let listed = app_summaries(&mut *console)?
        .iter()
        .any(|summary| summary.package == *package);
    if listed {
        let note = match invite_through_console(&mut *console, &email, package, true)? {
            WebInvite::Would | WebInvite::Sent => {
                return Ok(Some(PendingWeb {
                    console,
                    email,
                    first: WebFirst::Invite,
                }));
            }
            WebInvite::Already => format!(
                "{email} already has access to {package} in Play Console; Google says a new grant can take a while to reach the API"
            ),
            WebInvite::AccountWide => account_wide_note(&email, package),
            WebInvite::WithoutTheApp => by_hand_note(&developer, &email, package),
        };
        context.ui.message(&format!("Note: {note}"));
        return Ok(None);
    }
    let (Some(op), Some(name), Some(language)) = (op, &args.name, &args.language) else {
        context.ui.message(&format!(
            "Note: {package} is not among the developer's apps in Play Console; without --name, --language and --accept the app step stays a checklist"
        ));
        return Ok(None);
    };
    let access = match InviteAccount::new(&email, package).read_before_create(&mut *console)? {
        Invitation::NotListed | Invitation::ListedForTheApp => AccessAfterCreate::Invite,
        Invitation::ListedAccountWide => AccessAfterCreate::AccountWide,
        Invitation::ListedWithoutTheApp => AccessAfterCreate::ByHand,
    };
    let new = NewApp {
        package,
        name,
        language,
    };
    prepare_new(context, &mut *console, &op, &new)?;
    Ok(Some(PendingWeb {
        console,
        email,
        first: WebFirst::Create {
            create: PendingCreate {
                op,
                name: name.clone(),
                language: language.clone(),
            },
            access,
        },
    }))
}

/// The note, or the cause, for an account listed without permissions for the app: the access
/// step stays by hand, with its checklist.
fn by_hand_note(developer: &str, email: &str, package: &str) -> String {
    let refusal = without_the_app(developer, email, package);
    format!(
        "{}; the access step stays by hand: {}",
        refusal.cause(),
        refusal.fix().unwrap_or_default()
    )
}

/// The line that says what Play Console does first, and the one question that covers it.
fn first_and_question(
    first: &WebFirst,
    email: &str,
    package: &str,
    developer: &str,
) -> (String, String) {
    let again = "then the plan is made again and applied";
    match first {
        WebFirst::Invite => (
            format!("First: access  invite  {email} [web], through Play Console; {again}"),
            format!(
                "Invite {email} to {package} through Play Console, then apply the plan to {package}?"
            ),
        ),
        WebFirst::Create { create, access } => {
            let new = NewApp {
                package,
                name: &create.name,
                language: &create.language,
            };
            let asked = create_question(&new, developer);
            match access {
                AccessAfterCreate::Invite => (
                    format!(
                        "First: app  create  {package} [web], then access  invite  {email} [web], through Play Console; {again}"
                    ),
                    format!(
                        "{asked} Then invite {email} to it through Play Console and apply the plan to {package}?"
                    ),
                ),
                AccessAfterCreate::AccountWide => (
                    format!(
                        "First: app  create  {package} [web], through Play Console ({email} has account-wide permissions); {again}"
                    ),
                    format!("{asked} Then apply the plan to {package}?"),
                ),
                AccessAfterCreate::ByHand => (
                    format!(
                        "First: app  create  {package} [web], through Play Console; then droidless stops, as the access step stays by hand: {}",
                        by_hand_note(developer, email, package)
                    ),
                    asked,
                ),
            }
        }
    }
}

/// An error after the app was created: it names the app and how the rest, the default language
/// included, is finished.
fn after_create(error: &Error, package: &str, app_id: &str, language: &str) -> Error {
    let finish = format!(
        "then run droidless provision apply again, which finishes the rest, the default language included (or droidless apps update --app {package} --default-language {language})"
    );
    let fix = match error.fix() {
        Some(fix) => format!("{fix}; {finish}"),
        None => finish,
    };
    Error::new(
        error.stage(),
        format!(
            "created {package} as Console app {app_id}, but its default language is not set yet: {}",
            error.cause()
        ),
    )
    .with_fix(fix)
}

/// Invites the account through `console`, says what was done, and refuses an account listed
/// without permissions for the app (exit 24).
fn invite_now(
    context: &mut Context<'_>,
    console: &mut dyn Console,
    email: &str,
    package: &str,
) -> Result<()> {
    let developer = console.developer().to_owned();
    let said = match invite_through_console(console, email, package, false)? {
        WebInvite::Sent | WebInvite::Would => {
            format!("Invited {email} to {package} through Play Console.")
        }
        WebInvite::Already => format!(
            "Note: {email} already has access to {package} in Play Console; nothing was sent."
        ),
        WebInvite::AccountWide => format!("Note: {}", account_wide_note(email, package)),
        WebInvite::WithoutTheApp => return Err(without_the_app(&developer, email, package)),
    };
    context.ui.message(&said);
    Ok(())
}

/// Asks the one question, which covers creating the app and inviting the API account; then
/// creates the app, invites the account, sets the new app's language, reads the account again and
/// applies the rest of the plan without asking again. After a create, an account listed without
/// the app stops it (exit 24) before the language and the API apply; any error then names the app
/// created and how to finish.
fn web_then_apply(
    context: &mut Context<'_>,
    args: &ProvisionApplyArgs,
    found: Read,
    pending: PendingWeb,
) -> Result<()> {
    let PendingWeb {
        mut console,
        email,
        first,
    } = pending;
    let package = found.app.clone();
    let developer = console.developer().to_owned();
    let (line, question) = first_and_question(&first, &email, &package, &developer);
    context
        .ui
        .message(&format!("{}\n{line}", human(&found.plan)));
    if !context.confirm(&question)? {
        drop(console);
        let unsent = Applied::unsent(found.plan, false);
        return context.ui.result("Nothing was applied.", &unsent);
    }
    match &first {
        WebFirst::Invite => invite_now(context, &mut *console, &email, &package)?,
        WebFirst::Create { create, access } => {
            let app_id = create.op.create(&mut *console, &package, &create.name)?;
            context
                .ui
                .message(&format!("Created {package} as Console app {app_id}."));
            let invited = match access {
                AccessAfterCreate::Invite => invite_now(context, &mut *console, &email, &package),
                AccessAfterCreate::AccountWide => {
                    context
                        .ui
                        .message(&format!("Note: {}", account_wide_note(&email, &package)));
                    Ok(())
                }
                AccessAfterCreate::ByHand => Err(without_the_app(&developer, &email, &package)),
            };
            invited.map_err(|error| after_create(&error, &package, &app_id, &create.language))?;
            let new = NewApp {
                package: &package,
                name: &create.name,
                language: &create.language,
            };
            set_new_language(context, &new, &app_id)?;
        }
    }
    let mut found = read(context)?;
    refuse_blocker(context, &found.plan)?;
    let work = console_work(context, args, &mut found, Some(console))?;
    if found.plan.to_do().is_empty() {
        let text = human(&found.plan);
        let unsent = Applied::unsent(found.plan, false);
        return context.ui.result(&text, &unsent);
    }
    context.ui.message(&human(&found.plan));
    run_steps(context, args, found, work)
}

/// The Play Console steps after the API's, as read before the question (pre-flight 15): the
/// session, whether the declarations send, and the internal testers' list.
struct ConsoleWork {
    web: ConsoleWebParts,
    /// Whether `play/app.yml` declares a change the session saves.
    declarations: bool,
    testers: Option<TestersWork>,
}

/// The internal testers against the developer's email lists and the internal track's.
struct TestersWork {
    /// The app's Console ID.
    app: String,
    track: ConsoleTrack,
    lists: Vec<EmailList>,
    /// The addresses `droidless.yml` names, lowercased, sorted, without repeats.
    addresses: Vec<String>,
    seen: TestersSeen,
}

/// What the API steps worked on, which the declarations' push needs again.
struct Target<'a> {
    client: &'a Play,
    package: &'a str,
    local: Option<&'a PlayDir>,
}

/// The internal track's name, which the Console's tracks read gives it.
const INTERNAL: &str = "internal";

/// The internal testers `droidless.yml` names; empty when it names none.
fn internal_testers(project: Option<&ProjectFile>) -> Vec<String> {
    project
        .and_then(|file| file.testing.as_ref())
        .and_then(|testing| testing.internal.as_ref())
        .and_then(|internal| internal.testers.clone())
        .unwrap_or_default()
}

/// `addresses` lowercased, sorted, without repeats: how a list's addresses compare.
fn normalized<'a>(addresses: impl Iterator<Item = &'a String>) -> Vec<String> {
    let set: BTreeSet<String> = addresses.map(|address| address.to_lowercase()).collect();
    set.into_iter().collect()
}

/// The Play Console steps after the API's, read before the question (pre-flight 15): with a
/// session, the declarations `play/app.yml` declares are compared with the Console's (the logins
/// a write adds have their passwords looked up), and the internal testers with the developer's
/// email lists; the plan's steps then say what the session does. It reads through `console`, or
/// a session it opens; a session that turns out gone counts as none (a note, as in `store push`).
/// A dry run reads as `store push --dry-run` does, and looks up no password. Without a session,
/// with a blocker, or with nothing to drive, the steps stay checklists.
///
/// # Errors
///
/// Fails as the Console's reads and the password lookups do.
fn console_work(
    context: &mut Context<'_>,
    args: &ProvisionApplyArgs,
    found: &mut Read,
    console: Option<Box<dyn Console>>,
) -> Result<Option<ConsoleWork>> {
    if !found.plan.blockers.is_empty() {
        return Ok(None);
    }
    let Some(client) = found.client.as_ref() else {
        return Ok(None);
    };
    let declared = found.local.as_ref().filter(|dir| {
        dir.app
            .as_ref()
            .is_some_and(|app| app.declarations.is_some())
    });
    let testers = internal_testers(found.project.as_ref());
    let mut what = Vec::new();
    if declared.is_some() {
        what.push("the declarations");
    }
    if !testers.is_empty() {
        what.push("the internal testers");
    }
    if what.is_empty() {
        return Ok(None);
    }
    let developer = context.developer()?.map(str::to_owned);
    let console = match console {
        Some(console) => console,
        None => {
            let left = format!("{} stay checklists", what.join(" and "));
            if context.console_session()?.is_none() {
                context.ui.message(&format!(
                    "Note: no Play Console session, so {left}; run droidless auth login"
                ));
                return Ok(None);
            }
            match context.console(&app_content_checklist(developer.as_deref())) {
                Ok(console) => console,
                Err(error) if error.stage() == Stage::WebSession => {
                    context.ui.message(&format!(
                        "Note: {}, so {left}; run droidless auth login",
                        error.cause()
                    ));
                    return Ok(None);
                }
                Err(error) => return Err(error),
            }
        }
    };
    let mut web = ConsoleWebParts::new(console, WebOptions::default()).with_tag_cache(
        context.dirs.cache.clone(),
        Arc::clone(&context.seams.random),
    );
    let mut seen = ConsoleSeen::default();
    let mut sends = false;
    if let Some(local) = declared {
        let target = Target {
            client,
            package: &found.app,
            local: Some(local),
        };
        let read = push_declarations(context, args, &target, &mut web, true)?;
        sends = !read.plan.web_changes.is_empty();
        if sends && !args.dry.dry_run {
            let parts = declarations_part()?;
            resolve_logins(context, &mut web, &found.app, &parts, local.app.as_ref())?;
        }
        seen.declarations = Some(DeclarationsSeen {
            writes: read.plan.web_changes.len(),
            by_hand: read.plan.by_hand,
        });
    }
    let testers = if testers.is_empty() {
        None
    } else {
        let read = read_testers(web.console(), &found.app, &testers)?;
        if read.is_none() {
            context.ui.message(&format!(
                "Note: the Console's tracks of {} have no internal track, so the internal testers stay a checklist",
                found.app
            ));
        }
        read
    };
    seen.internal_testers = testers.as_ref().map(|work| work.seen.clone());
    with_console(&mut found.plan, developer.as_deref(), &seen);
    Ok(Some(ConsoleWork {
        web,
        declarations: sends,
        testers,
    }))
}

/// The declarations part alone, as `store push --only declarations` selects it.
fn declarations_part() -> Result<Parts> {
    Parts::only(&[WebPart::Declarations.as_str().to_owned()])
}

/// `store push --only declarations` through `web`: under `dry_run` it reads and plans only; else
/// it writes each change, read back. The one question of `provision apply` covers it.
///
/// # Errors
///
/// As `store push` does.
fn push_declarations(
    context: &Context<'_>,
    args: &ProvisionApplyArgs,
    target: &Target<'_>,
    web: &mut ConsoleWebParts,
    dry_run: bool,
) -> Result<Pushed> {
    let Some(local) = target.local else {
        return Err(Error::new(
            Stage::Run,
            "provision apply planned the declarations without play/",
        )
        .with_fix("report this as a bug"));
    };
    let options = PushOptions {
        parts: declarations_part()?,
        prune: false,
        dry_run,
        commit: args.commit.options(),
        workers: context.seams.media_workers,
    };
    let random = Arc::clone(&context.seams.random);
    droidless_store::push(
        target.client,
        target.package,
        local,
        &options,
        &mut |_| Ok(true),
        &*random,
        Some(web),
    )
}

/// The internal testers `wanted` against the developer's email lists and those on the internal
/// track, decided by [`testers_seen`]; `None` when the Console's tracks of the app hold no internal
/// track, so the step stays its checklist.
///
/// # Errors
///
/// Fails as the Console's reads do.
fn read_testers(
    console: &mut dyn Console,
    package: &str,
    wanted: &[String],
) -> Result<Option<TestersWork>> {
    let app = app_id(console, package)?;
    let Some(track) = console_tracks(console, &app)?
        .into_iter()
        .find(|track| track.name == INTERNAL)
    else {
        return Ok(None);
    };
    let lists = email_lists(console)?;
    let read: Vec<TesterList> = lists
        .iter()
        .map(|list| TesterList {
            id: list.id.clone(),
            name: list.name.clone(),
            addresses: list.addresses.clone(),
        })
        .collect();
    let seen = testers_seen(package, wanted, &read, &track.lists);
    let addresses = normalized(wanted.iter());
    Ok(Some(TestersWork {
        app,
        track,
        lists,
        addresses,
        seen,
    }))
}

/// Does the Play Console steps of `work` after the API's, the declarations first, then the
/// internal testers, and records each in `applied`: done, or the failure that stops the rest.
fn run_console(
    context: &Context<'_>,
    args: &ProvisionApplyArgs,
    target: &Target<'_>,
    work: &mut ConsoleWork,
    applied: &mut Applied,
) {
    if work.declarations {
        let pushed = push_declarations(context, args, target, &mut work.web, false);
        if !record(applied, "declarations", None, pushed.map(|_| ())) {
            return;
        }
    }
    if let Some(testers) = &work.testers {
        let put = put_testers(work.web.console(), testers);
        record(applied, "testing", Some("internal testers"), put);
    }
}

/// Moves the step left in `area` (about `subject`, when given) to done, or to failed with
/// `outcome`'s error; whether it was done. A step not left is not done here.
fn record(applied: &mut Applied, area: &str, subject: Option<&str>, outcome: Result<()>) -> bool {
    let Some(at) = applied.left.iter().position(|step| {
        step.area == area
            && subject.is_none_or(|subject| step.subject == subject)
            && matches!(step.action, "create" | "add" | "send")
    }) else {
        return true;
    };
    let step = applied.left.remove(at);
    match outcome {
        Ok(()) => {
            applied.done.push(step);
            true
        }
        Err(source) => {
            applied.failed = Some(Failed {
                step,
                error: source.to_string(),
                source,
            });
            false
        }
    }
}

/// Creates droidless's email list when the testers need it, then puts the list on the internal
/// track; each write is read back. A failure after the create names the list created (D10).
///
/// # Errors
///
/// As the Console's writes and reads do: exit 25 on a form droidless does not know, 26 when a
/// write reads back otherwise.
fn put_testers(console: &mut dyn Console, work: &TestersWork) -> Result<()> {
    let name = match &work.seen {
        TestersSeen::Put { id, .. } => return put_on_track(console, work, id, work.lists.clone()),
        TestersSeen::Create { name, .. } => name,
        TestersSeen::Held | TestersSeen::ByHand(_) => return Ok(()),
    };
    let op = CreateEmailList::new(name, &work.addresses, &work.track.id);
    write_verified(&op, console, &work.app, &op.wanted())?;
    created_list_on_track(console, work, name).map_err(|error| {
        let mut told = Error::new(
            error.stage(),
            format!("created the email list {name}, but {}", error.cause()),
        );
        if let Some(fix) = error.fix() {
            told = told.with_fix(fix);
        }
        told
    })
}

/// Puts the email list `name`, just created, on the internal track: the lists are read again for
/// its ID.
fn created_list_on_track(console: &mut dyn Console, work: &TestersWork, name: &str) -> Result<()> {
    let lists = email_lists(console)?;
    let id = lists
        .iter()
        .find(|list| list.name == name && !work.lists.iter().any(|old| old.id == list.id))
        .map(|list| list.id.clone())
        .ok_or_else(|| {
            Error::new(
                Stage::ConsoleShape,
                format!("the Console's email lists do not hold {name}"),
            )
            .with_fix("check the list in Play Console, then run droidless provision apply again")
        })?;
    put_on_track(console, work, &id, lists)
}

/// Puts the email list `id`, one of `lists`, on the internal track and reads it back.
fn put_on_track(
    console: &mut dyn Console,
    work: &TestersWork,
    id: &str,
    lists: Vec<EmailList>,
) -> Result<()> {
    let mut want = work.track.lists.clone();
    want.push(id.to_owned());
    want.sort();
    want.dedup();
    let op = TrackLists::new(work.track.clone(), lists);
    write_verified(&op, console, &work.app, &want)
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
