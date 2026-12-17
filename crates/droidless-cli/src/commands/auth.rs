//! `droidless auth …`.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use droidless_browser::{check_session_system, find_browser};
use droidless_cloud::Cloud;
use droidless_console::{Session, SessionFile, remove_session};
use droidless_core::{Error, Result, Secret, Stage, fs, rfc3339};
use droidless_google_auth::{
    ExternalAccount, ExternalAccountSource, SERVICE_ACCOUNT, ServiceAccountKey,
    ServiceAccountSource, TokenSource,
};
use droidless_secrets::{Adapter, Entry, EntryName, Kind, Metadata, SecretStore, VALUE_MAX};
use droidless_vault::KeyCache;
use serde_json::json;

use super::{cloud, secrets};
use crate::cli::{BootstrapArgs, SaImportArgs, SaRevokeArgs, StatusArgs};
use crate::context::Context;

/// The Cloud console's page of a project's service accounts, where a key is deleted by hand.
const KEYS_PAGE: &str = "https://console.cloud.google.com/iam-admin/serviceaccounts";

/// Where a Google account lists its signed-in browsers, and signs one out.
const DEVICE_ACTIVITY: &str = "https://myaccount.google.com/device-activity";

/// What a Play Console session that does not work is fixed with.
const LOGIN_AGAIN: &str = "run droidless auth login again";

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

    /// A workload identity file: its type alone.
    fn workload_identity() -> Self {
        Self {
            kind: "external_account",
            ..Self::default()
        }
    }

    /// The entry's fields: what is known of the account, and its type. Nothing secret.
    pub(super) fn fields(&self) -> BTreeMap<String, String> {
        let mut fields = BTreeMap::new();
        for (key, value) in [
            ("clientEmail", &self.client_email),
            ("keyId", &self.key_id),
            ("projectId", &self.project_id),
        ] {
            if let Some(value) = value {
                fields.insert(key.to_owned(), value.clone());
            }
        }
        fields.insert("type".to_owned(), self.kind.to_owned());
        fields
    }
}

/// What the key file at `path` says about its account, read as `import` reads it: `None` when it
/// is neither a service account key nor a workload identity file. A refusal names the path and
/// quotes nothing secret of the file.
pub(super) fn account_in(path: &Path, secret: &Secret) -> Result<Option<Account>> {
    match kind_of(secret).as_deref() {
        Some("service_account") => ServiceAccountKey::parse(secret)
            .map(|key| Some(Account::of_key(&key)))
            .map_err(|error| in_file(&error, path)),
        Some("external_account") => ExternalAccount::parse(secret)
            .map(|_| Some(Account::workload_identity()))
            .map_err(|error| in_file(&error, path)),
        _ => Ok(None),
    }
}

/// The developer's service account entry `name`, with what is known of `account` as its fields.
pub(super) fn account_entry(
    context: &Context<'_>,
    name: &EntryName,
    developer: &str,
    account: &Account,
) -> Entry {
    Entry {
        name: name.clone(),
        metadata: Metadata {
            kind: Kind::ServiceAccount,
            developer: Some(developer.to_owned()),
            created: secrets::now(context),
            expires: None,
            fields: account.fields(),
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
    let kind = kind_of(secret);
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
            Ok((
                Account::workload_identity(),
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

/// The `type` of a key file, when the file is a JSON object that has one.
fn kind_of(secret: &Secret) -> Option<String> {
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
    object
        .then(|| serde_json::from_slice::<Type>(secret.expose()).ok())
        .flatten()
        .and_then(|found| found.kind)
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
            Error::new(Stage::Usage, "a workload identity has no key to store").with_fix(
                "use droidless cloud bootstrap --github <OWNER/REPO> --github-repository-id \
                 <ID>",
            ),
        );
    }
    cloud::run_bootstrap(context, args, true)
}

/// `droidless auth service-account revoke`: deletes the developer's key at Google, then its entry.
/// A workload identity entry has no key at Google and is only removed; an entry that does not say
/// which key it holds is read for it.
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
        .ok_or_else(|| not_stored(&name))?;
    let field = |key: &str| entry.metadata.fields.get(key).cloned();
    let workload = field("type").as_deref() == Some("external_account");
    let recorded = match (field("clientEmail"), field("keyId")) {
        (Some(email), Some(key_id)) if !workload => Some(StoredKey {
            email,
            key_id,
            project: field("projectId"),
        }),
        _ => None,
    };
    // An entry that does not say which key it holds (`secrets import` made such entries) is
    // read for it: its key would otherwise stay valid at Google.
    let unnamed = recorded.is_none() && !workload;
    let report = |key: Option<&StoredKey>, deleted: bool, removed: bool| {
        json!({
            "deletedAtGoogle": deleted,
            "dryRun": args.dry.dry_run,
            "keyId": key.map(|key| &key.key_id),
            "name": name.as_str(),
            "removed": removed,
        })
    };
    if args.dry.dry_run {
        let human = match &recorded {
            Some(StoredKey { email, key_id, .. }) => format!(
                "Would delete the key {key_id} of {email} at Google and remove {} from the store.",
                name.as_str()
            ),
            None if unnamed => format!(
                "Would read the entry stored as {}; if it holds a key, delete that key at Google; \
                 remove the entry from the store.",
                name.as_str()
            ),
            None => format!("Would remove {} from the store.", name.as_str()),
        };
        return context
            .ui
            .result(&human, &report(recorded.as_ref(), false, false));
    }
    let key = if unnamed {
        read_key(&*store, &name)?
    } else {
        recorded
    };
    let gone_at_google = match &key {
        Some(StoredKey {
            email,
            key_id,
            project,
        }) => {
            let project = project.clone().or_else(|| project_of(email));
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
                    .result("Nothing was deleted.", &report(key.as_ref(), false, false));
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
                    .result("Nothing was removed.", &report(None, false, false));
            }
            None
        }
    };
    let removed = store.remove(&name)?;
    let human = match (&key, gone_at_google) {
        (Some(StoredKey { email, key_id, .. }), Some(true)) => format!(
            "Deleted the key {key_id} of {email} at Google and removed {} from the store.",
            name.as_str()
        ),
        (Some(StoredKey { key_id, .. }), _) => format!(
            "Google no longer had the key {key_id}; removed {} from the store.",
            name.as_str()
        ),
        (None, _) => format!("Removed {} from the store.", name.as_str()),
    };
    // A key Google no longer has counts as deleted.
    context.ui.result(
        &human,
        &report(key.as_ref(), gone_at_google.is_some(), removed),
    )
}

/// The key a service account entry holds, as `revoke` names it at Google.
struct StoredKey {
    email: String,
    key_id: String,
    project: Option<String>,
}

/// The key stored as `name`, read from its secret: `None` for a workload identity file, which has
/// no key at Google. The refusal of anything else quotes nothing of the secret.
fn read_key(store: &dyn SecretStore, name: &EntryName) -> Result<Option<StoredKey>> {
    let Some((_, secret)) = store.get(name)? else {
        return Err(not_stored(name));
    };
    if kind_of(&secret).as_deref() == Some("external_account") {
        return Ok(None);
    }
    let key = ServiceAccountKey::parse(&secret).map_err(|_| {
        Error::new(
            Stage::Account,
            format!(
                "the stored entry {} holds no service account key droidless can read",
                name.as_str()
            ),
        )
        .with_fix(format!(
            "delete the key in the Google Cloud console and run droidless secrets rm {}",
            name.as_str()
        ))
    })?;
    Ok(Some(StoredKey {
        email: key.client_email,
        key_id: key.private_key_id,
        project: key.project_id,
    }))
}

/// The refusal of a developer with no service account entry.
fn not_stored(name: &EntryName) -> Error {
    Error::new(
        Stage::Account,
        format!("no service account is stored as {}", name.as_str()),
    )
    .with_fix("run droidless auth service-account list to see what is stored")
}

/// The project of a service account's address, `<account>@<project>.iam.gserviceaccount.com`.
fn project_of(email: &str) -> Option<String> {
    email
        .split_once('@')
        .and_then(|(_, host)| host.strip_suffix(".iam.gserviceaccount.com"))
        .filter(|project| !project.is_empty())
        .map(str::to_owned)
}

/// What `auth status` knows of the credential in use.
struct Credential {
    client_email: Option<String>,
    key_id: Option<String>,
    kind: &'static str,
    origin: &'static str,
}

impl Credential {
    fn json(&self) -> serde_json::Value {
        json!({
            "clientEmail": self.client_email,
            "keyId": self.key_id,
            "kind": self.kind,
            "origin": self.origin,
        })
    }
}

/// What a key given in the variable or the file says of itself; a refusal names `place`.
fn given(secret: &Secret, place: &str, origin: &'static str) -> Result<Credential> {
    let named = |error: &Error| {
        let renamed = Error::new(error.stage(), format!("{place}: {}", error.cause()));
        match error.fix() {
            Some(fix) => renamed.with_fix(fix),
            None => renamed,
        }
    };
    match kind_of(secret).as_deref() {
        Some("service_account") => {
            let key = ServiceAccountKey::parse(secret).map_err(|error| named(&error))?;
            Ok(Credential {
                client_email: Some(key.client_email),
                key_id: Some(key.private_key_id),
                kind: "service-account",
                origin,
            })
        }
        Some("external_account") => {
            ExternalAccount::parse(secret).map_err(|error| named(&error))?;
            Ok(Credential {
                client_email: None,
                key_id: None,
                kind: "workload-identity",
                origin,
            })
        }
        _ => Err(Error::new(
            Stage::Config,
            format!("{place}: it is not a service account key or a workload identity file"),
        )
        .with_fix(
            "give the JSON key file made in the Google Cloud console for the service account",
        )),
    }
}

/// The credential the environment gives, as the API calls choose it: the variable, then its file,
/// then GitHub's workload identity. None of them opens the store.
fn from_environment(context: &Context<'_>) -> Result<Option<Credential>> {
    let variable = |name: &str| context.env.get(name).filter(|value| !value.is_empty());
    if let Some(value) = variable(SERVICE_ACCOUNT) {
        let secret = Secret::new(value.as_bytes().to_vec());
        return given(&secret, SERVICE_ACCOUNT, "environment").map(Some);
    }
    let file_variable = format!("{SERVICE_ACCOUNT}_FILE");
    if let Some(path) = variable(&file_variable) {
        let secret = fs::read_secret(Path::new(path), VALUE_MAX).map_err(|error| {
            Error::new(Stage::Config, format!("{file_variable}: {}", error.cause()))
                .with_fix("check the path and its permissions")
        })?;
        let place = format!("{path} (named by {file_variable})");
        return given(&secret, &place, "file").map(Some);
    }
    Ok(variable("DROIDLESS_WIF_PROVIDER").map(|_| Credential {
        client_email: variable("DROIDLESS_WIF_SERVICE_ACCOUNT").map(str::to_owned),
        key_id: None,
        kind: "workload-identity",
        origin: "github",
    }))
}

/// The stored entry the resolver would pick for the developer, from the metadata alone: the
/// developer's own, then the bare name, and with no developer the only one. `Err` holds the names
/// when several fit.
fn from_store(
    entries: &[Entry],
    developer: Option<&str>,
) -> std::result::Result<Option<Credential>, Vec<String>> {
    let candidates: Vec<&Entry> = entries
        .iter()
        .filter(|entry| entry.name.base() == SERVICE_ACCOUNT)
        .collect();
    let find = |wanted: Option<&str>| {
        candidates
            .iter()
            .find(|entry| entry.name.developer() == wanted)
            .copied()
    };
    let chosen = match developer {
        Some(developer) => find(Some(developer)).or_else(|| find(None)),
        None => match find(None) {
            Some(bare) => Some(bare),
            None if candidates.len() > 1 => {
                return Err(candidates
                    .iter()
                    .map(|entry| entry.name.as_str().to_owned())
                    .collect());
            }
            None => candidates.first().copied(),
        },
    };
    Ok(chosen.map(|entry| {
        let field = |key: &str| entry.metadata.fields.get(key).cloned();
        Credential {
            client_email: field("clientEmail"),
            key_id: field("keyId"),
            kind: if field("type").as_deref() == Some("external_account") {
                "workload-identity"
            } else {
                "service-account"
            },
            origin: "store",
        }
    }))
}

/// `droidless auth login`: starts the browser visibly on droidless's own profile for the user to
/// sign in to Play Console and quit, then keeps the developer account a headless start on the
/// profile reaches.
///
/// # Errors
///
/// Fails in the `web` stage on Windows before any browser opens, in the `input` stage under
/// `--no-input` or without a terminal, and in the `web` stage when no browser is found, the user
/// does not quit it within 10 minutes, or the sign-in did not reach a developer page.
pub(crate) fn login(context: &mut Context<'_>) -> Result<()> {
    check_session_system(context.seams.platform.os)?;
    let interaction = context.settings.interaction;
    if interaction.no_input || !interaction.terminal {
        return Err(Error::new(
            Stage::Input,
            "auth login opens a browser for you to sign in to Google, which --no-input or no \
             terminal rules out",
        )
        .with_fix("run droidless auth login yourself, at a terminal"));
    }
    let browser = find_browser(context.env)?;
    let file = Session::login(
        &*context.seams.runner,
        &browser,
        &context.dirs.data,
        &*context.seams.random,
        &context.ui.messages(),
        Arc::clone(&context.seams.clock),
        Arc::clone(&context.seams.sleeper),
        context.cdp_trace(),
    )?;
    let reached = developers_line(&file);
    context.ui.result(
        &format!("Signed in to Play Console. The session reaches {reached}."),
        &json!({ "developers": file.developers, "signedIn": file.signed_in }),
    )
}

/// `droidless auth logout`: removes the browser profile and the session file. Signing out on
/// Google's side is left to the user, and the message says where.
///
/// # Errors
///
/// Fails when either cannot be removed.
pub(crate) fn logout(context: &mut Context<'_>) -> Result<()> {
    let removed = remove_session(&context.dirs.data)?;
    let text = if removed {
        format!(
            "Removed the Play Console session. Google still counts that sign-in until it ends: to \
             end it now, sign the browser out at {DEVICE_ACTIVITY}"
        )
    } else {
        String::from("No Play Console session is held.")
    };
    context.ui.result(&text, &json!({ "removed": removed }))
}

/// The developer accounts a session reaches, as a line names them:
/// `developer 123 (Name), developer 456`.
fn developers_line(file: &SessionFile) -> String {
    let names: Vec<String> = file
        .developers
        .iter()
        .map(|developer| {
            if developer.name.is_empty() {
                format!("developer {}", developer.id)
            } else {
                format!("developer {} ({})", developer.id, developer.name)
            }
        })
        .collect();
    if names.is_empty() {
        String::from("no developer account")
    } else {
        names.join(", ")
    }
}

/// The `session` object of `auth status` and its lines. With `check`, the session is opened
/// headless for `developer`, else the first account it reaches: `works` says whether it opened,
/// and when it did, the time it last worked is now. A session Google no longer accepts, or a
/// browser that does not answer, is `works: false`, not an error; its line keeps the error's own
/// fix, or says to log in again when it has none.
fn console_status(
    context: &Context<'_>,
    check: bool,
    developer: Option<&str>,
) -> Result<(serde_json::Value, Vec<String>)> {
    let mut file = context.console_session()?;
    let mut lines = Vec::new();
    let mut works = None;
    if check {
        let target = developer.map(str::to_owned).or_else(|| {
            file.as_ref()
                .and_then(|file| file.developers.first())
                .map(|first| first.id.clone())
        });
        works = Some(false);
        if let (Some(_), Some(target)) = (&file, target) {
            match context.open_console(&target) {
                Ok(console) => {
                    // Dropping the session closes its browser.
                    drop(console);
                    file = context.console_worked()?;
                    works = Some(true);
                }
                Err(error) if matches!(error.stage(), Stage::WebSession | Stage::ConsoleShape) => {
                    lines.push(format!(
                        "console: does not work: {} — {}",
                        error.cause(),
                        error.fix().unwrap_or(LOGIN_AGAIN)
                    ));
                }
                Err(error) => return Err(error),
            }
        }
    }
    let mut session = match &file {
        Some(file) => {
            let mut line = format!(
                "console: signed in {} for {}",
                file.signed_in,
                developers_line(file)
            );
            if let Some(worked) = &file.last_worked {
                line.push_str(&format!("; last worked {worked}"));
            }
            lines.insert(0, line);
            json!({
                "held": true,
                "developers": file.developers,
                "signedIn": file.signed_in,
                "lastWorked": file.last_worked,
            })
        }
        None => {
            lines.insert(
                0,
                String::from("console: no Play Console session. Run droidless auth login."),
            );
            json!({ "held": false, "developers": [], "signedIn": null, "lastWorked": null })
        }
    };
    if let Some(works) = works {
        if works {
            lines.push(String::from("console: works"));
        }
        if let Some(object) = session.as_object_mut() {
            object.insert("works".to_owned(), serde_json::Value::Bool(works));
        }
    }
    Ok((session, lines))
}

/// `droidless auth status`: which API credential and which unlock are in use, and the Play
/// Console session. It asks nothing, opens no stored secret and sends no request; with `--check`
/// it also starts the browser, headless, on the session.
///
/// # Errors
///
/// Fails in the `config` stage when the credential the environment gives is not one droidless
/// uses, in the `account` stage when the store cannot be opened or listed, and in the `web` stage
/// when the session file cannot be read.
pub(crate) fn status(context: &mut Context<'_>, args: &StatusArgs) -> Result<()> {
    let mut credential = from_environment(context)?;
    // A droidless.yml that cannot be read is shown, not fatal: status is how a person finds out.
    let developer = context
        .developer()
        .map(|developer| developer.map(str::to_owned));
    let mut several = Vec::new();
    let mut store = serde_json::Value::Null;
    let mut store_line = String::from("store: closed (DROIDLESS_NO_SECRET_STORE=1)");
    if !context.env.no_secret_store() {
        let (opened, choice) = context.account_store()?;
        let adapter = choice.adapter;
        let status = opened.status()?;
        // Only the vault is locked by droidless; another store has no unlock to hold.
        let locked = adapter == Adapter::Vault && status.locked != Some(false);
        store = json!({ "adapter": adapter.label(), "locked": locked });
        store_line = format!(
            "store: {}{}",
            adapter.label(),
            if locked { " (locked)" } else { "" }
        );
        if credential.is_none() {
            match from_store(
                &opened.list()?,
                developer
                    .as_ref()
                    .ok()
                    .and_then(|developer| developer.as_deref()),
            ) {
                Ok(found) => credential = found,
                Err(names) => several = names,
            }
        }
    }
    // An agent that cannot be reached holds nothing that can be seen: status still answers.
    let held = context.places().held().unwrap_or_default();
    let mut lines = Vec::new();
    let mut shown = serde_json::Value::Null;
    match &credential {
        Some(found) => {
            lines.push(format!(
                "credential: {} ({}, from the {})",
                found.client_email.as_deref().unwrap_or("-"),
                found.kind,
                found.origin
            ));
            shown = found.json();
        }
        None if !several.is_empty() => lines.push(format!(
            "Several API credentials are stored ({}). Pass --developer to pick one.",
            several.join(", ")
        )),
        None => lines.push(String::from(
            "No API credential. Run droidless auth service-account import, or droidless auth \
             service-account create.",
        )),
    }
    match &developer {
        Ok(Some(developer)) => lines.push(format!("developer: {developer}")),
        Ok(None) => {}
        Err(error) => lines.push(format!(
            "developer: droidless.yml cannot be read: {}",
            error.cause()
        )),
    }
    lines.push(store_line);
    for unlock in &held {
        lines.push(format!("held: {}", secrets::held_line(unlock)));
    }
    let (session, session_lines) = console_status(
        context,
        args.check,
        developer
            .as_ref()
            .ok()
            .and_then(|developer| developer.as_deref()),
    )?;
    lines.extend(session_lines);
    let document = json!({
        "credential": shown,
        "developer": developer.as_ref().ok().and_then(|developer| developer.as_deref()),
        "held": held,
        "session": session,
        "several": several,
        "store": store,
    });
    context.ui.result(&lines.join("\n"), &document)
}

#[cfg(test)]
#[path = "auth_test.rs"]
mod tests;
