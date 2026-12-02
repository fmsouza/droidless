//! The `--verbose` trace of every request, with everything secret left out.

use std::fmt;
use std::io::Write;
use std::sync::Arc;

use droidless_core::{Clock, Messages, render_json};

use crate::message::{Body, Request, Response, Url};
use crate::transport::{Failure, Transport};

/// A JSON key (lower-cased, without `_` or `-`) is secret when it ends in one of these words,
/// plural allowed. They are the words of the `secret-fields` lanekeep rule without their
/// underscores; a test reads that rule and fails when the two differ.
const SECRET_WORDS: [&str; 15] = [
    "secret",
    "secretkey",
    "password",
    "passphrase",
    "token",
    "cookie",
    "datakey",
    "apikey",
    "privatekey",
    "privatekeypem",
    "signingkey",
    "keystore",
    "credential",
    "assertion",
    "keydata",
];
/// Names that end in a secret word but are public: Google's paging tokens. They are the
/// `PUBLIC_NAMES` of the `secret-fields` lanekeep rule without their underscores; a test reads that
/// rule and fails when the two differ.
const PUBLIC_NAMES: [&str; 3] = ["pagetoken", "nextpagetoken", "previouspagetoken"];
/// The only headers whose values are traced; every other value is `<redacted>`.
const SHOWN_HEADERS: [&str; 8] = [
    "content-type",
    "content-length",
    "content-encoding",
    "retry-after",
    "date",
    "x-goog-upload-status",
    "user-agent",
    "accept",
];
const REDACTED: &str = "<redacted>";
/// A body longer than this is traced as its length.
const MAX_SHOWN: usize = 16 * 1024;

/// Where trace lines go.
pub trait TraceSink: Send + Sync + fmt::Debug {
    fn line(&self, text: &str);
}

/// `--verbose` writes through the command's own messages.
impl TraceSink for Messages {
    fn line(&self, text: &str) {
        Self::line(self, text);
    }
}

/// A transport that traces every request it passes on.
#[derive(Debug)]
pub struct Traced<T> {
    inner: T,
    sink: Arc<dyn TraceSink>,
    clock: Arc<dyn Clock>,
}

impl<T: Transport> Traced<T> {
    #[must_use]
    pub fn new(inner: T, sink: Arc<dyn TraceSink>, clock: Arc<dyn Clock>) -> Self {
        Self { inner, sink, clock }
    }
}

impl<T: Transport> Traced<T> {
    /// Runs `call`, tracing the request line before it and the answer, or the failure, after it.
    fn traced(
        &self,
        request: &Request,
        call: impl FnOnce() -> core::result::Result<(Response, Option<usize>), Failure>,
    ) -> core::result::Result<Response, Failure> {
        self.sink.line(&format!(
            "> {} {}",
            request.method.as_str(),
            shown_url(&request.url)
        ));
        let start = self.clock.monotonic();
        let result = call();
        let took = self.clock.monotonic().saturating_sub(start).as_millis();
        match result {
            Ok((response, streamed)) => {
                let size = streamed.unwrap_or(response.body.len());
                self.sink
                    .line(&format!("< {} {size} bytes {took} ms", response.status));
                for (name, value) in &request.headers {
                    self.sink
                        .line(&format!("  > {name}: {}", shown_header(name, value)));
                }
                for (name, value) in &response.headers {
                    self.sink
                        .line(&format!("  < {name}: {}", shown_header(name, value)));
                }
                self.body(">", &request.body);
                if streamed.is_none() {
                    // Google's message may echo the path, and with it a purchase token.
                    let shown = hide_path_secrets(&redact_json(&response.body), request.url.path());
                    self.indented("<", &shown);
                }
                Ok(response)
            }
            Err(failure) => {
                let error: &droidless_core::Error = match &failure {
                    Failure::Refused(error) | Failure::Network(error) => error,
                };
                self.sink.line(&format!("< failed: {error}"));
                Err(failure)
            }
        }
    }

    fn body(&self, arrow: &str, body: &Body) {
        match body {
            Body::Empty => {}
            Body::Json(value) => self.indented(arrow, &redact_json(value.to_string().as_bytes())),
            Body::Bytes { bytes, .. } => self.indented(arrow, &format!("<{} bytes>", bytes.len())),
            Body::SecretForm(fields) => {
                let names: Vec<&str> = fields.iter().map(|(name, _)| name.as_str()).collect();
                self.indented(arrow, &format!("<form: {}>", names.join(", ")));
            }
        }
    }

    fn indented(&self, arrow: &str, text: &str) {
        for line in text.lines() {
            self.sink.line(&format!("  {arrow} {line}"));
        }
    }
}

impl<T: Transport> Transport for Traced<T> {
    fn send(&self, request: &Request) -> core::result::Result<Response, Failure> {
        self.traced(request, || {
            self.inner.send(request).map(|response| (response, None))
        })
    }

    fn stream(
        &self,
        request: &Request,
        sink: &mut dyn Write,
    ) -> core::result::Result<Response, Failure> {
        self.traced(request, || {
            let mut counting = Counting {
                inner: sink,
                count: 0,
            };
            let response = self.inner.stream(request, &mut counting)?;
            Ok((response, Some(counting.count)))
        })
    }
}

/// Passes bytes on and counts them.
struct Counting<'a> {
    inner: &'a mut dyn Write,
    count: usize,
}

impl Write for Counting<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let written = self.inner.write(bytes)?;
        self.count += written;
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// `name` lower-cased and without `_` or `-`.
fn normalised(name: &str) -> String {
    name.chars()
        .filter(|c| !matches!(c, '_' | '-'))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether a JSON key or a query parameter holds a secret.
fn is_secret_name(name: &str) -> bool {
    matches!(normalised(name).as_str(), "value" | "privatekeydata") || is_secret_field(name)
}

/// Whether a field name is one the `secret-fields` rule holds a `Secret` for: it ends in a secret
/// word, plural allowed, and is not one of Google's paging tokens.
#[must_use]
pub fn is_secret_field(name: &str) -> bool {
    let name = normalised(name);
    if PUBLIC_NAMES.contains(&name.as_str()) {
        return false;
    }
    let singular = name.strip_suffix('s').unwrap_or(&name);
    SECRET_WORDS
        .iter()
        .any(|word| name.ends_with(word) || singular.ends_with(word))
}

fn shown_header(name: &str, value: &str) -> String {
    if SHOWN_HEADERS
        .iter()
        .any(|shown| shown.eq_ignore_ascii_case(name))
    {
        value.to_string()
    } else {
        REDACTED.to_string()
    }
}

/// The path with the segment after a segment named `tokens` replaced.
pub fn shown_path(path: &str) -> String {
    let mut after_tokens = false;
    let segments: Vec<String> = path
        .split('/')
        .map(|segment| {
            let hide = after_tokens && !segment.is_empty();
            after_tokens = segment.eq_ignore_ascii_case("tokens");
            if hide {
                // `{token}:verb`: the verb is not secret.
                match segment.split_once(':') {
                    Some((_, verb)) => format!("{REDACTED}:{verb}"),
                    None => REDACTED.to_string(),
                }
            } else {
                segment.to_string()
            }
        })
        .collect();
    segments.join("/")
}

/// `text` with every segment of `path` that `shown_path` hides replaced, as it is written in the
/// path and percent-decoded.
pub(crate) fn hide_path_secrets(text: &str, path: &str) -> String {
    let mut shown = text.to_string();
    let mut after_tokens = false;
    for segment in path.split('/') {
        if after_tokens && !segment.is_empty() {
            // The token is the part before the verb's colon.
            let segment = segment.split_once(':').map_or(segment, |(token, _)| token);
            let decoded = url::form_urlencoded::parse(segment.as_bytes())
                .next()
                .map(|(name, _)| name.into_owned());
            for secret in std::iter::once(segment.to_string()).chain(decoded) {
                if !secret.is_empty() {
                    shown = replace_whole(&shown, &secret);
                }
            }
        }
        after_tokens = segment.eq_ignore_ascii_case("tokens");
    }
    shown
}

/// `text` with each occurrence of `secret` replaced unless a letter, a digit, `-`, `_` or `~` sits
/// next to it, so a short token does not hide part of a longer word or number.
fn replace_whole(text: &str, secret: &str) -> String {
    let joins = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '~');
    let mut shown = String::with_capacity(text.len());
    let mut copied = 0;
    for (start, _) in text.match_indices(secret) {
        let end = start + secret.len();
        let before = text[..start].chars().next_back();
        let after = text[end..].chars().next();
        if start < copied || before.is_some_and(joins) || after.is_some_and(joins) {
            continue;
        }
        shown.push_str(&text[copied..start]);
        shown.push_str(REDACTED);
        copied = end;
    }
    shown.push_str(&text[copied..]);
    shown
}

/// The URL with the value of every secret query parameter, and of `key`, replaced.
pub fn shown_url(url: &Url) -> String {
    let mut text = format!("https://{}{}", url.host(), shown_path(url.path()));
    if let Some(query) = url.query() {
        let parts: Vec<String> = query
            .split('&')
            .map(|part| match part.split_once('=') {
                Some((name, _)) if hides_parameter(name) => format!("{name}={REDACTED}"),
                _ => part.to_string(),
            })
            .collect();
        text.push('?');
        text.push_str(&parts.join("&"));
    }
    text
}

fn hides_parameter(raw_name: &str) -> bool {
    let decoded = url::form_urlencoded::parse(raw_name.as_bytes())
        .next()
        .map_or_else(|| raw_name.to_string(), |(name, _)| name.into_owned());
    decoded.eq_ignore_ascii_case("key")
        || decoded.eq_ignore_ascii_case("upload_id")
        || is_secret_name(&decoded)
}

/// Replaces what sits under every key `secret` names, at any depth, with `<redacted>`.
pub fn redact_where(value: &mut serde_json::Value, secret: fn(&str) -> bool) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, child) in map.iter_mut() {
                if secret(key) {
                    *child = serde_json::Value::String(REDACTED.to_string());
                } else {
                    redact_where(child, secret);
                }
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                redact_where(item, secret);
            }
        }
        _ => {}
    }
}

/// A JSON body of at most 16 KiB, pretty-printed with every secret value replaced; for anything
/// else, its length.
#[must_use]
pub fn redact_json(body: &[u8]) -> String {
    if body.is_empty() {
        return "<0 bytes>".to_string();
    }
    if body.len() > MAX_SHOWN {
        return format!("<{} bytes, too long to show>", body.len());
    }
    let Ok(mut value) = serde_json::from_slice::<serde_json::Value>(body) else {
        return format!("<{} bytes, not JSON>", body.len());
    };
    redact_where(&mut value, is_secret_name);
    render_json(&value)
        .map(|text| text.trim_end().to_string())
        .unwrap_or_else(|_| format!("<{} bytes, not shown>", body.len()))
}

#[cfg(test)]
#[path = "trace_test.rs"]
mod tests;
