//! `droidless cloud …`.

use std::sync::Arc;

use droidless_cloud::{Bootstrap, Cloud, Federation, NewKey, Plan, Step, Wanted, by_hand};
use droidless_core::{Error, Result, Stage};
use droidless_google_auth::{SERVICE_ACCOUNT, ServiceAccountKey};
use droidless_secrets::{Adapter, EntryName, SecretStore, store_or_rescue};
use serde_json::json;

use super::auth::{self, Account};
use crate::cli::BootstrapArgs;
use crate::context::Context;

/// The cause of every command that needs a Google Cloud login and finds none.
pub(super) const NO_LOGIN: &str = "no Google Cloud login was found";

/// How to give droidless a Cloud login.
const LOGIN_HELP: &str = "droidless found no Google Cloud login to make these changes with. Log \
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
    let wanted = match &args.github {
        Some(repository) => Wanted::Github {
            repository: repository.clone(),
        },
        None if always_new_key || !has_entry(context, &name)? => Wanted::Key,
        None => Wanted::Nothing,
    };
    let request = Bootstrap {
        developer,
        project: args.project_id.clone(),
        parent: args.parent.clone(),
        account_id: args.account_id.clone(),
        wanted,
    };
    let dry_run = args.dry.dry_run;
    let Some(client) = context.cloud_login()? else {
        return without_login(context, &request, dry_run);
    };
    let cloud = Cloud::new(client, Arc::clone(&context.seams.sleeper));
    let plan = cloud.plan(&request)?;
    let described = describe(&plan, &request.wanted, &name);
    if dry_run {
        return context.ui.result(
            &described,
            &document(&plan, &[], &to_do(&plan), None, None, true),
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
    if changes
        && !context.confirm(&format!(
            "Make these changes in the Google Cloud project {}?",
            plan.project
        ))?
    {
        return context.ui.result(
            "Nothing was changed.",
            &document(&plan, &[], &to_do(&plan), None, None, false),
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
    let human = finished(
        &plan,
        &applied.done,
        &applied.left,
        applied.federation.as_ref(),
        stored,
    );
    context.ui.result(
        &human,
        &document(
            &plan,
            &applied.done,
            &applied.left,
            applied.federation.as_ref(),
            stored,
            false,
        ),
    )
}

/// Whether the store holds the developer's service account, from the entries' metadata alone.
fn has_entry(context: &Context<'_>, name: &EntryName) -> Result<bool> {
    let (store, _) = context.account_store()?;
    Ok(store.list()?.iter().any(|entry| &entry.name == name))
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
fn without_login(context: &mut Context<'_>, request: &Bootstrap, dry_run: bool) -> Result<()> {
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
            &document(&plan, &[], &to_do(&plan), None, None, true),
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
fn describe(plan: &Plan, wanted: &Wanted, name: &EntryName) -> String {
    let mut text = format!(
        "The plan for the Google Cloud project {}:\n{}",
        plan.project,
        steps(&plan.steps)
    );
    if *wanted == Wanted::Key {
        text.push_str(&format!(
            "\nA new key will be made and stored as {}.",
            name.as_str()
        ));
    }
    text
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

/// What a finished bootstrap reports: what it did, the key it stored, the CI variables, and the
/// steps left by hand.
fn finished(
    plan: &Plan,
    done: &[Step],
    left: &[Step],
    federation: Option<&Federation>,
    stored: Option<&str>,
) -> String {
    let mut parts = vec![if done.is_empty() {
        format!(
            "Nothing needed to change in the Google Cloud project {}.",
            plan.project
        )
    } else {
        format!("Done:\n{}", steps(done))
    }];
    if let Some(name) = stored {
        parts.push(format!("Stored the new key as {name}."));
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
    dry_run: bool,
) -> serde_json::Value {
    json!({
        "developer": plan.developer,
        "done": done,
        "dryRun": dry_run,
        "federation": federation,
        "left": left,
        "plan": plan,
        "stored": stored,
    })
}

#[cfg(test)]
#[path = "cloud_test.rs"]
mod tests;
