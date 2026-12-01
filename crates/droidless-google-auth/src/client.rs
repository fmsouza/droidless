//! The client every API call goes through: it carries the token and gets a new one, once, when
//! Google refuses it.

use std::io::Write;
use std::sync::Arc;

use droidless_core::{Clock, Error, Result, Stage};
use droidless_http::{Failure, GITHUB_SUFFIX, IMAGE_SUFFIX, Request, Response, Transport};

use crate::token::{Cached, Identity, TokenSource};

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
    /// Fails in the `account` stage, before any token is made, for a GitHub Actions host or an image host; and
    /// when no token can be made or no answer comes back.
    pub fn send(&self, request: Request, scopes: &[&str]) -> Result<Response> {
        self.exchange(request, scopes, |request| self.transport.send(request))
    }

    /// Like [`send`](Self::send), but a 2xx body is written to `sink` as it arrives and the
    /// returned body is empty. A 401 comes back whole with nothing written, so the one retry is
    /// safe.
    ///
    /// # Errors
    ///
    /// The same as `send`, and when the sink cannot be written.
    pub fn stream(
        &self,
        request: Request,
        scopes: &[&str],
        sink: &mut dyn Write,
    ) -> Result<Response> {
        self.exchange(request, scopes, |request| {
            self.transport.stream(request, sink)
        })
    }

    /// The request is moved in, never copied: the bearer is set in place and replaced after a 401,
    /// and the quota header is pushed once.
    fn exchange(
        &self,
        mut request: Request,
        scopes: &[&str],
        mut call: impl FnMut(&Request) -> core::result::Result<Response, Failure>,
    ) -> Result<Response> {
        let host = request.url.host();
        if host.ends_with(GITHUB_SUFFIX) || host.ends_with(IMAGE_SUFFIX) {
            return Err(Error::new(
                Stage::Account,
                format!("droidless sends no Google token to {host}"),
            )
            .with_fix("report this as a bug"));
        }
        self.authorize(&mut request, scopes)?;
        let response = call(&request)?;
        if response.status != UNAUTHORIZED {
            return Ok(response);
        }
        self.source.forget();
        self.authorize(&mut request, scopes)?;
        Ok(call(&request)?)
    }

    fn authorize(&self, request: &mut Request, scopes: &[&str]) -> Result<()> {
        let token = self.source.token(scopes)?;
        request.bearer = Some(token.token);
        if let Some(project) = self.source.quota_project()
            && !request
                .headers
                .iter()
                .any(|(name, _)| name == QUOTA_PROJECT_HEADER)
        {
            request
                .headers
                .push((QUOTA_PROJECT_HEADER.to_string(), project));
        }
        Ok(())
    }

    /// The bare transport, for the one request that carries no token: an image from Play's image
    /// host (`droidless_http::IMAGE_SUFFIX`).
    #[must_use]
    pub fn transport(&self) -> &Arc<dyn Transport> {
        &self.transport
    }

    #[must_use]
    pub fn identity(&self) -> Identity {
        self.source.identity()
    }
}

#[cfg(test)]
#[path = "client_test.rs"]
mod tests;
