//! Paging through a Google list answer.

use std::collections::HashSet;

use droidless_core::{Error, Result, Stage};

use crate::google::api_error;
use crate::message::{Request, Response};
use crate::trace::shown_path;

/// Where a list answer keeps its next page's token, and the query parameter that asks for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paging {
    /// Query `pageToken`, from `nextPageToken`.
    PageToken,
    /// Query `token`, from `tokenPagination.nextPageToken`.
    TokenPagination,
}

impl Paging {
    const fn parameter(self) -> &'static str {
        match self {
            Self::PageToken => "pageToken",
            Self::TokenPagination => "token",
        }
    }

    fn next(self, document: &serde_json::Value) -> Option<String> {
        let holder = match self {
            Self::PageToken => document,
            Self::TokenPagination => document.get("tokenPagination")?,
        };
        holder
            .get("nextPageToken")
            .and_then(serde_json::Value::as_str)
            .filter(|token| !token.is_empty())
            .map(str::to_string)
    }
}

/// Sends `first`, then again with `pageToken=<nextPageToken>` while the answer names a next page,
/// and returns every page's document in order. Fails after `limit` pages, or when a token comes
/// back that was already used.
pub fn pages(
    send: &mut dyn FnMut(&Request) -> Result<Response>,
    first: &Request,
    limit: usize,
) -> Result<Vec<serde_json::Value>> {
    pages_by(send, first, limit, Paging::PageToken)
}

/// `pages` for an answer that keeps its next token where `paging` says.
pub fn pages_by(
    send: &mut dyn FnMut(&Request) -> Result<Response>,
    first: &Request,
    limit: usize,
    paging: Paging,
) -> Result<Vec<serde_json::Value>> {
    let mut documents = Vec::new();
    let mut seen = HashSet::new();
    let mut request = first.clone();
    loop {
        let response = send(&request)?;
        if !response.ok() {
            return Err(api_error(&request, &response));
        }
        let document = response.json()?;
        let next = paging.next(&document);
        documents.push(document);
        let Some(token) = next else {
            return Ok(documents);
        };
        if documents.len() >= limit || !seen.insert(token.clone()) {
            return Err(Error::new(
                Stage::Account,
                format!(
                    "{} did not stop paging after {} pages",
                    shown_path(first.url.path()),
                    documents.len()
                ),
            )
            .with_fix("run it again, and report it if it happens again"));
        }
        request = Request {
            url: first.url.with_query(paging.parameter(), &token),
            ..first.clone()
        };
    }
}

#[cfg(test)]
#[path = "paging_test.rs"]
mod tests;
