//! `droidless cloud …`.

use std::sync::Arc;

use droidless_cloud::{
    Bootstrap, Cloud, Federation, NewKey, Plan, Step, Wanted, by_hand, invitation,
};
use droidless_core::{Error, Result, Stage};
use droidless_google_auth::{SERVICE_ACCOUNT, ServiceAccountKey};
use droidless_secrets::{Adapter, Entry, EntryName, SecretStore, store_or_rescue};
use droidless_store::provision::invite_checklist;
use serde_json::json;

use super::auth::{self, Account};
use super::users::{WebInvite, account_wide_note, invite_through_console, without_the_app};
use crate::cli::BootstrapArgs;
use crate::context::Context;

/// The cause of every command that needs a Google Cloud login and finds none.
pub(super) const NO_LOGIN: &str = "no Google Cloud login was found";

/// How to give droidless a Cloud login.
pub(super) const LOGIN_HELP: &str = "droidless found no Google Cloud login to make these changes with. Log \
                          in with gcloud auth application-default login, or give an access \
                          token in DROIDLESS_GCLOUD_ACCESS_TOKEN, and run it again.";

/// `droidless cloud bootstrap`: the project, its APIs and the service account, and a key when the
/// store has none for the developer.
///
/// # Errors
///
/// Fails as [`run_bootstrap`] does.
pub(crate) fn bootstrap(context: &mut Context<'_>, args: &BootstrapArgs) -> Result<()> {
    run_bootstrap(context, args, false)
}

/// Plans the bootstrap, shows it, and makes it once confirmed: a new key, made when
/// `always_new_key` or the store has none for the developer, is stored under
/// `DROIDLESS_SERVICE_ACCOUNT@<developer>`. Without a Cloud login, it prints the steps to do by
/// hand.
///
/// # Errors
///
/// Fails in the `usage` stage when no developer is known or a name would be refused; in the
/// `account` stage when there is no Cloud login, Google refuses a step, or the store cannot take
/// the key (which is then saved to a private file the error names); in the `input` stage when it
/// would ask and asking is not allowed.
pub(crate) fn run_bootstrap(
    context: &mut Context<'_>,
    args: &BootstrapArgs,
    always_new_key: bool,
) -> Result<()> {
    let developer = context.require_developer()?.to_owned();
    let name = EntryName::of(SERVICE_ACCOUNT, Some(&developer))?;
    // The entry a new key replaces, which `create` names: its key stays valid at Google.
    let mut replaced = None;
    let wanted = match github_repository(args)? {
        Some((repository, repository_id)) => Wanted::Github {
            repository,
            repository_id,
        },
        None if context.env.no_secret_store() => return Err(closed_store()),
        None => match stored_entry(context, &name)? {
            None => Wanted::Key,
            Some(entry) if always_new_key => {
                replaced = Some(Replaced::of(&entry));
                Wanted::Key
            }
            Some(_) => Wanted::Nothing,
        },
    };
    let request = Bootstrap {
        developer,
        project: args.project_id.clone(),
        parent: args.parent.clone(),
        account_id: args.account_id.clone(),
        wanted,
    };
    let replaced_text = replaced.as_ref().map(replacing);
    let replaces = replaced.as_ref();
    let dry_run = args.dry.dry_run;
    let Some(client) = context.cloud_login()? else {
        return without_login(context, &request, replaces, dry_run);
    };
    let cloud = Cloud::new(client, Arc::clone(&context.seams.sleeper));
    let plan = cloud.plan(&request)?;
    let invite_to = console_invitation(context)?;
    let mut described = describe(&plan, &request.wanted, &name, replaced_text.as_deref());
    if let Some(package) = &invite_to {
        described.push_str(&format!(
            "\nWith the Play Console session, droidless sends the invitation for {package} through Play Console."
        ));
    }
    if dry_run {
        return context.ui.result(
            &described,
            &document(&plan, &[], &to_do(&plan), None, None, replaces, true),
        );
    }
    context.ui.message(&described);
    // Proven before Google makes a key that would then have nowhere to go.
    let store = if request.wanted == Wanted::Key {
        Some(ready_store(context)?)
    } else {
        None
    };
    let changes = plan
        .steps
        .iter()
        .any(|step| !matches!(step.action, "none" | "manual"));
    if let Some(question) = question(&plan, changes, invite_to.as_deref())
        && !context.confirm(&question)?
    {
        return context.ui.result(
            "Nothing was changed.",
            &document(&plan, &[], &to_do(&plan), None, None, replaces, false),
        );
    }
    let applied = match cloud.apply(&request, &plan) {
        Ok(applied) => applied,
        Err(failed) => {
            context.ui.message(&progress(&failed.done, &failed.left));
            return Err(failed.error);
        }
    };
    let stored = match (&applied.key, store) {
        (Some(key), store) => {
            let store = match store {
                Some(store) => store,
                None => context.account_store()?.0,
            };
            if let Err(error) = keep(context, &*store, &name, &plan, key) {
                context.ui.message(&progress(&applied.done, &applied.left));
                return Err(error);
            }
            Some(name.as_str())
        }
        (None, _) => None,
    };
    let mut done = applied.done.clone();
    let mut left = applied.left.clone();
    if let Some(package) = &invite_to {
        match invite(context, &plan, package) {
            Ok(Some(step)) => {
                let by_hand = invitation(&plan.developer, &plan.service_account);
                left.retain(|step| *step != by_hand);
                done.push(step);
            }
            Ok(None) => {}
            Err(error) => {
                context.ui.message(&finished(
                    &plan,
                    &done,
                    &left,
                    applied.federation.as_ref(),
                    stored.map(|name| (name, replaced_text.as_deref())),
                ));
                return Err(error);
            }
        }
    }
    let human = finished(
        &plan,
        &done,
        &left,
        applied.federation.as_ref(),
        stored.map(|name| (name, replaced_text.as_deref())),
    );
    context.ui.result(
        &human,
        &document(
            &plan,
            &done,
            &left,
            applied.federation.as_ref(),
            stored,
            replaces,
            false,
        ),
    )
}

/// The app the Play invitation is sent for through Play Console: the command's app, when a Play
/// Console session is held. With a session but no app, a note says the invitation stays by hand.
///
/// # Errors
///
/// Fails when the session file cannot be read, or the app found is not a package name.
fn console_invitation(context: &mut Context<'_>) -> Result<Option<String>> {
    if context.console_session()?.is_none() {
        return Ok(None);
    }
    if let Some(app) = context.known_app()? {
        return Ok(Some(app.to_owned()));
    }
    context.ui.message(
        "Note: no app is known, so the Play invitation stays by hand; give --app <package> to \
         send it through Play Console",
    );
    Ok(None)
}

/// The one question before the bootstrap changes anything: the Cloud changes, the Play Console
/// invitation for `invite_to` (which grants app permissions), or both; `None` when there is
/// neither.
fn question(plan: &Plan, changes: bool, invite_to: Option<&str>) -> Option<String> {
    let email = &plan.service_account;
    match (changes, invite_to) {
        (false, None) => None,
        (true, None) => Some(format!(
            "Make these changes in the Google Cloud project {}?",
            plan.project
        )),
        (true, Some(package)) => Some(format!(
            "Make these changes in the Google Cloud project {}, then invite {email} to {package} through Play Console, granting it app permissions?",
            plan.project
        )),
        (false, Some(package)) => Some(format!(
            "Invite {email} to {package} through Play Console, granting it app permissions?"
        )),
    }
}

/// Invites the plan's service account to `package` through Play Console (pre-flight 15), and the
/// step that says so. An account listed without permissions for the app keeps the invitation by
/// hand, with a note: `None`.
///
/// # Errors
///
/// As [`invite_through_console`], and as the session does when it opens.
fn invite(context: &mut Context<'_>, plan: &Plan, package: &str) -> Result<Option<Step>> {
    let step = invite_checklist(Some(&plan.developer));
    let mut console = context.console(&step)?;
    let email = &plan.service_account;
    let found = invite_through_console(&mut *console, email, package, false)?;
    let (action, subject) = match found {
        WebInvite::Already => ("none", format!("invitation of {email} to {package}")),
        WebInvite::AccountWide => {
            context
                .ui
                .message(&format!("Note: {}", account_wide_note(email, package)));
            (
                "none",
                format!("invitation of {email} (account-wide permissions)"),
            )
        }
        WebInvite::WithoutTheApp => {
            let refusal = without_the_app(&plan.developer, email, package);
            context.ui.message(&format!(
                "Note: {}; the invitation stays by hand: {}",
                refusal.cause(),
                refusal.fix().unwrap_or_default()
            ));
            return Ok(None);
        }
        WebInvite::Sent | WebInvite::Would => ("invite", format!("{email} to {package}")),
    };
    Ok(Some(Step {
        area: "cloud",
        action,
        subject,
        details: String::from("through Play Console"),
        web: true,
        checked: true,
    }))
}

/// The developer's service account entry, from the entries' metadata alone.
fn stored_entry(context: &Context<'_>, name: &EntryName) -> Result<Option<Entry>> {
    let (store, _) = context.account_store()?;
    Ok(store.list()?.into_iter().find(|entry| &entry.name == name))
}

/// The repository of `--github` and its `--github-repository-id`, or `None` without either.
///
/// # Errors
///
/// Fails in the `usage` stage when only one is given, which clap refuses before this runs.
fn github_repository(args: &BootstrapArgs) -> Result<Option<(String, u64)>> {
    match (&args.github, args.github_repository_id) {
        (Some(repository), Some(id)) => Ok(Some((repository.clone(), id))),
        (None, None) => Ok(None),
        _ => Err(Error::new(
            Stage::Usage,
            "--github and --github-repository-id go together",
        )
        .with_fix("give both, or neither")),
    }
}

/// The refusal of a bootstrap that would store a key where droidless may not open the store.
fn closed_store() -> Error {
    Error::new(
        Stage::Account,
        "the secret store is closed here (DROIDLESS_NO_SECRET_STORE=1)",
    )
    .with_fix(
        "run it where droidless may open the store, or use droidless cloud bootstrap --github \
         <OWNER/REPO> --github-repository-id <ID>",
    )
}

/// The entry a new key replaces, as its metadata names it: `replaces` in `--json`.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Replaced {
    key_id: Option<String>,
    r#type: Option<String>,
}

impl Replaced {
    fn of(old: &Entry) -> Self {
        let field = |key: &str| old.metadata.fields.get(key).cloned();
        Self {
            key_id: field("keyId"),
            r#type: field("type"),
        }
    }
}

/// What a new key does to the entry it replaces, as the plan and the result say it.
fn replacing(old: &Replaced) -> String {
    if old.r#type.as_deref() == Some("external_account") {
        return String::from("replacing the stored workload identity file");
    }
    match &old.key_id {
        Some(key_id) => format!(
            "replacing the stored key {key_id}, which stays valid at Google until you delete it"
        ),
        None => String::from(
            "replacing the stored key, which stays valid at Google until you delete it",
        ),
    }
}

/// The store, proven able to take a key: the vault is opened (its passphrase is asked here, once),
/// any other store answers its probe.
fn ready_store(context: &Context<'_>) -> Result<Arc<dyn SecretStore>> {
    let (store, choice) = context.account_store()?;
    if choice.adapter == Adapter::Vault {
        context
            .vault()
            .and_then(|vault| vault.data_key())
            .map(drop)
            .map_err(|error| error.restaged(Stage::Config, Stage::Account))?;
    } else {
        store.probe()?;
    }
    Ok(store)
}

/// Stores the new key as the developer's service account, or saves it to a private file.
fn keep(
    context: &Context<'_>,
    store: &dyn SecretStore,
    name: &EntryName,
    plan: &Plan,
    key: &NewKey,
) -> Result<()> {
    let account = match ServiceAccountKey::parse(&key.json) {
        Ok(parsed) => Account::of_key(&parsed),
        // Google's own file should parse; if not, the key is still kept, with what the plan knows.
        Err(_) => Account {
            client_email: Some(plan.service_account.clone()),
            key_id: Some(key.id.clone()),
            project_id: Some(plan.project.clone()),
            kind: "service_account",
        },
    };
    let entry = auth::account_entry(context, name, &plan.developer, &account);
    store_or_rescue(
        store,
        &entry,
        &key.json,
        &context.dirs,
        &*context.seams.random,
    )
    .map_err(|error| error.restaged(Stage::Config, Stage::Account))
}

/// No Cloud login: every step by hand, and how to give a login.
fn without_login(
    context: &mut Context<'_>,
    request: &Bootstrap,
    replaces: Option<&Replaced>,
    dry_run: bool,
) -> Result<()> {
    let plan = by_hand(request)?;
    let mut text = format!(
        "The steps for the Google Cloud project {}, by hand:\n{}\n{LOGIN_HELP}",
        plan.project,
        steps(&plan.steps)
    );
    if request.wanted == Wanted::Key {
        text.push_str(
            "\nOnce the key file is made by hand, droidless auth service-account import --file \
             <key.json> stores it.",
        );
    }
    if dry_run {
        return context.ui.result(
            &text,
            &document(&plan, &[], &to_do(&plan), None, None, replaces, true),
        );
    }
    context.ui.message(&text);
    Err(Error::new(Stage::Account, NO_LOGIN)
        .with_fix("do the steps above by hand, or log in and run it again"))
}

/// The steps that are still to do: all but the ones Google already has.
fn to_do(plan: &Plan) -> Vec<Step> {
    plan.steps
        .iter()
        .filter(|step| step.action != "none")
        .cloned()
        .collect()
}

/// The plan as a person reads it.
fn describe(plan: &Plan, wanted: &Wanted, name: &EntryName, replaced: Option<&str>) -> String {
    let mut text = format!(
        "The plan for the Google Cloud project {}:\n{}",
        plan.project,
        steps(&plan.steps)
    );
    if *wanted == Wanted::Key {
        text.push_str(&format!(
            "\nA new key will be made and stored as {}{}.",
            name.as_str(),
            after_comma(replaced)
        ));
    }
    text
}

/// `, <what>`, or nothing.
fn after_comma(what: Option<&str>) -> String {
    what.map_or_else(String::new, |what| format!(", {what}"))
}

/// What `apply` did and what is left, when it stopped.
fn progress(done: &[Step], left: &[Step]) -> String {
    let none = String::from("  nothing");
    let listed = |list: &[Step]| {
        if list.is_empty() {
            none.clone()
        } else {
            steps(list)
        }
    };
    format!("Done:\n{}\nLeft:\n{}", listed(done), listed(left))
}

/// What a finished bootstrap reports: what it did, the key it stored and what that replaced, the
/// CI variables, and the steps left by hand.
fn finished(
    plan: &Plan,
    done: &[Step],
    left: &[Step],
    federation: Option<&Federation>,
    stored: Option<(&str, Option<&str>)>,
) -> String {
    let mut parts = vec![if done.is_empty() {
        format!(
            "Nothing needed to change in the Google Cloud project {}.",
            plan.project
        )
    } else {
        format!("Done:\n{}", steps(done))
    }];
    if let Some((name, replaced)) = stored {
        parts.push(format!(
            "Stored the new key as {name}{}.",
            after_comma(replaced)
        ));
    }
    if let Some(federation) = federation {
        parts.push(format!(
            "Give these to the GitHub workflow:\nDROIDLESS_WIF_PROVIDER={}\nDROIDLESS_WIF_SERVICE_ACCOUNT={}",
            federation.provider, federation.service_account
        ));
    }
    if !left.is_empty() {
        parts.push(format!("Left to do by hand:\n{}", steps(left)));
    }
    parts.join("\n")
}

/// One line per step, a manual step's instructions under it.
fn steps(list: &[Step]) -> String {
    list.iter().map(line).collect::<Vec<_>>().join("\n")
}

fn line(step: &Step) -> String {
    match step.action {
        "none" if step.subject == "apis" => String::from("  = apis enabled"),
        "none" => format!("  = {} exists", step.subject),
        "manual" => format!(
            "  ! {} [{}by hand]\n      {}",
            step.subject,
            if step.web { "web, " } else { "" },
            step.details
        ),
        action => {
            // A subject that starts with its action, as `grant owner/repo` does, says it once.
            let what = if step.subject.starts_with(&format!("{action} ")) {
                step.subject.clone()
            } else {
                format!("{action} {}", step.subject)
            };
            if step.details.is_empty() {
                format!("  + {what}")
            } else {
                format!("  + {what} ({})", step.details)
            }
        }
    }
}

/// The JSON document of a bootstrap.
fn document(
    plan: &Plan,
    done: &[Step],
    left: &[Step],
    federation: Option<&Federation>,
    stored: Option<&str>,
    replaces: Option<&Replaced>,
    dry_run: bool,
) -> serde_json::Value {
    json!({
        "developer": plan.developer,
        "done": done,
        "dryRun": dry_run,
        "federation": federation,
        "left": left,
        "plan": plan,
        "replaces": replaces,
        "stored": stored,
    })
}

#[cfg(test)]
#[path = "cloud_test.rs"]
mod tests;
