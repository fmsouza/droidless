//! A service-account key file, and the token source made from it.

use std::sync::Arc;
use std::time::Duration;

use droidless_core::{Clock, Error, Random, Result, Secret, Stage};
use droidless_http::{Body, Method, Request, Transport, Url};
use rsa::PrivateKey;
use rsa::pkcs8::DecodePrivateKey;
use rsa::traits::PublicKeyParts;

use crate::jwt::assertion;
use crate::token::{AccessToken, Identity, TOKEN_URL, TokenSource, oauth_fields, oauth_refusal};

/// The token endpoint that keys made before 2018 name.
const OLD_TOKEN_URL: &str = "https://accounts.google.com/o/oauth2/token";

/// The smallest private key Google issues, in bits.
const MIN_KEY_BITS: usize = 2048;

const JWT_BEARER: &str = "urn:ietf:params:oauth:grant-type:jwt-bearer";

/// A service-account key. Its `Debug` never shows the private key.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct ServiceAccountKey {
    #[serde(rename = "type")]
    kind: String,
    pub client_email: String,
    pub private_key_id: String,
    pub project_id: Option<String>,
    private_key: Secret,
    token_uri: String,
}

fn not_a_key() -> Error {
    Error::new(
        Stage::Config,
        "the file is not a service-account key (a JSON file with type service_account)",
    )
    .with_fix("download a JSON key for the service account from Google Cloud and import it with droidless auth service-account import")
}

fn bad_private_key() -> Error {
    Error::new(
        Stage::Config,
        "the private key in the file is not a PKCS#8 PEM RSA key of at least 2048 bits",
    )
    .with_fix("download a new JSON key for the service account from Google Cloud")
}

fn load(pem: &Secret) -> Option<PrivateKey> {
    let text = std::str::from_utf8(pem.expose()).ok()?;
    PrivateKey::from_pkcs8_pem(text).ok()
}

impl ServiceAccountKey {
    /// Reads a key file. Every refusal is a config error that quotes nothing of the file but the
    /// token endpoint's host.
    pub fn parse(json: &Secret) -> Result<Self> {
        let key: Self = serde_json::from_slice(json.expose()).map_err(|_| not_a_key())?;
        if key.kind != "service_account" {
            return Err(not_a_key());
        }
        if key.token_uri == OLD_TOKEN_URL {
            return Err(Error::new(
                Stage::Config,
                "this key is from before 2018 and names Google's old token endpoint",
            )
            .with_fix("make a new key"));
        }
        if key.token_uri != TOKEN_URL {
            let named = match Url::parse(&key.token_uri) {
                Ok(url) => url.host().to_string(),
                Err(_) => String::from("an address that is not an https URL"),
            };
            return Err(Error::new(
                Stage::Config,
                format!("this key names {named} as its token endpoint, not Google's"),
            )
            .with_fix("do not use this file"));
        }
        let private = load(&key.private_key).ok_or_else(bad_private_key)?;
        if (private.n().bit_width() as usize) < MIN_KEY_BITS {
            return Err(bad_private_key());
        }
        Ok(key)
    }

    pub(crate) fn rsa_key(&self) -> Result<PrivateKey> {
        load(&self.private_key).ok_or_else(bad_private_key)
    }
}

/// Trades a signed assertion for an access token.
#[derive(Debug)]
pub struct ServiceAccountSource {
    key: ServiceAccountKey,
    transport: Arc<dyn Transport>,
    clock: Arc<dyn Clock>,
    random: Arc<dyn Random>,
}

impl ServiceAccountSource {
    #[must_use]
    pub fn new(
        key: ServiceAccountKey,
        transport: Arc<dyn Transport>,
        clock: Arc<dyn Clock>,
        random: Arc<dyn Random>,
    ) -> Self {
        Self {
            key,
            transport,
            clock,
            random,
        }
    }

    fn refused(&self, response: &droidless_http::Response) -> Error {
        let mut cause = format!(
            "Google refused the service account {}",
            self.key.client_email
        );
        let shown = oauth_refusal(response);
        if !shown.is_empty() {
            cause.push_str(&format!(" ({shown})"));
        }
        let fix = if oauth_fields(response).0.as_deref() == Some("invalid_grant") {
            "the key was deleted or this machine's clock is wrong; import a new key with droidless auth service-account import"
        } else {
            "check that the service account and its key still exist, or try again later"
        };
        Error::new(Stage::Account, cause).with_fix(fix)
    }

    fn unreadable(&self) -> Error {
        Error::new(
            Stage::Account,
            format!(
                "Google's answer to the service account {} has no access token",
                self.key.client_email
            ),
        )
        .with_fix("try again later")
    }
}

impl TokenSource for ServiceAccountSource {
    fn token(&self, scopes: &[&str]) -> Result<AccessToken> {
        let now = self.clock.now();
        let signed = assertion(&self.key, scopes, now, &*self.random)?;
        let request =
            Request::new(Method::Post, Url::parse(TOKEN_URL)?).body(Body::SecretForm(vec![
                (
                    String::from("grant_type"),
                    Secret::from(String::from(JWT_BEARER)),
                ),
                (String::from("assertion"), signed),
            ]));
        let response = self.transport.send(&request)?;
        if response.status != 200 {
            return Err(self.refused(&response));
        }
        let body = response.json().map_err(|_| self.unreadable())?;
        let token = body
            .get("access_token")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| self.unreadable())?;
        let lifetime = body
            .get("expires_in")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| self.unreadable())?;
        let expires_at = now
            .checked_add(Duration::from_secs(lifetime))
            .ok_or_else(|| self.unreadable())?;
        Ok(AccessToken {
            token: Secret::from(token.to_string()),
            expires_at,
        })
    }

    fn identity(&self) -> Identity {
        Identity {
            kind: "service-account",
            identity: self.key.client_email.clone(),
            key_id: Some(self.key.private_key_id.clone()),
        }
    }
}

#[cfg(test)]
#[path = "service_account_test.rs"]
mod tests;
