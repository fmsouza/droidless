//! `Play`: sends the calls the generated surface builds, follows their pages, and uploads and
//! downloads their media, all through one `ApiClient`.

use std::io::{self, Write};
use std::path::Path;
use std::sync::Arc;

use droidless_core::{Error, Random, Result, Sleeper, Stage, fs, quoted};
use droidless_google_auth::ApiClient;
use droidless_http::{CHUNK, Media, Protocol, Request, api_error, pages_by, shown_path, upload};
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

use crate::call::{Call, Download};

/// The most pages a list follows before it gives up.
pub const PAGE_LIMIT: usize = 1000;
/// The longest part of a refused content type that the refusal quotes.
const MAX_CONTENT_TYPE: usize = 100;

/// Sends calls with the account's token, minted for the scope of each call's API.
#[derive(Debug)]
pub struct Play {
    pub(crate) client: ApiClient,
    sleeper: Arc<dyn Sleeper>,
}

impl Play {
    /// `sleeper` is where a command that polls Google waits.
    #[must_use]
    pub fn new(client: ApiClient, sleeper: Arc<dyn Sleeper>) -> Self {
        Self { client, sleeper }
    }

    /// Sends `call` and reads its answer as `R`.
    ///
    /// # Errors
    ///
    /// Fails in the `account` stage when Google answers other than 2xx (`api_error`), or with a
    /// body that does not fit `R`; an empty body reads as `{}`.
    pub fn call<R: DeserializeOwned>(&self, call: Call<R>) -> Result<R> {
        let (named, body) = self.send(call.request, &[call.api.scope()])?;
        decode(&named, &body)
    }

    /// Sends `call` and returns its answer as Google sent it, unknown fields and all.
    ///
    /// # Errors
    ///
    /// As [`call`](Self::call), with any JSON accepted.
    pub fn call_value<R>(&self, call: Call<R>) -> Result<serde_json::Value> {
        let (named, body) = self.send(call.request, &[call.api.scope()])?;
        decode(&named, &body)
    }

    /// Sends a paged `call`, then again for each next page, and returns every page in order.
    ///
    /// # Errors
    ///
    /// Fails in the `run` stage when the call is not paged; in the `account` stage as `call`
    /// does for any page, and after `limit` pages or a token that comes back twice.
    pub fn all<R: DeserializeOwned>(&self, call: Call<R>, limit: usize) -> Result<Vec<R>> {
        let named = named(&call.request);
        self.pages(&call, limit)?
            .into_iter()
            .map(|page| decode_value(&named, page))
            .collect()
    }

    /// Uploads `file` as `content_type` to the upload `call` and reads Google's answer as `R`.
    /// Each request is moved to the client, so no chunk is copied on its way out.
    ///
    /// # Errors
    ///
    /// Fails in the `run` stage when the call takes no upload; in the `usage` stage when the
    /// method does not take `content_type`, or as `droidless_http::upload` refuses the file; in
    /// the `config` stage when the file cannot be read; and in the `account` stage as `call` does.
    pub fn upload<R: DeserializeOwned>(
        &self,
        call: Call<R>,
        file: &Path,
        content_type: &str,
        protocol: Protocol,
    ) -> Result<R> {
        let named = named(&call.request);
        let method = named.method.as_str();
        let path = shown_path(named.url.path());
        let Some(spec) = call.media else {
            return Err(
                Error::new(Stage::Run, format!("{method} {path} takes no upload"))
                    .with_fix("report this as a bug"),
            );
        };
        if !spec
            .accept
            .iter()
            .any(|pattern| accepts(pattern, content_type))
        {
            return Err(Error::new(
                Stage::Usage,
                format!(
                    "{method} {path} does not take {}",
                    quoted(content_type, MAX_CONTENT_TYPE)
                ),
            )
            .with_fix(format!("send it as {}", spec.accept.join(" or "))));
        }
        let mut opened = fs::open(file)?;
        let scope = call.api.scope();
        let mut send = |request: Request| self.client.send(request, &[scope]);
        let response = upload(
            &mut send,
            &call.request,
            Media {
                file: &mut opened,
                content_type,
                max_size: Some(spec.max_size),
                protocol,
                chunk: CHUNK,
            },
        )?;
        decode(&named, &response.body)
    }

    /// Streams the media of `call` into `out`, which must not exist, and returns the bytes written.
    ///
    /// # Errors
    ///
    /// Fails in the `account` stage when Google answers other than 2xx, and in the `config` stage
    /// when `out` cannot be written or exists, even when it appeared during the transfer; either
    /// way `out` is left as it was and no temporary stays.
    pub fn download(&self, call: Call<Download>, out: &Path, random: &dyn Random) -> Result<u64> {
        let named = named(&call.request);
        let scope = call.api.scope();
        let mut request = Some(call.request);
        let mut written = 0;
        fs::write_new_with(out, random, &mut |sink| {
            let Some(request) = request.take() else {
                return Err(Error::new(Stage::Run, "the download was written twice")
                    .with_fix("report this as a bug"));
            };
            let mut counting = Counting { sink, count: 0 };
            let response = self.client.stream(request, &[scope], &mut counting)?;
            if !response.ok() {
                return Err(api_error(&named, &response));
            }
            written = counting.count;
            Ok(())
        })?;
        Ok(written)
    }

    /// Where a command that polls Google waits.
    #[must_use]
    pub fn sleeper(&self) -> &dyn Sleeper {
        &*self.sleeper
    }

    /// Sends `request` with a token for `scopes`; the request as errors name it, and the body of
    /// Google's 2xx answer.
    fn send(&self, request: Request, scopes: &[&str]) -> Result<(Request, Vec<u8>)> {
        let named = named(&request);
        let response = self.client.send(request, scopes)?;
        if !response.ok() {
            return Err(api_error(&named, &response));
        }
        Ok((named, response.body))
    }

    /// Every page of the paged `call`, in order, as JSON, with a token for its API's scope.
    pub(crate) fn pages<R>(&self, call: &Call<R>, limit: usize) -> Result<Vec<serde_json::Value>> {
        let Some(paging) = call.paging else {
            let named = named(&call.request);
            return Err(Error::new(
                Stage::Run,
                format!(
                    "{} {} is not a paged list",
                    named.method.as_str(),
                    shown_path(named.url.path())
                ),
            )
            .with_fix("report this as a bug"));
        };
        let scopes = [call.api.scope()];
        let mut send = |request: &Request| self.client.send(request.clone(), &scopes);
        pages_by(&mut send, &call.request, limit, paging)
    }
}

/// The method and URL of `request`, without its body: what an error names.
pub(crate) fn named(request: &Request) -> Request {
    Request::new(request.method, request.url.clone())
}

/// Whether a method that takes `pattern` (`application/octet-stream`, or `image/*` for any
/// image) takes `content_type`.
fn accepts(pattern: &str, content_type: &str) -> bool {
    let essence = content_type.split(';').next().unwrap_or_default().trim();
    let (Some((kind, subtype)), Some((wanted, wanted_subtype))) =
        (essence.split_once('/'), pattern.split_once('/'))
    else {
        return false;
    };
    if !is_token(kind) || !is_token(subtype) || essence.contains('*') {
        return false;
    }
    kind.eq_ignore_ascii_case(wanted)
        && (wanted_subtype == "*" || subtype.eq_ignore_ascii_case(wanted_subtype))
}

/// Whether `text` is one or more RFC 7230 token characters.
fn is_token(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c))
}

/// Google's 2xx answer to `named` as `T`: an empty body is `{}`, and a body that does not fit is
/// the shape error, which names where it stopped fitting but never quotes the value.
pub(crate) fn decode<T: DeserializeOwned>(named: &Request, body: &[u8]) -> Result<T> {
    let body: &[u8] = if body.iter().all(u8::is_ascii_whitespace) {
        b"{}"
    } else {
        body
    };
    serde_json::from_slice(body).map_err(|error| shape(named, &error))
}

/// A page `pages_by` already read as JSON, as `T`.
pub(crate) fn decode_value<T: DeserializeOwned>(
    named: &Request,
    page: serde_json::Value,
) -> Result<T> {
    // Written back as text, so a misfit is named by line and column like any other answer's.
    let text = serde_json::to_vec(&page).map_err(|_| {
        Error::new(Stage::Run, "a page could not be written back as JSON")
            .with_fix("report this as a bug")
    })?;
    decode(named, &text)
}

fn shape(named: &Request, error: &serde_json::Error) -> Error {
    Error::new(
        Stage::Account,
        format!(
            "{} {} answered in a shape droidless does not know (line {}, column {})",
            named.method.as_str(),
            shown_path(named.url.path()),
            error.line(),
            error.column()
        ),
    )
    .with_fix("run droidless live-check, and report it")
}

/// A sink that counts what passes through it.
struct Counting<'a> {
    sink: &'a mut dyn Write,
    count: u64,
}

impl Write for Counting<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.sink.write(bytes)?;
        self.count += u64::try_from(written).unwrap_or(u64::MAX);
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.sink.flush()
    }
}

/// The SHA-256 of the file at `path`, in lower-case hex, read `CHUNK` bytes at a time.
///
/// # Errors
///
/// Fails in the `config` stage when the file cannot be read.
pub fn file_sha256(path: &Path) -> Result<String> {
    let mut file = fs::open(path)?;
    let mut hasher = Sha256::new();
    let mut offset = 0;
    while offset < file.len() {
        let bytes = file.read_at(offset, CHUNK)?;
        if bytes.is_empty() {
            break;
        }
        offset += u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        hasher.update(&bytes);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Compares the SHA-256 Google reports in an upload's `answer` with the file's own. An answer
/// without a string `sha256` passes.
///
/// # Errors
///
/// Fails in the `account` stage when they differ, and in the `config` stage when the file cannot
/// be read.
pub fn verify_upload(file: &Path, answer: &serde_json::Value) -> Result<()> {
    let Some(stored) = answer.get("sha256").and_then(serde_json::Value::as_str) else {
        return Ok(());
    };
    if file_sha256(file)?.eq_ignore_ascii_case(stored) {
        return Ok(());
    }
    Err(Error::new(
        Stage::Account,
        format!(
            "Google stored a file whose SHA-256 differs from {}",
            file.display()
        ),
    )
    .with_fix("discard the edit and upload it again"))
}

#[cfg(test)]
#[path = "client_test.rs"]
mod tests;
