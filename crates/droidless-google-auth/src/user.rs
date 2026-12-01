//! A person's Google Cloud login: an access token in a variable, or the file `gcloud` keeps.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use droidless_core::{Clock, Env, Error, Os, Random, Result, Secret, Stage, fs};
use droidless_http::{Body, Method, Request, Transport, Url};

use crate::external_account::{ExternalAccount, ExternalAccountSource};
use crate::service_account::{ServiceAccountKey, ServiceAccountSource};
use crate::token::{AccessToken, CREDENTIAL_MAX, Identity, TOKEN_URL, TokenSource, oauth_refusal};

const TOKEN_VARIABLE: &str = "DROIDLESS_GCLOUD_ACCESS_TOKEN";
const FILE_NAME: &str = "application_default_credentials.json";

/// How long a token from the variable is trusted: Google does not say, and gcloud's own are an hour.
const GIVEN_LIFETIME: Duration = Duration::from_secs(300);

/// A token somebody else made. It is handed out for every scope and never renewed.
#[derive(Debug)]
struct GivenToken {
    token: Secret,
    clock: Arc<dyn Clock>,
}

impl TokenSource for GivenToken {
    fn token(&self, _scopes: &[&str]) -> Result<AccessToken> {
        let expires_at = self
            .clock
            .now()
            .checked_add(GIVEN_LIFETIME)
            .unwrap_or_else(|| self.clock.now());
        Ok(AccessToken {
            token: self.token.clone(),
            expires_at,
        })
    }

    fn identity(&self) -> Identity {
        Identity {
            kind: "access-token",
            identity: String::from(TOKEN_VARIABLE),
            key_id: None,
        }
    }
}

/// `gcloud auth application-default login`'s file.
#[derive(Debug, serde::Deserialize)]
struct AuthorizedUser {
    client_id: String,
    client_secret: Secret,
    refresh_token: Secret,
    account: Option<String>,
    quota_project_id: Option<String>,
}

impl AuthorizedUser {
    /// The first of `client_id`, `client_secret` and `refresh_token` that is empty or only
    /// whitespace.
    fn empty_field(&self) -> Option<&'static str> {
        [
            ("client_id", self.client_id.as_bytes()),
            ("client_secret", self.client_secret.expose()),
            ("refresh_token", self.refresh_token.expose()),
        ]
        .into_iter()
        .find(|(_, value)| value.trim_ascii().is_empty())
        .map(|(field, _)| field)
    }
}

#[derive(serde::Deserialize)]
struct Kind {
    #[serde(rename = "type")]
    kind: Option<String>,
}

/// Refreshes a user's refresh token for access tokens.
#[derive(Debug)]
struct UserSource {
    login: AuthorizedUser,
    transport: Arc<dyn Transport>,
    clock: Arc<dyn Clock>,
}

impl UserSource {
    fn unreadable() -> Error {
        Error::new(
            Stage::Account,
            "Google's answer to your Cloud login has no access token",
        )
        .with_fix("try again later")
    }
}

impl TokenSource for UserSource {
    fn token(&self, _scopes: &[&str]) -> Result<AccessToken> {
        let text = |value: &str| Secret::from(value.to_string());
        let request =
            Request::new(Method::Post, Url::parse(TOKEN_URL)?).body(Body::SecretForm(vec![
                (String::from("grant_type"), text("refresh_token")),
                (String::from("client_id"), text(&self.login.client_id)),
                (
                    String::from("client_secret"),
                    self.login.client_secret.clone(),
                ),
                (
                    String::from("refresh_token"),
                    self.login.refresh_token.clone(),
                ),
            ]));
        let now = self.clock.now();
        let response = self.transport.send(&request)?;
        if response.status >= 500 {
            return Err(Error::new(
                Stage::Account,
                format!(
                    "Google failed to refresh your Cloud login ({})",
                    response.status
                ),
            )
            .with_fix("run it again later"));
        }
        if response.status != 200 {
            let mut cause = String::from("Google refused your Cloud login");
            let shown = oauth_refusal(&response);
            if !shown.is_empty() {
                cause.push_str(&format!(" ({shown})"));
            }
            return Err(Error::new(Stage::Account, cause)
                .with_fix("run gcloud auth application-default login again"));
        }
        let body = response.json().map_err(|_| Self::unreadable())?;
        let token = body
            .get("access_token")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(Self::unreadable)?;
        let lifetime = body
            .get("expires_in")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(Self::unreadable)?;
        let expires_at = now
            .checked_add(Duration::from_secs(lifetime))
            .ok_or_else(Self::unreadable)?;
        Ok(AccessToken {
            token: Secret::from(token.to_string()),
            expires_at,
        })
    }

    fn identity(&self) -> Identity {
        Identity {
            kind: "user",
            identity: self
                .login
                .account
                .clone()
                .unwrap_or_else(|| self.login.client_id.clone()),
            key_id: None,
        }
    }

    fn quota_project(&self) -> Option<String> {
        self.login.quota_project_id.clone()
    }
}

/// A variable that is set and not empty.
fn variable<'a>(env: &'a Env, name: &str) -> Option<&'a str> {
    env.get(name).filter(|value| !value.is_empty())
}

/// The places a login file may be, best first.
fn candidates(env: &Env) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Some(named) = variable(env, "GOOGLE_APPLICATION_CREDENTIALS") {
        found.push(PathBuf::from(named));
    }
    if let Some(config) = variable(env, "CLOUDSDK_CONFIG") {
        found.push(Path::new(config).join(FILE_NAME));
    }
    match env.os() {
        Os::Windows => {
            if let Some(appdata) = variable(env, "APPDATA") {
                found.push(Path::new(appdata).join("gcloud").join(FILE_NAME));
            }
        }
        _ => {
            if let Some(home) = variable(env, "HOME") {
                found.push(
                    Path::new(home)
                        .join(".config")
                        .join("gcloud")
                        .join(FILE_NAME),
                );
            }
        }
    }
    found
}

fn bad_file(path: &Path, what: &str) -> Error {
    Error::new(Stage::Config, format!("{} {what}", path.display()))
        .with_fix("run gcloud auth application-default login again, or point GOOGLE_APPLICATION_CREDENTIALS at a service account or workload identity file")
}

fn from_file(
    path: &Path,
    transport: Arc<dyn Transport>,
    clock: Arc<dyn Clock>,
    random: Arc<dyn Random>,
) -> Result<Box<dyn TokenSource>> {
    let content = fs::read_secret(path, CREDENTIAL_MAX)?;
    let kind = serde_json::from_slice::<Kind>(content.expose())
        .ok()
        .and_then(|found| found.kind)
        .ok_or_else(|| bad_file(path, "is not a Google credential file"))?;
    match kind.as_str() {
        "authorized_user" => {
            let login: AuthorizedUser = serde_json::from_slice(content.expose())
                .map_err(|_| bad_file(path, "lacks a client_id, client_secret or refresh_token"))?;
            if let Some(field) = login.empty_field() {
                return Err(bad_file(path, &format!("has an empty {field}")));
            }
            Ok(Box::new(UserSource {
                login,
                transport,
                clock,
            }))
        }
        "service_account" => {
            let key = ServiceAccountKey::parse(&content)?;
            Ok(Box::new(ServiceAccountSource::new(
                key, transport, clock, random,
            )))
        }
        "external_account" => {
            let account = ExternalAccount::parse(&content)?;
            Ok(Box::new(ExternalAccountSource::new(
                account, transport, clock,
            )))
        }
        _ => Err(bad_file(
            path,
            "is a kind of credential file droidless does not use",
        )),
    }
}

/// The login of the person at this machine: the token in `DROIDLESS_GCLOUD_ACCESS_TOKEN`, else
/// the first credential file there is. `None` when there is no login. Nothing is written or kept.
pub fn person(
    env: &Env,
    transport: Arc<dyn Transport>,
    clock: Arc<dyn Clock>,
    random: Arc<dyn Random>,
) -> Result<Option<Box<dyn TokenSource>>> {
    if let Some(given) = variable(env, TOKEN_VARIABLE) {
        return Ok(Some(Box::new(GivenToken {
            token: Secret::from(given.to_string()),
            clock,
        })));
    }
    for path in candidates(env) {
        if fs::exists(&path) {
            return from_file(&path, transport, clock, random).map(Some);
        }
    }
    Ok(None)
}

#[cfg(test)]
#[path = "user_test.rs"]
mod tests;
