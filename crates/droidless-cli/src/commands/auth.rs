//! `droidless auth …`.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{Error, Result, Secret, Stage, fs, rfc3339};
use droidless_google_auth::{
    ExternalAccount, ExternalAccountSource, SERVICE_ACCOUNT, ServiceAccountKey,
    ServiceAccountSource, TokenSource,
};
use droidless_secrets::{Entry, EntryName, Kind, Metadata, VALUE_MAX};
use serde_json::json;

use super::secrets;
use crate::cli::{BootstrapArgs, SaImportArgs, SaRevokeArgs};
use crate::context::Context;

/// The scope the import asks one token for, to know that Google accepts the key.
const ANDROID_PUBLISHER: &str = "https://www.googleapis.com/auth/androidpublisher";

/// What the key file says about the account; each is absent from a workload identity file.
#[derive(Default)]
struct Account {
    client_email: Option<String>,
    key_id: Option<String>,
    project_id: Option<String>,
    kind: &'static str,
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
    let entry = Entry {
        name: name.clone(),
        metadata: Metadata {
            kind: Kind::ServiceAccount,
            developer: Some(developer),
            created: secrets::now(context),
            expires: None,
            fields,
        },
    };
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
            let account = Account {
                client_email: Some(key.client_email.clone()),
                key_id: Some(key.private_key_id.clone()),
                project_id: key.project_id.clone(),
                kind: "service_account",
            };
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

/// `droidless auth service-account create`.
///
/// # Errors
///
/// Always: it is not built yet.
pub(crate) fn create(_context: &mut Context<'_>, _args: &BootstrapArgs) -> Result<()> {
    super::not_built("auth service-account create")
}

/// `droidless auth service-account revoke`.
///
/// # Errors
///
/// Always: it is not built yet.
pub(crate) fn revoke(_context: &mut Context<'_>, _args: &SaRevokeArgs) -> Result<()> {
    super::not_built("auth service-account revoke")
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
