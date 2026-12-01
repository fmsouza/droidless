//! Requests and responses, and the URL type that only holds URLs droidless accepts.

use std::fmt;

use droidless_core::{Error, Result, Secret, Stage};

use crate::trace::shown_path;

/// An HTTP method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

impl Method {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }

    /// The method named by `text`, in any case.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        [Self::Get, Self::Post, Self::Put, Self::Patch, Self::Delete]
            .into_iter()
            .find(|method| method.as_str().eq_ignore_ascii_case(text))
    }

    /// Whether a request with this method changes something on the server.
    #[must_use]
    pub const fn changes(self) -> bool {
        !matches!(self, Self::Get)
    }
}

/// An `https` URL on port 443 with a host, no user part and no fragment.
#[derive(Clone, PartialEq, Eq)]
pub struct Url(url::Url);

impl Url {
    pub fn parse(text: &str) -> Result<Self> {
        let refuse = |why: &str| {
            Error::new(
                Stage::Usage,
                format!(
                    "{} is not an https URL droidless accepts: {why}",
                    refused_text(text)
                ),
            )
            .with_fix("use an https URL on port 443 with no user part and no fragment")
        };
        let parsed = url::Url::parse(text).map_err(|_| refuse("it is not a URL"))?;
        if parsed.scheme() != "https" {
            return Err(refuse("only https is accepted"));
        }
        let Some(host) = parsed.host_str() else {
            return Err(refuse("it has no host"));
        };
        if host.ends_with('.') {
            return Err(refuse("the host ends in a dot"));
        }
        if !parsed.username().is_empty() || parsed.password().is_some() {
            return Err(refuse("it has a user or password"));
        }
        if parsed.fragment().is_some() {
            return Err(refuse("it has a fragment"));
        }
        if parsed.port().is_some() {
            return Err(refuse("only port 443 is accepted"));
        }
        Ok(Self(parsed))
    }

    #[must_use]
    pub fn host(&self) -> &str {
        self.0.host_str().unwrap_or_default()
    }

    #[must_use]
    pub fn path(&self) -> &str {
        self.0.path()
    }

    /// The query, without the question mark.
    #[must_use]
    pub fn query(&self) -> Option<&str> {
        self.0.query()
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    /// This URL with `name=value` added after the parameters it has, earlier values of `name` kept.
    #[must_use]
    pub fn append_query(&self, name: &str, value: &str) -> Self {
        let mut changed = self.0.clone();
        changed.query_pairs_mut().append_pair(name, value);
        Self(changed)
    }

    /// This URL with the parameter `name` set to `value`, replacing any that were there.
    #[must_use]
    pub fn with_query(&self, name: &str, value: &str) -> Self {
        let kept: Vec<(String, String)> = self
            .0
            .query_pairs()
            .filter(|(key, _)| key != name)
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect();
        let mut changed = self.0.clone();
        changed.set_query(None);
        changed
            .query_pairs_mut()
            .extend_pairs(kept)
            .append_pair(name, value);
        Self(changed)
    }
}

/// `text` as an error may quote it: without the user and password of its authority, without its
/// query and fragment, and with a purchase token in its path hidden.
fn refused_text(text: &str) -> String {
    let cut = text.find(['?', '#']).map_or(text, |end| &text[..end]);
    let Some((scheme, rest)) = cut.split_once("://") else {
        return cut.to_string();
    };
    let end = rest.find('/').unwrap_or(rest.len());
    let (authority, path) = rest.split_at(end);
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    format!("{scheme}://{host}{}", shown_path(path))
}

/// Shows the host and path and the names of the query's parameters, never their values.
impl fmt::Debug for Url {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "https://{}{}", self.host(), shown_path(self.path()))?;
        let names: Vec<_> = self.0.query_pairs().map(|(name, _)| name).collect();
        if !names.is_empty() {
            write!(f, "?{}", names.join("&"))?;
        }
        Ok(())
    }
}

/// What a request carries.
#[derive(Clone)]
pub enum Body {
    Empty,
    /// Sent as `application/json`.
    Json(serde_json::Value),
    Bytes {
        content_type: String,
        bytes: Vec<u8>,
    },
    /// Sent as `application/x-www-form-urlencoded`; the values are secrets.
    SecretForm(Vec<(String, Secret)>),
}

impl Body {
    #[must_use]
    pub fn content_type(&self) -> Option<&str> {
        match self {
            Self::Empty => None,
            Self::Json(_) => Some("application/json"),
            Self::Bytes { content_type, .. } => Some(content_type),
            Self::SecretForm(_) => Some("application/x-www-form-urlencoded"),
        }
    }
}

impl fmt::Debug for Body {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("Empty"),
            Self::Json(value) => write!(f, "Json({} bytes)", value.to_string().len()),
            Self::Bytes {
                content_type,
                bytes,
            } => {
                write!(f, "Bytes({content_type}, {} bytes)", bytes.len())
            }
            Self::SecretForm(fields) => write!(f, "SecretForm({} fields)", fields.len()),
        }
    }
}

/// A request. Its `Debug` shows the method, the URL, the header names and the body's size.
#[derive(Clone)]
pub struct Request {
    pub method: Method,
    pub url: Url,
    pub headers: Vec<(String, String)>,
    pub bearer: Option<Secret>,
    pub body: Body,
}

impl Request {
    #[must_use]
    pub fn new(method: Method, url: Url) -> Self {
        Self {
            method,
            url,
            headers: Vec::new(),
            bearer: None,
            body: Body::Empty,
        }
    }

    #[must_use]
    pub fn bearer(mut self, token: Secret) -> Self {
        self.bearer = Some(token);
        self
    }

    #[must_use]
    pub fn body(mut self, body: Body) -> Self {
        self.body = body;
        self
    }

    #[must_use]
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }
}

impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.headers.iter().map(|(name, _)| name.as_str()).collect();
        f.debug_struct("Request")
            .field("method", &self.method)
            .field("url", &self.url)
            .field("headers", &names)
            .field("bearer", &self.bearer)
            .field("body", &self.body)
            .finish()
    }
}

/// An answer. Its `Debug` shows the status and the body's length, never the body.
#[derive(Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    /// The first header called `name`, in any case.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// The body as JSON. The error never quotes the body and names no request: callers add that.
    pub fn json(&self) -> Result<serde_json::Value> {
        serde_json::from_slice(&self.body).map_err(|_| {
            Error::new(Stage::Account, "the answer's body is not JSON")
                .with_fix("check the request and Google's status, or try again later")
        })
    }

    #[must_use]
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

impl fmt::Debug for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Response {{ status: {}, body: {} bytes }}",
            self.status,
            self.body.len()
        )
    }
}

#[cfg(test)]
#[path = "message_test.rs"]
mod tests;
