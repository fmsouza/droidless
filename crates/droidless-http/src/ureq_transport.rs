//! The transport that talks to Google over HTTPS. It follows no redirect and uses no proxy.

use std::fmt;
use std::io::{self, Write};
use std::time::Duration;

use droidless_core::{Error, Stage};
use ureq::http;
use zeroize::Zeroizing;

use crate::hosts::{Hosts, IMAGE_SUFFIX};
use crate::message::{Body, Request, Response, Url};
use crate::trace::shown_path;
use crate::transport::{Failure, Transport};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// The whole of a `send`.
const SEND_TIMEOUT: Duration = Duration::from_secs(60);
/// The longest a `stream` waits for the next bytes.
const READ_TIMEOUT: Duration = Duration::from_secs(60);
/// The most a body held in memory may be.
const BODY_LIMIT: u64 = 64 * 1024 * 1024;
const NETWORK_FIX: &str = "check the network and run it again";

/// Sends requests to Google with `ureq` and rustls.
pub struct UreqTransport {
    hosts: Hosts,
    send_agent: ureq::Agent,
    stream_agent: ureq::Agent,
}

impl fmt::Debug for UreqTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UreqTransport")
            .field("hosts", &self.hosts)
            .finish_non_exhaustive()
    }
}

impl UreqTransport {
    /// A transport that reaches `hosts` and names itself `user_agent`.
    #[must_use]
    pub fn new(hosts: Hosts, user_agent: &str) -> Self {
        // The defaults read the environment (`HTTPS_PROXY`), so a proxy is switched off by hand.
        let base = || {
            ureq::Agent::config_builder()
                .proxy(None)
                .max_redirects(0)
                .http_status_as_error(false)
                .user_agent(user_agent)
                .timeout_connect(Some(CONNECT_TIMEOUT))
        };
        let send_agent = base().timeout_global(Some(SEND_TIMEOUT)).build().into();
        let stream_agent = base().timeout_per_read(Some(READ_TIMEOUT)).build().into();
        Self {
            hosts,
            send_agent,
            stream_agent,
        }
    }

    /// Sends the request and returns the answer's head and unread body.
    fn exchange(
        &self,
        agent: &ureq::Agent,
        request: &Request,
    ) -> Result<http::Response<ureq::Body>, Failure> {
        self.hosts
            .check_request(request)
            .map_err(Failure::Refused)?;
        let method = request.method.as_str();
        let host = request.url.host();
        let (wire, body) = self.build(request).map_err(Failure::Refused)?;
        let (parts, ()) = wire.into_parts();
        let answer = agent
            .run(http::Request::from_parts(parts, body.as_slice()))
            .map_err(|error| Failure::Network(network_error(method, host, &error)))?;
        let status = answer.status().as_u16();
        // Google answers an upload's "resume incomplete" with a 308 that has no `Location`.
        let resume_incomplete = status == 308 && answer.headers().get("location").is_none();
        if (300..400).contains(&status) && !resume_incomplete {
            let target = redirect_host(&answer).unwrap_or_else(|| host.to_string());
            return Err(Failure::Refused(
                Error::new(
                    Stage::Account,
                    format!(
                        "{method} {} answered {status} with a redirect to {target}",
                        shown_target(&request.url)
                    ),
                )
                .with_fix("droidless follows none")
                .with_status(status),
            ));
        }
        Ok(answer)
    }

    fn build(&self, request: &Request) -> Result<(http::Request<()>, Zeroizing<Vec<u8>>), Error> {
        let method = request.method.as_str();
        let refuse = |why: &str| {
            Error::new(
                Stage::Run,
                format!(
                    "{method} {} was not sent: {why}",
                    shown_target(&request.url)
                ),
            )
            .with_fix("remove the header or fix its name and value")
        };
        let mut builder = http::Request::builder()
            .method(method)
            .uri(self.hosts.route(&request.url));
        for (name, value) in &request.headers {
            if name.eq_ignore_ascii_case("authorization") {
                return Err(refuse("the caller set Authorization itself"));
            }
            builder = builder.header(name.as_str(), value.as_str());
        }
        if let Some(content_type) = request.body.content_type() {
            builder = builder.header("content-type", content_type);
        }
        if let Some(token) = &request.bearer {
            let mut value = Zeroizing::new(b"Bearer ".to_vec());
            value.extend_from_slice(token.expose());
            let mut value = http::HeaderValue::from_bytes(&value)
                .map_err(|_| refuse("the bearer token is not a valid header value"))?;
            value.set_sensitive(true);
            builder = builder.header("authorization", value);
        }
        let body = encode(&request.body).map_err(|why| refuse(&why))?;
        let wire = builder
            .body(())
            .map_err(|_| refuse("a header name or value is not valid"))?;
        Ok((wire, body))
    }
}

/// The bytes a body puts on the wire; they may hold secrets, so they are wiped when dropped.
fn encode(body: &Body) -> Result<Zeroizing<Vec<u8>>, String> {
    match body {
        Body::Empty => Ok(Zeroizing::new(Vec::new())),
        Body::Json(value) => serde_json::to_vec(value)
            .map(Zeroizing::new)
            .map_err(|_| "the JSON body could not be encoded".to_string()),
        Body::Bytes { bytes, .. } => Ok(Zeroizing::new(bytes.clone())),
        Body::SecretForm(fields) => {
            let mut form = url::form_urlencoded::Serializer::new(String::new());
            for (name, value) in fields {
                let text = std::str::from_utf8(value.expose())
                    .map_err(|_| "a form value is not text".to_string())?;
                form.append_pair(name, text);
            }
            Ok(Zeroizing::new(form.finish().into_bytes()))
        }
    }
}

/// What went wrong, in words that hold nothing of the request.
fn network_error(method: &str, host: &str, error: &ureq::Error) -> Error {
    let what = match error {
        ureq::Error::Timeout(_) => "the request timed out".to_string(),
        ureq::Error::HostNotFound => "the host was not found".to_string(),
        ureq::Error::Io(io) => format!("the connection failed ({})", io.kind()),
        ureq::Error::Tls(_) | ureq::Error::Rustls(_) => "the TLS handshake failed".to_string(),
        _ => "the connection failed".to_string(),
    };
    Error::new(Stage::Account, format!("{method} {host}: {what}")).with_fix(NETWORK_FIX)
}

/// Only the host of the `Location` header, never its path or query.
fn redirect_host(answer: &http::Response<ureq::Body>) -> Option<String> {
    let location = answer.headers().get("location")?.to_str().ok()?;
    let parsed = url::Url::parse(location).ok()?;
    parsed.host_str().map(str::to_string)
}

fn read_error(method: &str, host: &str, error: &io::Error) -> Error {
    Error::new(
        Stage::Account,
        format!(
            "{method} {host}: reading the answer failed ({})",
            error.kind()
        ),
    )
    .with_fix(NETWORK_FIX)
}

/// What an error says a request went to: its path, except for an image host, whose paths are
/// opaque and long, where it is the host alone.
fn shown_target(url: &Url) -> String {
    if url.host().ends_with(IMAGE_SUFFIX) {
        url.host().to_string()
    } else {
        shown_path(url.path())
    }
}

fn too_large(request: &Request) -> Failure {
    Failure::Refused(
        Error::new(
            Stage::Account,
            format!(
                "{} {} answered more than 64 MiB",
                request.method.as_str(),
                shown_target(&request.url)
            ),
        )
        .with_fix("download it with `stream` instead of holding it in memory"),
    )
}

fn head(answer: &http::Response<ureq::Body>) -> (u16, Vec<(String, String)>) {
    let headers = answer
        .headers()
        .iter()
        .filter_map(|(name, value)| {
            value
                .to_str()
                .ok()
                .map(|value| (name.as_str().to_string(), value.to_string()))
        })
        .collect();
    (answer.status().as_u16(), headers)
}

/// Reads the whole body, up to the limit.
fn read_all(
    request: &Request,
    mut answer: http::Response<ureq::Body>,
) -> Result<Response, Failure> {
    let (status, headers) = head(&answer);
    let body = answer
        .body_mut()
        .with_config()
        .limit(BODY_LIMIT)
        .read_to_vec()
        .map_err(|error| match error {
            ureq::Error::BodyExceedsLimit(_) => too_large(request),
            other => Failure::Network(network_error(
                request.method.as_str(),
                request.url.host(),
                &other,
            )),
        })?;
    Ok(Response {
        status,
        headers,
        body,
    })
}

impl Transport for UreqTransport {
    fn send(&self, request: &Request) -> Result<Response, Failure> {
        let answer = self.exchange(&self.send_agent, request)?;
        read_all(request, answer)
    }

    fn stream(&self, request: &Request, sink: &mut dyn Write) -> Result<Response, Failure> {
        let mut answer = self.exchange(&self.stream_agent, request)?;
        let (status, headers) = head(&answer);
        if !(200..300).contains(&status) {
            return read_all(request, answer);
        }
        let mut reader = answer.body_mut().as_reader();
        copy(&mut reader, sink).map_err(|error| match error {
            Copy::Sink(error) => Failure::Refused(
                Error::new(
                    Stage::Run,
                    format!("the download could not be written: {error}"),
                )
                .with_fix("check that the destination can be written"),
            ),
            Copy::Source(error) => Failure::Network(read_error(
                request.method.as_str(),
                request.url.host(),
                &error,
            )),
        })?;
        Ok(Response {
            status,
            headers,
            body: Vec::new(),
        })
    }
}

enum Copy {
    Source(io::Error),
    Sink(io::Error),
}

/// `io::copy`, telling a failing source from a failing sink.
fn copy(source: &mut dyn io::Read, sink: &mut dyn Write) -> Result<(), Copy> {
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = match source.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(Copy::Source(error)),
        };
        let chunk = buffer.get(..read).unwrap_or_default();
        sink.write_all(chunk).map_err(Copy::Sink)?;
    }
}

#[cfg(test)]
#[path = "ureq_transport_test.rs"]
mod tests;
