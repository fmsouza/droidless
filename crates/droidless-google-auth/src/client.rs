//! The client every API call goes through: it carries the token and gets a new one, once, when
//! Google refuses it.

use std::sync::Arc;

use droidless_core::{Clock, Error, Result, Stage};
use droidless_http::{Request, Response, Transport};

use crate::token::{Cached, Identity, TokenSource};

/// GitHub's identity token hosts: a Google token never goes there.
const GITHUB_HOST_SUFFIX: &str = ".actions.githubusercontent.com";
/// Bills a person's login's API calls to their quota project.
const QUOTA_PROJECT_HEADER: &str = "x-goog-user-project";
const UNAUTHORIZED: u16 = 401;

/// Sends requests with a token of its source, kept in a cache for the client's life.
#[derive(Debug)]
pub struct ApiClient {
    transport: Arc<dyn Transport>,
    source: Cached,
}

impl ApiClient {
    #[must_use]
    pub fn new(
        transport: Arc<dyn Transport>,
        source: Box<dyn TokenSource>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            transport,
            source: Cached::new(source, clock),
        }
    }

    /// Sends `request` with a token for `scopes`, and the source's quota project when it has one.
    /// When Google answers 401, it gets one new token and sends the request once more. The answer
    /// comes back whatever its status: a caller turns a non-2xx into `api_error`.
    ///
    /// # Errors
    ///
    /// Fails in the `account` stage, before any token is made, for a GitHub Actions host; and
    /// when no token can be made or no answer comes back.
    pub fn send(&self, request: Request, scopes: &[&str]) -> Result<Response> {
        let host = request.url.host();
        if host.ends_with(GITHUB_HOST_SUFFIX) {
            return Err(Error::new(
                Stage::Account,
                format!("droidless sends no Google token to {host}"),
            )
            .with_fix("report this as a bug"));
        }
        let response = self.attempt(request.clone(), scopes)?;
        if response.status != UNAUTHORIZED {
            return Ok(response);
        }
        self.source.forget();
        self.attempt(request, scopes)
    }

    fn attempt(&self, request: Request, scopes: &[&str]) -> Result<Response> {
        let token = self.source.token(scopes)?;
        let mut request = request.bearer(token.token);
        if let Some(project) = self.source.quota_project() {
            request = request.header(QUOTA_PROJECT_HEADER, &project);
        }
        Ok(self.transport.send(&request)?)
    }

    #[must_use]
    pub fn identity(&self) -> Identity {
        self.source.identity()
    }
}

#[cfg(test)]
#[path = "client_test.rs"]
mod tests;
