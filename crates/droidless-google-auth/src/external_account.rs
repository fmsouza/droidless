//! Workload identity federation: Google's `external_account` files and GitHub Actions' OIDC token,
//! traded at Google's STS (and, for a service account, at IAM Credentials) for an access token.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use droidless_core::{Clock, Env, Error, Result, Secret, Stage, fs, parse_rfc3339};
use droidless_http::{Body, GITHUB_SUFFIX, Method, Request, Transport, Url, api_error};

use crate::token::{AccessToken, CREDENTIAL_MAX, Identity, TokenSource, oauth_refusal};

const STS_URL: &str = "https://sts.googleapis.com/v1/token";
const IMPERSONATE_PREFIX: &str =
    "https://iamcredentials.googleapis.com/v1/projects/-/serviceAccounts/";
const IMPERSONATE_SUFFIX: &str = ":generateAccessToken";
const CLOUD_PLATFORM: &str = "https://www.googleapis.com/auth/cloud-platform";
const GRANT_TYPE: &str = "urn:ietf:params:oauth:grant-type:token-exchange";
const ACCESS_TOKEN_TYPE: &str = "urn:ietf:params:oauth:token-type:access_token";
const JWT_TYPE: &str = "urn:ietf:params:oauth:token-type:jwt";
const REQUEST_URL: &str = "ACTIONS_ID_TOKEN_REQUEST_URL";
const REQUEST_TOKEN: &str = "ACTIONS_ID_TOKEN_REQUEST_TOKEN";

/// Where the subject token comes from.
#[derive(Debug, Clone)]
enum Source {
    File {
        path: PathBuf,
        field: Option<String>,
    },
    Url {
        url: Url,
        bearer: Option<Secret>,
        field: Option<String>,
    },
}

/// A workload identity: what to ask Google's STS for and where to get the token to trade.
#[derive(Debug, Clone)]
pub struct ExternalAccount {
    sts_audience: String,
    /// What a URL source is asked to put in its token; none when the file's URL says so itself.
    subject_audience: Option<String>,
    subject_token_type: String,
    impersonate: Option<String>,
    source: Source,
}

#[derive(serde::Deserialize)]
struct FileConfig {
    #[serde(rename = "type")]
    kind: String,
    audience: String,
    subject_token_type: String,
    token_url: String,
    service_account_impersonation_url: Option<String>,
    credential_source: CredentialSource,
}

#[derive(serde::Deserialize)]
struct CredentialSource {
    file: Option<String>,
    url: Option<String>,
    headers: Option<HashMap<String, Secret>>,
    format: Option<Format>,
}

#[derive(serde::Deserialize)]
struct Format {
    #[serde(rename = "type")]
    kind: String,
    subject_token_field_name: Option<String>,
}

/// A refusal of a federation file. It names what is wrong and quotes nothing of the file.
fn refused(what: &str) -> Error {
    Error::new(Stage::Config, format!("this workload identity file {what}"))
        .with_fix("droidless takes a token file or GitHub Actions")
}

/// A URL from a federation file or from GitHub's variable: a bad one is a bad credential, not a
/// bad command line. The error says where the URL came from.
fn credential_url(text: &str, origin: &str) -> Result<Url> {
    Url::parse(text).map_err(|e| {
        let e = e.restaged(Stage::Usage, Stage::Config);
        Error::new(e.stage(), format!("{origin}: {}", e.cause()))
            .with_fix("use an https URL on port 443 with no user part and no fragment")
    })
}

const FILE_URL: &str = "the workload identity file's credential_source.url";
const FILE_IMPERSONATION: &str = "the workload identity file's service_account_impersonation_url";

fn field_of(format: Option<Format>) -> Result<Option<String>> {
    match format {
        None => Ok(None),
        Some(format) if format.kind == "text" => Ok(None),
        Some(Format {
            kind,
            subject_token_field_name: Some(name),
        }) if kind == "json" => Ok(Some(name)),
        Some(_) => Err(refused("has a token format droidless does not read")),
    }
}

fn bearer_of(headers: Option<HashMap<String, Secret>>) -> Result<Option<Secret>> {
    let mut bearer = None;
    for (name, value) in headers.unwrap_or_default() {
        let token = std::str::from_utf8(value.expose())
            .ok()
            .and_then(|text| text.strip_prefix("Bearer "));
        match token {
            Some(token) if name.eq_ignore_ascii_case("authorization") => {
                bearer = Some(Secret::from(token.to_string()));
            }
            _ => return Err(refused("sets a header other than a bearer Authorization")),
        }
    }
    Ok(bearer)
}

fn impersonated(url: &str) -> Result<String> {
    let email = url
        .strip_prefix(IMPERSONATE_PREFIX)
        .and_then(|rest| rest.strip_suffix(IMPERSONATE_SUFFIX))
        .filter(|email| is_email(email))
        .ok_or_else(|| refused("names an impersonation endpoint that is not Google's"))?;
    credential_url(url, FILE_IMPERSONATION)?;
    Ok(email.to_string())
}

/// `name@host` of letters, digits and `._+-` only, so the address is one clean path segment.
fn is_email(text: &str) -> bool {
    let clean = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-'))
    };
    text.split_once('@')
        .is_some_and(|(name, host)| clean(name) && clean(host))
}

impl ExternalAccount {
    /// Reads Google's `external_account` file. Every refusal is a config error that names what is
    /// wrong, never quotes a secret of the file, and for a bad URL says which field held it.
    pub fn parse(json: &Secret) -> Result<Self> {
        let file: FileConfig = serde_json::from_slice(json.expose())
            .map_err(|_| refused("is not an external_account file"))?;
        if file.kind != "external_account" {
            return Err(refused("is not an external_account file"));
        }
        if file.token_url != STS_URL {
            return Err(refused("names a token endpoint that is not Google's"));
        }
        let impersonate = file
            .service_account_impersonation_url
            .as_deref()
            .map(impersonated)
            .transpose()?;
        let CredentialSource {
            file: path,
            url,
            headers,
            format,
        } = file.credential_source;
        let source = match (path, url) {
            (Some(path), None) if headers.is_none() => {
                let path = PathBuf::from(path);
                // A relative path would be read from wherever droidless runs, not where the file
                // was made.
                if !path.is_absolute() {
                    return Err(Error::new(
                        Stage::Config,
                        "this workload identity file names its token file by a relative path",
                    )
                    .with_fix("give credential_source.file as an absolute path"));
                }
                Source::File {
                    path,
                    field: field_of(format)?,
                }
            }
            (None, Some(url)) => {
                let url = credential_url(&url, FILE_URL)?;
                if !url.host().ends_with(GITHUB_SUFFIX) {
                    return Err(refused(
                        "asks for its token at a host that is not GitHub Actions",
                    ));
                }
                Source::Url {
                    url,
                    bearer: bearer_of(headers)?,
                    field: field_of(format)?,
                }
            }
            _ => {
                return Err(refused(
                    "reads its token in a way droidless does not support",
                ));
            }
        };
        Ok(Self {
            sts_audience: file.audience,
            subject_audience: None,
            subject_token_type: file.subject_token_type,
            impersonate,
            source,
        })
    }

    /// The identity of a job in GitHub Actions: `provider` is the workload identity provider's full
    /// name and `service_account` the account the job acts as.
    pub fn github(provider: &str, service_account: &str, env: &Env) -> Result<Self> {
        if !is_provider(provider) {
            return Err(Error::new(
                Stage::Config,
                "DROIDLESS_WIF_PROVIDER is not a provider's full name",
            )
            .with_fix("use projects/<number>/locations/global/workloadIdentityPools/<pool>/providers/<id>"));
        }
        if !is_email(service_account) {
            return Err(Error::new(
                Stage::Config,
                "DROIDLESS_WIF_SERVICE_ACCOUNT is not a service account's email",
            )
            .with_fix("use name@project.iam.gserviceaccount.com"));
        }
        let value = |name: &str| env.get(name).filter(|value| !value.is_empty());
        let (Some(url), Some(token)) = (value(REQUEST_URL), value(REQUEST_TOKEN)) else {
            return Err(Error::new(
                Stage::Config,
                "this job cannot ask GitHub for an identity token",
            )
            .with_fix("add \"permissions: id-token: write\" to it"));
        };
        let url = credential_url(url, REQUEST_URL)?;
        // The transport admits other hosts too (Play's image hosts), so the token is kept to
        // GitHub's here, as `parse` does for a file's URL.
        if !url.host().ends_with(GITHUB_SUFFIX) {
            return Err(Error::new(
                Stage::Config,
                format!("{REQUEST_URL} is not a GitHub Actions host"),
            )
            .with_fix("run droidless in a GitHub Actions job"));
        }
        Ok(Self {
            sts_audience: format!("//iam.googleapis.com/{provider}"),
            subject_audience: Some(format!("https://iam.googleapis.com/{provider}")),
            subject_token_type: JWT_TYPE.to_string(),
            impersonate: Some(service_account.to_string()),
            source: Source::Url {
                // GitHub's runner sets this variable; the check above keeps it under GITHUB_SUFFIX
                // (GitHub Enterprise Server is not supported), and whoever can set it already holds
                // the request token it is sent with.
                url,
                bearer: Some(Secret::from(token.to_string())),
                field: Some(String::from("value")),
            },
        })
    }
}

/// `projects/<number>/locations/global/workloadIdentityPools/<pool>/providers/<id>`.
fn is_provider(text: &str) -> bool {
    let parts: Vec<&str> = text.split('/').collect();
    let [
        projects,
        number,
        locations,
        global,
        pools,
        pool,
        providers,
        id,
    ] = parts.as_slice()
    else {
        return false;
    };
    *projects == "projects"
        && !number.is_empty()
        && number.bytes().all(|b| b.is_ascii_digit())
        && *locations == "locations"
        && *global == "global"
        && *pools == "workloadIdentityPools"
        && *providers == "providers"
        && [pool, id].iter().all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
        })
}

/// Trades the subject token for an access token, and that for the service account's.
#[derive(Debug)]
pub struct ExternalAccountSource {
    account: ExternalAccount,
    transport: Arc<dyn Transport>,
    clock: Arc<dyn Clock>,
}

fn trimmed(secret: &Secret) -> Secret {
    Secret::new(secret.expose().trim_ascii().to_vec())
}

fn json_field(body: &Secret, name: &str) -> Option<Secret> {
    let json: serde_json::Value = serde_json::from_slice(body.expose()).ok()?;
    json.get(name)
        .and_then(serde_json::Value::as_str)
        .map(|text| Secret::from(text.to_string()))
}

impl ExternalAccountSource {
    #[must_use]
    pub fn new(
        account: ExternalAccount,
        transport: Arc<dyn Transport>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            account,
            transport,
            clock,
        }
    }

    fn unreadable(&self, what: &str) -> Error {
        Error::new(Stage::Account, format!("{what} has no access token"))
            .with_fix("try again later")
    }

    fn no_subject(&self, what: &str) -> Error {
        Error::new(Stage::Config, format!("the token {what}"))
            .with_fix("check that the job or the file that writes the token ran first")
    }

    /// Step 1: the token that proves who this job is.
    fn subject_token(&self) -> Result<Secret> {
        let found = match &self.account.source {
            Source::File { path, field } => {
                let content = fs::read_secret_file(path, CREDENTIAL_MAX)?;
                match field {
                    None => Some(trimmed(&content)),
                    Some(name) => {
                        Some(json_field(&content, name).ok_or_else(|| {
                            self.no_subject(&format!("file has no \"{name}\" text"))
                        })?)
                    }
                }
            }
            Source::Url { url, bearer, field } => {
                let url = match &self.account.subject_audience {
                    Some(audience) => url.with_query("audience", audience),
                    None => url.clone(),
                };
                let mut request = Request::new(Method::Get, url);
                if let Some(bearer) = bearer {
                    request = request.bearer(bearer.clone());
                }
                let response = self.transport.send(&request)?;
                if response.status != 200 {
                    return Err(Error::new(
                        Stage::Account,
                        format!(
                            "GitHub answered {} when asked for an identity token",
                            response.status
                        ),
                    )
                    .with_fix("run the job again, and check GitHub's status if it keeps failing"));
                }
                let body = Secret::new(response.body);
                let found = match field {
                    Some(name) => json_field(&body, name),
                    None => Some(trimmed(&body)),
                };
                Some(found.ok_or_else(|| {
                    Error::new(Stage::Account, "GitHub's answer has no identity token")
                        .with_fix("try the job again")
                })?)
            }
        };
        match found {
            Some(token) if !token.expose().trim_ascii().is_empty() => Ok(token),
            _ => Err(self.no_subject("is empty")),
        }
    }

    /// The fix of both Google refusals.
    fn fix(&self) -> String {
        match self.account.impersonate.as_deref() {
            Some(who) => format!(
                "check the pool's attribute condition and that {who} lets this identity act as it"
            ),
            None => String::from("check the pool's attribute condition"),
        }
    }

    /// Step 2: Google's STS.
    fn exchange(&self, subject: Secret, scopes: &[&str]) -> Result<AccessToken> {
        let scope = if self.account.impersonate.is_some() {
            CLOUD_PLATFORM.to_string()
        } else {
            scopes.join(" ")
        };
        let text = |value: &str| Secret::from(value.to_string());
        let request =
            Request::new(Method::Post, Url::parse(STS_URL)?).body(Body::SecretForm(vec![
                (String::from("grant_type"), text(GRANT_TYPE)),
                (String::from("audience"), text(&self.account.sts_audience)),
                (
                    String::from("requested_token_type"),
                    text(ACCESS_TOKEN_TYPE),
                ),
                (
                    String::from("subject_token_type"),
                    text(&self.account.subject_token_type),
                ),
                (String::from("subject_token"), subject),
                (String::from("scope"), Secret::from(scope)),
            ]));
        let response = self.transport.send(&request)?;
        if response.status != 200 {
            let mut cause = String::from("Google refused the workload identity");
            let shown = oauth_refusal(&response);
            if !shown.is_empty() {
                cause.push_str(&format!(" ({shown})"));
            }
            return Err(Error::new(Stage::Account, cause).with_fix(self.fix()));
        }
        let unreadable = || self.unreadable("Google's answer to the workload identity");
        let body = response.json().map_err(|_| unreadable())?;
        let token = body
            .get("access_token")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(unreadable)?;
        let lifetime = body
            .get("expires_in")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(unreadable)?;
        let expires_at = self
            .clock
            .now()
            .checked_add(Duration::from_secs(lifetime))
            .ok_or_else(unreadable)?;
        Ok(AccessToken {
            token: Secret::from(token.to_string()),
            expires_at,
        })
    }

    /// Step 3: the access token of the service account the identity may act as.
    fn impersonate(&self, email: &str, sts: AccessToken, scopes: &[&str]) -> Result<AccessToken> {
        let url = credential_url(
            &format!("{IMPERSONATE_PREFIX}{email}{IMPERSONATE_SUFFIX}"),
            FILE_IMPERSONATION,
        )?;
        let request = Request::new(Method::Post, url)
            .bearer(sts.token)
            .body(Body::Json(
                serde_json::json!({"lifetime": "3600s", "scope": scopes}),
            ));
        let response = self.transport.send(&request)?;
        if response.status != 200 {
            return Err(
                Error::new(Stage::Account, api_error(&request, &response).cause())
                    .with_fix(self.fix()),
            );
        }
        let unreadable = || self.unreadable(&format!("Google's answer for {email}"));
        let body = response.json().map_err(|_| unreadable())?;
        let token = body
            .get("accessToken")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(unreadable)?;
        let expires_at = body
            .get("expireTime")
            .and_then(serde_json::Value::as_str)
            .and_then(parse_rfc3339)
            .ok_or_else(unreadable)?;
        Ok(AccessToken {
            token: Secret::from(token.to_string()),
            expires_at,
        })
    }
}

impl TokenSource for ExternalAccountSource {
    fn token(&self, scopes: &[&str]) -> Result<AccessToken> {
        let subject = self.subject_token()?;
        let sts = self.exchange(subject, scopes)?;
        match &self.account.impersonate {
            Some(email) => self.impersonate(email, sts, scopes),
            None => Ok(sts),
        }
    }

    fn identity(&self) -> Identity {
        Identity {
            kind: "workload-identity",
            identity: self
                .account
                .impersonate
                .clone()
                .unwrap_or_else(|| self.account.sts_audience.clone()),
            key_id: None,
        }
    }
}

#[cfg(test)]
#[path = "external_account_test.rs"]
mod tests;
