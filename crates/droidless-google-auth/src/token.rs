//! What every credential kind produces: an access token, and the cache in front of it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use droidless_core::{Clock, Result, Secret, quoted};
use droidless_http::Response;

/// Google's token endpoint, the only one a key may name.
pub const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";

/// The most bytes of a credential file.
pub const CREDENTIAL_MAX: usize = 64 * 1024;

/// A bearer token and the moment Google stops accepting it.
#[derive(Debug, Clone)]
pub struct AccessToken {
    pub token: Secret,
    pub expires_at: SystemTime,
}

/// Who a credential acts as.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    /// `service-account`, `workload-identity`, `user` or `access-token`.
    pub kind: &'static str,
    pub identity: String,
    pub key_id: Option<String>,
}

/// Something that can make an access token for a set of scopes.
pub trait TokenSource: Send + Sync + std::fmt::Debug {
    fn token(&self, scopes: &[&str]) -> Result<AccessToken>;
    fn identity(&self) -> Identity;
    fn quota_project(&self) -> Option<String> {
        None
    }
}

/// The longest refusal that an error quotes.
const MAX_REFUSAL: usize = 200;

/// The `error` and `error_description` of a token endpoint's answer, when it has them as text.
pub(crate) fn oauth_fields(response: &Response) -> (Option<String>, Option<String>) {
    let Ok(body) = serde_json::from_slice::<serde_json::Value>(&response.body) else {
        return (None, None);
    };
    let text = |key: &str| {
        body.get(key)
            .and_then(serde_json::Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    };
    (text("error"), text("error_description"))
}

/// `<error>: <error_description>` from a token endpoint's answer, and nothing else of it; empty
/// when the answer has no such text. It is on one line, without ` — `, and cut at 200 characters.
#[must_use]
pub fn oauth_refusal(response: &Response) -> String {
    let shown = match oauth_fields(response) {
        (Some(error), Some(description)) => format!("{error}: {description}"),
        (Some(error), None) => error,
        (None, _) => String::new(),
    };
    quoted(&shown, MAX_REFUSAL)
}

/// How long before its end a token is no longer reused.
const MARGIN: Duration = Duration::from_secs(60);

/// A token source that keeps one token per set of scopes until a minute before it ends. The tokens
/// live in memory only.
#[derive(Debug)]
pub struct Cached {
    inner: Box<dyn TokenSource>,
    clock: Arc<dyn Clock>,
    kept: Mutex<HashMap<String, AccessToken>>,
}

impl Cached {
    #[must_use]
    pub fn new(inner: Box<dyn TokenSource>, clock: Arc<dyn Clock>) -> Self {
        Self {
            inner,
            clock,
            kept: Mutex::new(HashMap::new()),
        }
    }

    /// Drops every kept token, so the next `token` asks again.
    pub fn forget(&self) {
        self.lock().clear();
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, AccessToken>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl TokenSource for Cached {
    fn token(&self, scopes: &[&str]) -> Result<AccessToken> {
        let mut sorted = scopes.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        let key = sorted.join(" ");
        let now = self.clock.now();
        if let Some(kept) = self.lock().get(&key)
            && now + MARGIN < kept.expires_at
        {
            return Ok(kept.clone());
        }
        let fresh = self.inner.token(scopes)?;
        self.lock().insert(key, fresh.clone());
        Ok(fresh)
    }

    fn identity(&self) -> Identity {
        self.inner.identity()
    }

    fn quota_project(&self) -> Option<String> {
        self.inner.quota_project()
    }
}

#[cfg(test)]
#[path = "token_test.rs"]
mod tests;
