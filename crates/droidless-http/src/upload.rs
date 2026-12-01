//! Google's upload protocols: one media or multipart request, or a resumable session.

use std::collections::HashSet;

use droidless_core::fs::OpenFile;
use droidless_core::{Error, Result, Secret, Stage};

use crate::google::api_error;
use crate::message::{Body, Method, Request, Response, Url};
use crate::trace::shown_path;

/// The largest file sent in one request; Google's guidance for single-request uploads.
pub const SIMPLE_LIMIT: u64 = 5 * 1024 * 1024;
/// The size of a resumable session's chunk.
pub const CHUNK: usize = 8 * 1024 * 1024;

/// Google takes a resumable session's chunks in multiples of this.
const QUANTUM: usize = 256 * 1024;
/// How many 308s in a row, with no failure between them, may end short of the furthest offset
/// one reached.
const MAX_STALLS: u32 = 3;
/// How many times one upload asks where Google stopped after a failed request.
const MAX_QUERIES: u32 = 3;
/// What follows each occurrence of this in a multipart body's parts rules a boundary out.
const BOUNDARY_STEM: &[u8] = b"droidless-";
const AGAIN: &str = "run it again, and report it if it happens again";

/// How a file goes up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    /// One request up to `SIMPLE_LIMIT`, a resumable session above it.
    Auto,
    /// A resumable session whatever the size.
    Resumable,
}

/// The file an upload sends, and how.
#[derive(Debug)]
pub struct Media<'a> {
    pub file: &'a mut OpenFile,
    pub content_type: &'a str,
    /// The largest file this upload takes, when Google sets one.
    pub max_size: Option<u64>,
    pub protocol: Protocol,
    /// The size of a resumable session's chunk: `CHUNK`, or a smaller multiple of 256 KiB in tests.
    pub chunk: usize,
}

/// Uploads `media` to `target`, a request to an `/upload/` path whose body is `Body::Empty` or
/// `Body::Json(metadata)`, and returns Google's 2xx answer.
///
/// Every request is built here and moved into `send`, so no chunk is copied on its way out;
/// callers pass `|request| client.send(request, &[SCOPE])`. Up to `SIMPLE_LIMIT` with
/// `Protocol::Auto` the file goes in one request (`uploadType=media`, or `multipart` with the
/// metadata); otherwise a resumable session takes it in chunks, resuming where Google says it
/// stopped.
pub fn upload(
    send: &mut dyn FnMut(Request) -> Result<Response>,
    target: &Request,
    media: Media<'_>,
) -> Result<Response> {
    check(target, &media)?;
    if media.protocol == Protocol::Auto && media.file.len() <= SIMPLE_LIMIT {
        simple(send, target, media)
    } else {
        resumable(send, target, media)
    }
}

fn usage(cause: impl Into<String>, fix: &str) -> Error {
    Error::new(Stage::Usage, cause).with_fix(fix)
}

/// Refuses, before anything is sent, what Google would refuse or droidless cannot send.
fn check(target: &Request, media: &Media<'_>) -> Result<()> {
    if !target.url.path().starts_with("/upload/") {
        return Err(usage(
            "the upload target is not an /upload/ path",
            "use a path that starts with /upload/",
        ));
    }
    if !matches!(target.body, Body::Empty | Body::Json(_)) {
        return Err(usage(
            "the upload target's body is not JSON metadata",
            "give the metadata as JSON, or no body",
        ));
    }
    if media.content_type.contains(['\r', '\n']) {
        return Err(usage(
            "the upload's content type holds a line break",
            "give a media type such as application/octet-stream",
        ));
    }
    if media.chunk == 0 || !media.chunk.is_multiple_of(QUANTUM) {
        return Err(usage(
            "the upload chunk size is not a positive multiple of 262144",
            "use one",
        ));
    }
    let file = media.file.path().display();
    let size = media.file.len();
    if size == 0 {
        return Err(usage(
            format!("{file} is empty"),
            "upload a file with content",
        ));
    }
    if let Some(max) = media.max_size.filter(|max| size > *max) {
        return Err(usage(
            format!("{file} is {size} bytes; Google takes at most {max} for this upload"),
            "upload a smaller file",
        ));
    }
    Ok(())
}

fn wide(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// Up to `max` bytes of the file from `offset`, all of them unless the file ends first.
fn read(file: &mut OpenFile, offset: u64, max: usize) -> Result<Vec<u8>> {
    let bytes = file.read_at(offset, max)?;
    if wide(bytes.len()) != file.len().saturating_sub(offset).min(wide(max)) {
        return Err(Error::new(
            Stage::Upload,
            format!(
                "{} got shorter while it was uploaded",
                file.path().display()
            ),
        )
        .with_fix("leave the file unchanged until the upload ends"));
    }
    Ok(bytes)
}

/// The whole file in one request: the media alone, or the metadata and the media as
/// `multipart/related`.
fn simple(
    send: &mut dyn FnMut(Request) -> Result<Response>,
    target: &Request,
    media: Media<'_>,
) -> Result<Response> {
    let size = usize::try_from(media.file.len()).unwrap_or(usize::MAX);
    let bytes = read(media.file, 0, size)?;
    let (kind, body) = match &target.body {
        Body::Json(metadata) => {
            let (content_type, bytes) =
                multipart(metadata.to_string().as_bytes(), media.content_type, &bytes);
            (
                "multipart",
                Body::Bytes {
                    content_type,
                    bytes,
                },
            )
        }
        _ => (
            "media",
            Body::Bytes {
                content_type: media.content_type.to_string(),
                bytes,
            },
        ),
    };
    let request = Request {
        method: target.method,
        url: target.url.with_query("uploadType", kind),
        headers: target.headers.clone(),
        bearer: target.bearer.clone(),
        body,
    };
    let response = send(request)?;
    if response.ok() {
        Ok(response)
    } else {
        Err(api_error(target, &response))
    }
}

/// The `multipart/related` content type and body that carry `metadata`, then `bytes`.
fn multipart(metadata: &[u8], content_type: &str, bytes: &[u8]) -> (String, Vec<u8>) {
    let boundary = boundary(&[metadata, bytes]);
    let mut body = Vec::with_capacity(metadata.len() + bytes.len() + 256);
    body.extend_from_slice(
        format!("--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n").as_bytes(),
    );
    body.extend_from_slice(metadata);
    body.extend_from_slice(
        format!("\r\n--{boundary}\r\nContent-Type: {content_type}\r\n\r\n").as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/related; boundary={boundary}"), body)
}

/// `droidless-<n>` with the smallest `n` from 0 that occurs in none of `parts`.
fn boundary(parts: &[&[u8]]) -> String {
    boundary_counted(parts, &mut 0)
}

/// How many digits after the stem count: a `u64` holds every number of 19 digits.
const MAX_DIGITS: usize = 19;

/// `boundary`, adding each byte comparison it makes to `steps`.
///
/// One pass finds each occurrence of the stem. `droidless-<n>` occurs where the digits after a
/// stem start with the digits of `n`, so the run of digits after it (at most 19) rules out every
/// number whose decimal is a prefix of that run; a run starting with `0` rules out only 0.
fn boundary_counted(parts: &[&[u8]], steps: &mut u64) -> String {
    let mut taken: HashSet<u64> = HashSet::new();
    for part in parts {
        let mut at = 0;
        while at < part.len() {
            let mut matched = 0;
            while let Some(wanted) = BOUNDARY_STEM.get(matched) {
                *steps += 1;
                if part.get(at + matched) != Some(wanted) {
                    break;
                }
                matched += 1;
            }
            if matched < BOUNDARY_STEM.len() {
                at += 1;
                continue;
            }
            at += matched;
            let mut number: u64 = 0;
            for (index, byte) in part.iter().skip(at).take(MAX_DIGITS).enumerate() {
                *steps += 1;
                if !byte.is_ascii_digit() {
                    break;
                }
                if index > 0 && number == 0 {
                    // `0` is a whole number: `01` is the prefix of no other.
                    break;
                }
                number = number * 10 + u64::from(byte - b'0');
                taken.insert(number);
            }
        }
    }
    let smallest = (0..).find(|candidate| !taken.contains(candidate));
    format!("droidless-{}", smallest.unwrap_or_default())
}

/// Opens a resumable session, then sends the file to it chunk by chunk.
fn resumable(
    send: &mut dyn FnMut(Request) -> Result<Response>,
    target: &Request,
    media: Media<'_>,
) -> Result<Response> {
    let opening = Request {
        method: target.method,
        url: target.url.with_query("uploadType", "resumable"),
        headers: target.headers.clone(),
        bearer: target.bearer.clone(),
        body: target.body.clone(),
    }
    .header("X-Upload-Content-Type", media.content_type)
    .header("X-Upload-Content-Length", &media.file.len().to_string());
    let response = send(opening)?;
    if !response.ok() {
        return Err(api_error(target, &response));
    }
    let address = session_address(target, &response)?;
    send_chunks(send, &address, target.bearer.as_ref(), media)
}

/// The session's address: an https URL on the target's host under `/upload/`, or nothing is sent.
fn session_address(target: &Request, response: &Response) -> Result<Url> {
    let Some(location) = response.header("location") else {
        return Err(Error::new(
            Stage::Account,
            format!(
                "{} {} answered without an upload address",
                target.method.as_str(),
                shown_path(target.url.path())
            ),
        )
        .with_fix(AGAIN));
    };
    let refused = || {
        let host = url::Url::parse(location)
            .ok()
            .and_then(|url| url.host_str().map(str::to_string))
            .unwrap_or_else(|| "no host".to_string());
        Error::new(
            Stage::Account,
            format!(
                "{} {} answered with an upload address droidless does not use ({host})",
                target.method.as_str(),
                shown_path(target.url.path())
            ),
        )
        .with_fix(AGAIN)
    };
    let address = Url::parse(location).map_err(|_| refused())?;
    if address.host() != target.url.host() || !address.path().starts_with("/upload/") {
        return Err(refused());
    }
    Ok(address)
}

/// Sends the file to the session from byte 0, moving to where each 308 says Google stopped, and
/// asking where that is after a failed request.
fn send_chunks(
    send: &mut dyn FnMut(Request) -> Result<Response>,
    address: &Url,
    bearer: Option<&Secret>,
    media: Media<'_>,
) -> Result<Response> {
    let path = shown_path(address.path());
    let total = media.file.len();
    let mut offset = 0;
    // The furthest offset any 308 reached: a 308 that does not pass it is a stall.
    let mut furthest = 0;
    let mut stalls = 0;
    let mut queries = 0;
    let mut failed = false;
    // A chunk's own error while the status query after it is out; it is returned if that fails.
    let mut held: Option<Error> = None;
    loop {
        let query = failed || offset >= total;
        let mut request = Request::new(Method::Put, address.clone());
        request = if query {
            request.header("Content-Range", &format!("bytes */{total}"))
        } else {
            let bytes = read(media.file, offset, media.chunk)?;
            let last = offset + wide(bytes.len()) - 1;
            request
                .header("Content-Range", &format!("bytes {offset}-{last}/{total}"))
                .body(Body::Bytes {
                    content_type: media.content_type.to_string(),
                    bytes,
                })
        };
        request.bearer = bearer.cloned();
        let response = match send(request) {
            Ok(response) => response,
            Err(error) => {
                if let Some(chunk_error) = held {
                    return Err(chunk_error);
                }
                // The chunk may have failed on its way; ask where Google stopped.
                if !query && queries < MAX_QUERIES {
                    queries += 1;
                    stalls = 0;
                    failed = true;
                    held = Some(error);
                    continue;
                }
                return Err(error);
            }
        };
        let chunk_error = held.take();
        match response.status {
            200..=299 => return Ok(response),
            308 => {
                let next = received(&response, total).ok_or_else(|| {
                    Error::new(
                        Stage::Account,
                        format!("PUT {path} answered 308 with a Range droidless cannot read"),
                    )
                    .with_fix(AGAIN)
                })?;
                if next > furthest {
                    furthest = next;
                    stalls = 0;
                } else {
                    stalls += 1;
                    if stalls == MAX_STALLS {
                        return Err(Error::new(
                            Stage::Account,
                            format!("{path} stopped taking the file at byte {next} of {total}"),
                        )
                        .with_fix(AGAIN));
                    }
                }
                offset = next;
                failed = false;
            }
            404 | 410 => {
                return Err(Error::new(
                    Stage::Account,
                    format!(
                        "PUT {path} answered {}: the upload session ended before the file was sent",
                        response.status
                    ),
                )
                .with_fix("run it again"));
            }
            _ => {
                if let Some(chunk_error) = chunk_error {
                    return Err(chunk_error);
                }
                // A failure ends a row of 308s; the queries bound the failures.
                if queries < MAX_QUERIES {
                    queries += 1;
                    stalls = 0;
                    failed = true;
                } else {
                    return Err(api_error(
                        &Request::new(Method::Put, address.clone()),
                        &response,
                    ));
                }
            }
        }
    }
}

/// Where the next byte goes after a 308: the end of its `Range` plus one, or 0 without a `Range`.
/// `None` when the `Range` cannot be read or holds more than the file.
fn received(response: &Response, total: u64) -> Option<u64> {
    let Some(range) = response.header("range") else {
        return Some(0);
    };
    let (_, end) = range.strip_prefix("bytes=")?.split_once('-')?;
    let next = end.trim().parse::<u64>().ok()?.checked_add(1)?;
    (next <= total).then_some(next)
}

#[cfg(test)]
#[path = "upload_test.rs"]
mod tests;
