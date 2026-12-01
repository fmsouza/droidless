//! Which credential the API calls use: a service account given in a variable or a file, a job's
//! workload identity in GitHub Actions, or the service account in the secret store.

use std::sync::Arc;

use droidless_core::{Clock, Env, Error, Random, Result, Secret, Stage};
use droidless_http::Transport;

use crate::external_account::{ExternalAccount, ExternalAccountSource};
use crate::service_account::{ServiceAccountKey, ServiceAccountSource};
use crate::token::TokenSource;

/// The secret that holds a service account's JSON key; `…_FILE` names a file that holds it.
pub const SERVICE_ACCOUNT: &str = "DROIDLESS_SERVICE_ACCOUNT";
const SERVICE_ACCOUNT_FILE: &str = "DROIDLESS_SERVICE_ACCOUNT_FILE";
const WIF_PROVIDER: &str = "DROIDLESS_WIF_PROVIDER";
const WIF_SERVICE_ACCOUNT: &str = "DROIDLESS_WIF_SERVICE_ACCOUNT";

/// Where the credential came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Environment,
    File,
    Github,
    Store,
}

impl Origin {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Environment => "environment",
            Self::File => "file",
            Self::Github => "github",
            Self::Store => "store",
        }
    }
}

/// A credential's JSON, and where it was found.
#[derive(Debug)]
pub struct Found {
    pub json: Secret,
    pub origin: Origin,
}

/// The token source of the credential chosen, and where it came from.
#[derive(Debug)]
pub struct Chosen {
    pub source: Box<dyn TokenSource>,
    pub origin: Origin,
}

#[derive(serde::Deserialize)]
struct Kind {
    #[serde(rename = "type")]
    kind: Option<String>,
}

/// A variable that is set and not empty.
fn variable<'a>(env: &'a Env, name: &str) -> Option<&'a str> {
    env.get(name).filter(|value| !value.is_empty())
}

/// The credential of the API calls, first match winning: a key in `DROIDLESS_SERVICE_ACCOUNT` or
/// its `_FILE` (through `lookup`); GitHub's workload identity when `DROIDLESS_WIF_PROVIDER` is
/// set; else what `lookup` finds in the store. The JSON's `type` picks the token source.
///
/// # Errors
///
/// Fails in the `account` stage when there is no credential, and in the `config` stage when the
/// credential is not one droidless uses; that error names where the credential came from.
pub fn api_credential(
    env: &Env,
    developer: Option<&str>,
    lookup: &dyn Fn() -> Result<Option<Found>>,
    transport: Arc<dyn Transport>,
    clock: Arc<dyn Clock>,
    random: Arc<dyn Random>,
) -> Result<Chosen> {
    let given =
        variable(env, SERVICE_ACCOUNT).is_some() || variable(env, SERVICE_ACCOUNT_FILE).is_some();
    if !given && let Some(provider) = variable(env, WIF_PROVIDER) {
        let service_account = variable(env, WIF_SERVICE_ACCOUNT).ok_or_else(|| {
            Error::new(
                Stage::Config,
                format!("{WIF_PROVIDER} is set, but {WIF_SERVICE_ACCOUNT} is not"),
            )
            .with_fix(format!(
                "set {WIF_SERVICE_ACCOUNT} to the email of the service account the job acts as"
            ))
        })?;
        let account = ExternalAccount::github(provider, service_account, env)?;
        return Ok(Chosen {
            source: Box::new(ExternalAccountSource::new(account, transport, clock)),
            origin: Origin::Github,
        });
    }
    let found = lookup()?.ok_or_else(|| nothing(developer))?;
    let source = source_of(&found.json, transport, clock, random)
        .map_err(|error| named(&error, found.origin, env))?;
    Ok(Chosen {
        source,
        origin: found.origin,
    })
}

/// The fix names the developer: an import without `--developer` goes to the default developer's
/// entry, which the lookup for another developer does not read.
fn nothing(developer: Option<&str>) -> Error {
    let (cause, import) = match developer {
        Some(id) => (
            format!("there is no API credential for developer {id}"),
            format!("droidless auth service-account import --developer {id}"),
        ),
        None => (
            String::from("there is no API credential"),
            String::from("droidless auth service-account import"),
        ),
    };
    Error::new(Stage::Account, cause)
        .with_fix(format!("run {import}, or set {SERVICE_ACCOUNT_FILE}"))
}

fn source_of(
    json: &Secret,
    transport: Arc<dyn Transport>,
    clock: Arc<dyn Clock>,
    random: Arc<dyn Random>,
) -> Result<Box<dyn TokenSource>> {
    let kind = serde_json::from_slice::<Kind>(json.expose())
        .ok()
        .and_then(|found| found.kind);
    match kind.as_deref() {
        Some("external_account") => Ok(Box::new(ExternalAccountSource::new(
            ExternalAccount::parse(json)?,
            transport,
            clock,
        ))),
        Some("service_account") => Ok(Box::new(ServiceAccountSource::new(
            ServiceAccountKey::parse(json)?,
            transport,
            clock,
            random,
        ))),
        _ => Err(Error::new(
            Stage::Config,
            "it is not a service-account key or a workload identity file",
        )
        .with_fix(
            "download a JSON key for the service account from Google Cloud and import it with \
             droidless auth service-account import",
        )),
    }
}

/// `error`, its cause led by where the credential came from. Nothing else of the file is quoted.
fn named(error: &Error, origin: Origin, env: &Env) -> Error {
    let place = match (origin, variable(env, SERVICE_ACCOUNT_FILE)) {
        (Origin::File, Some(path)) => format!("{path} (named by {SERVICE_ACCOUNT_FILE})"),
        (Origin::File, None) => SERVICE_ACCOUNT_FILE.to_string(),
        (Origin::Environment, _) => SERVICE_ACCOUNT.to_string(),
        (Origin::Github, _) => WIF_PROVIDER.to_string(),
        (Origin::Store, _) => String::from("the secret store's service account"),
    };
    let renamed = Error::new(error.stage(), format!("{place}: {}", error.cause()));
    match error.fix() {
        Some(fix) => renamed.with_fix(fix),
        None => renamed,
    }
}

#[cfg(test)]
#[path = "select_test.rs"]
mod tests;
