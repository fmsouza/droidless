//! `droidless auth …`.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use droidless_cloud::Cloud;
use droidless_core::{Error, Result, Secret, Stage, fs, rfc3339};
use droidless_google_auth::{
    ExternalAccount, ExternalAccountSource, SERVICE_ACCOUNT, ServiceAccountKey,
    ServiceAccountSource, TokenSource,
};
use droidless_secrets::{Entry, EntryName, Kind, Metadata, VALUE_MAX};
use serde_json::json;

use super::{cloud, secrets};
use crate::cli::{BootstrapArgs, SaImportArgs, SaRevokeArgs};
use crate::context::Context;

/// The Cloud console's page of a project's service accounts, where a key is deleted by hand.
const KEYS_PAGE: &str = "https://console.cloud.google.com/iam-admin/serviceaccounts";

/// The scope the import asks one token for, to know that Google accepts the key.
const ANDROID_PUBLISHER: &str = "https://www.googleapis.com/auth/androidpublisher";

/// What the key file says about the account; each is absent from a workload identity file.
#[derive(Default)]
pub(super) struct Account {
    pub(super) client_email: Option<String>,
    pub(super) key_id: Option<String>,
    pub(super) project_id: Option<String>,
    pub(super) kind: &'static str,
}

impl Account {
    /// What a service account key says about its account.
    pub(super) fn of_key(key: &ServiceAccountKey) -> Self {
        Self {
            client_email: Some(key.client_email.clone()),
            key_id: Some(key.private_key_id.clone()),
            project_id: key.project_id.clone(),
            kind: "service_account",
        }
    }
}

/// The developer's service account entry `name`, with what is known of `account` as its fields.
pub(super) fn account_entry(
    context: &Context<'_>,
    name: &EntryName,
    developer: &str,
    account: &Account,
) -> Entry {
    let mut fields = BTreeMap::new();
    for (key, value) in [
        ("clientEmail", &account.client_email),
        ("keyId", &account.key_id),
        ("projectId", &account.project_id),
    ] {
        if let Some(value) = value {
            fields.insert(key.to_owned(), value.clone());
        }
    }
    fields.insert("type".to_owned(), account.kind.to_owned());
    Entry {
        name: name.clone(),
        metadata: Metadata {
            kind: Kind::ServiceAccount,
            developer: Some(developer.to_owned()),
            created: secrets::now(context),
            expires: None,
            fields,
        },
    }
}

/// `droidless auth service-account import`: stores a key file as the developer's service account,
/// after Google has accepted it.
///
/// # Errors
///
/// Fails in the `usage` stage when no developer is known, in the `config` stage when the file is
/// not a key droidless uses, in the `account` stage when Google refuses it or the store cannot
/// keep it.
pub(crate) fn import(context: &mut Context<'_>, args: &SaImportArgs) -> Result<()> {
    let developer = context.require_developer()?.to_owned();
    let name = EntryName::of(SERVICE_ACCOUNT, Some(&developer))?;
    let secret = fs::read_secret(&args.file, VALUE_MAX)?;
    let (account, source) = open(context, &args.file, &secret)?;
    let verify = !args.no_verify && !args.dry.dry_run;
    if verify {
        source.token(&[ANDROID_PUBLISHER])?;
    }
    let entry = account_entry(context, &name, &developer, &account);
    let (store, _) = context.account_store()?;
    let placed = secrets::store_from_file(
        context,
        &*store,
        &entry,
        &secret,
        &secrets::Source {
            file: &args.file,
            delete_file: args.delete_file,
            dry_run: args.dry.dry_run,
        },
    )?;
    let who = account
        .client_email
        .as_deref()
        .map_or_else(|| format!("the {}", account.kind), str::to_owned);
    let human = match placed.state {
        secrets::State::DryRun => format!("Would store {who} as {}.", name.as_str()),
        secrets::State::Declined => {
            format!("The entry {} was left as it was.", name.as_str())
        }
        secrets::State::Stored => format!(
            "Stored {who} as {}{}{}.",
            name.as_str(),
            if placed.replaced {
                ", replacing the old one"
            } else {
                ""
            },
            if verify { " (Google accepted it)" } else { "" },
        ),
    };
    // A declined replace stored nothing: the new file's details and its check are not reported.
    let kept = placed.state != secrets::State::Declined;
    let mut document = placed.fields(&name);
    if let Some(object) = document.as_object_mut() {
        let shown = |value: &Option<String>| json!(value.as_ref().filter(|_| kept));
        object.insert("clientEmail".to_owned(), shown(&account.client_email));
        object.insert("keyId".to_owned(), shown(&account.key_id));
        object.insert("projectId".to_owned(), shown(&account.project_id));
        object.insert("verified".to_owned(), json!(verify && kept));
    }
    context.ui.result(&human, &document)
}

/// What the file holds and the source that asks Google for a token with it. A refusal names the
/// path and quotes nothing secret of the file.
fn open(
    context: &Context<'_>,
    path: &Path,
    secret: &Secret,
) -> Result<(Account, Box<dyn TokenSource>)> {
    #[derive(serde::Deserialize)]
    struct Type {
        #[serde(rename = "type")]
        kind: Option<String>,
    }
    // Only an object is parsed: a serde error about any other value would quote it.
    let object = secret
        .expose()
        .iter()
        .find(|byte| !byte.is_ascii_whitespace())
        == Some(&b'{');
    let kind = object
        .then(|| serde_json::from_slice::<Type>(secret.expose()).ok())
        .flatten()
        .and_then(|found| found.kind);
    let transport = context.transport()?;
    let clock = Arc::clone(&context.seams.clock);
    match kind.as_deref() {
        Some("service_account") => {
            let key = ServiceAccountKey::parse(secret).map_err(|error| in_file(&error, path))?;
            let account = Account::of_key(&key);
            let random = Arc::clone(&context.seams.random);
            let source = ServiceAccountSource::new(key, transport, clock, random);
            Ok((account, Box::new(source)))
        }
        Some("external_account") => {
            let external = ExternalAccount::parse(secret).map_err(|error| in_file(&error, path))?;
            let account = Account {
                kind: "external_account",
                ..Account::default()
            };
            Ok((
                account,
                Box::new(ExternalAccountSource::new(external, transport, clock)),
            ))
        }
        _ => Err(Error::new(
            Stage::Config,
            format!(
                "{} is not a service account key or a workload identity file",
                path.display()
            ),
        )
        .with_fix(
            "pass the JSON key file made in the Google Cloud console for the service account",
        )),
    }
}

/// `error`, its cause led by the path of the file it is about.
fn in_file(error: &Error, path: &Path) -> Error {
    let renamed = Error::new(
        error.stage(),
        format!("{}: {}", path.display(), error.cause()),
    );
    match error.fix() {
        Some(fix) => renamed.with_fix(fix),
        None => renamed,
    }
}

/// `droidless auth service-account list`: the stored service accounts, from their metadata alone.
///
/// # Errors
///
/// Fails in the `account` stage when the store cannot be listed.
pub(crate) fn list(context: &mut Context<'_>) -> Result<()> {
    let (store, _) = context.account_store()?;
    let mut lines = Vec::new();
    let mut accounts = Vec::new();
    for entry in store.list()? {
        let metadata = &entry.metadata;
        if metadata.kind != Kind::ServiceAccount {
            continue;
        }
        let field = |key: &str| metadata.fields.get(key);
        let created = rfc3339(UNIX_EPOCH + Duration::from_secs(metadata.created));
        lines.push(format!(
            "{}  {}  {}",
            entry.name.as_str(),
            field("clientEmail").map_or("-", String::as_str),
            created.get(..10).unwrap_or(&created),
        ));
        accounts.push(json!({
            "clientEmail": field("clientEmail"),
            "created": created,
            "developer": metadata.developer,
            "keyId": field("keyId"),
            "name": entry.name.as_str(),
            "projectId": field("projectId"),
            "type": field("type"),
        }));
    }
    let human = if lines.is_empty() {
        "No service accounts are stored.".to_owned()
    } else {
        lines.join("\n")
    };
    context
        .ui
        .result(&human, &json!({ "serviceAccounts": accounts }))
}

/// `droidless auth service-account create`: the bootstrap, with a new key whatever the store
/// holds.
///
/// # Errors
///
/// Fails in the `usage` stage for `--github`, which makes no key; otherwise as
/// [`cloud::run_bootstrap`] does.
pub(crate) fn create(context: &mut Context<'_>, args: &BootstrapArgs) -> Result<()> {
    if args.github.is_some() {
        return Err(
            Error::new(Stage::Usage, "a workload identity has no key to store")
                .with_fix("use droidless cloud bootstrap --github"),
        );
    }
    cloud::run_bootstrap(context, args, true)
}

/// `droidless auth service-account revoke`: deletes the developer's key at Google, then its entry.
/// A workload identity entry has no key at Google and is only removed.
///
/// # Errors
///
/// Fails in the `account` stage when the developer has no entry, there is no Cloud login, Google
/// refuses or the store cannot remove it; in the `input` stage when it would ask and asking is not
/// allowed.
pub(crate) fn revoke(context: &mut Context<'_>, args: &SaRevokeArgs) -> Result<()> {
    let developer = context.require_developer()?.to_owned();
    let name = EntryName::of(SERVICE_ACCOUNT, Some(&developer))?;
    let (store, _) = context.account_store()?;
    let entry = store
        .list()?
        .into_iter()
        .find(|entry| entry.name == name)
        .ok_or_else(|| {
            Error::new(
                Stage::Account,
                format!("no service account is stored as {}", name.as_str()),
            )
            .with_fix("run droidless auth service-account list to see what is stored")
        })?;
    let field = |key: &str| entry.metadata.fields.get(key).cloned();
    let key = match (
        field("type").as_deref(),
        field("clientEmail"),
        field("keyId"),
    ) {
        (Some("service_account"), Some(email), Some(key_id)) => Some((email, key_id)),
        _ => None,
    };
    let report = |deleted: bool, removed: bool| {
        json!({
            "deletedAtGoogle": deleted,
            "dryRun": args.dry.dry_run,
            "keyId": key.as_ref().map(|(_, key_id)| key_id),
            "name": name.as_str(),
            "removed": removed,
        })
    };
    if args.dry.dry_run {
        let human = match &key {
            Some((email, key_id)) => format!(
                "Would delete the key {key_id} of {email} at Google and remove {} from the store.",
                name.as_str()
            ),
            None => format!("Would remove {} from the store.", name.as_str()),
        };
        return context.ui.result(&human, &report(false, false));
    }
    let gone_at_google = match &key {
        Some((email, key_id)) => {
            let project = field("projectId").or_else(|| project_of(email));
            let Some(client) = context.cloud_login()? else {
                let page = project.as_ref().map_or_else(
                    || String::from(KEYS_PAGE),
                    |project| format!("{KEYS_PAGE}?project={project}"),
                );
                return Err(
                    Error::new(Stage::Account, cloud::NO_LOGIN).with_fix(format!(
                        "delete the key {key_id} by hand at {page}, or log in and run it again"
                    )),
                );
            };
            if !context.confirm(&format!(
                "Delete the key {key_id} of {email} at Google and remove it from the store? It \
                 cannot be undone."
            ))? {
                return context
                    .ui
                    .result("Nothing was deleted.", &report(false, false));
            }
            let cloud = Cloud::new(client, Arc::clone(&context.seams.sleeper));
            let project = project.unwrap_or_else(|| String::from("-"));
            // The IDs come from the stored entry, not from an argument: a refusal of them is the
            // entry's fault.
            let deleted = cloud.delete_key(&project, email, key_id).map_err(|error| {
                if error.stage() == Stage::Usage {
                    Error::new(Stage::Account, error.cause()).with_fix(format!(
                        "the stored entry {name} names no service account droidless can revoke; \
                         delete the key in the Google Cloud console and run droidless secrets rm \
                         {name}",
                        name = name.as_str()
                    ))
                } else {
                    error
                }
            })?;
            Some(deleted)
        }
        None => {
            if !context.confirm(&format!(
                "Remove {} from the store? It cannot be undone.",
                name.as_str()
            ))? {
                return context
                    .ui
                    .result("Nothing was removed.", &report(false, false));
            }
            None
        }
    };
    let removed = store.remove(&name)?;
    let human = match (&key, gone_at_google) {
        (Some((email, key_id)), Some(true)) => format!(
            "Deleted the key {key_id} of {email} at Google and removed {} from the store.",
            name.as_str()
        ),
        (Some((_, key_id)), _) => format!(
            "Google no longer had the key {key_id}; removed {} from the store.",
            name.as_str()
        ),
        (None, _) => format!("Removed {} from the store.", name.as_str()),
    };
    // A key Google no longer has counts as deleted.
    context
        .ui
        .result(&human, &report(gone_at_google.is_some(), removed))
}

/// The project of a service account's address, `<account>@<project>.iam.gserviceaccount.com`.
fn project_of(email: &str) -> Option<String> {
    email
        .split_once('@')
        .and_then(|(_, host)| host.strip_suffix(".iam.gserviceaccount.com"))
        .filter(|project| !project.is_empty())
        .map(str::to_owned)
}

/// `droidless auth status`.
///
/// # Errors
///
/// Always: it is not built yet.
pub(crate) fn status(_context: &mut Context<'_>) -> Result<()> {
    super::not_built("auth status")
}

#[cfg(test)]
#[path = "auth_test.rs"]
mod tests;
