//! A read: one call to the Console's private hosts, sent by `fetch` from inside the Console page,
//! so the page's own cookies and headers go with it and droidless sees none of them.

use droidless_core::{Error, Result, Stage};
use serde_json::Value;

/// The Console's private host a call goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Host {
    /// `playconsoleapps-pa.clients6.google.com`: an app's pages.
    Apps,
    /// `playconsoleplatform-pa.clients6.google.com`: the developer account's pages.
    Platform,
}

impl Host {
    /// `https://` and the host.
    #[must_use]
    pub fn origin(self) -> &'static str {
        match self {
            Self::Apps => "https://playconsoleapps-pa.clients6.google.com",
            Self::Platform => "https://playconsoleplatform-pa.clients6.google.com",
        }
    }
}

/// One call of the Console's own: its host, method, path and protobuf-JSON body.
#[derive(Debug, Clone, PartialEq)]
pub struct Rpc {
    pub host: Host,
    /// `GET` or `POST`.
    pub method: &'static str,
    /// The path below the host, with its query.
    pub path: String,
    pub body: Option<Value>,
}

/// The JavaScript function, run inside the Console page, that builds the headers of a read from
/// what the page holds. It may be `async`. droidless never reads a header's value back.
pub(crate) const CONSOLE_HEADERS_JS: &str =
    r#"async () => ({"content-type": "application/json+protobuf"})"#;

/// What marks the read's script, for a test's `ScriptedPage`.
pub(crate) const READ: &str = "droidless: read";

/// The fix for an answer droidless cannot use.
pub(crate) const CONSOLE_FIX: &str =
    "the Console may have changed; run droidless live-check --web, and report it if it fails";

/// The fix for a session Google no longer accepts.
pub(crate) const SIGN_IN_FIX: &str = "run droidless auth login";

impl Rpc {
    /// The call's URL: the host's origin, or `origin` in its place, then the path.
    pub(crate) fn url(&self, origin: Option<&str>) -> String {
        let origin = origin.unwrap_or(self.host.origin());
        format!("{origin}/{}", self.path.trim_start_matches('/'))
    }

    /// The script that sends the call from the page and answers `{status, body}`. The headers
    /// are built by `CONSOLE_HEADERS_JS` inside the page; the body travels as JSON text.
    pub(crate) fn script(&self, origin: Option<&str>) -> String {
        let url = Value::from(self.url(origin));
        let method = Value::from(self.method);
        let body = self
            .body
            .as_ref()
            .map_or(Value::Null, |body| Value::from(body.to_string()));
        format!(
            "/* {READ} */ (async () => {{ \
             const headers = await ({CONSOLE_HEADERS_JS})(); \
             const response = await fetch({url}, {{method: {method}, headers, credentials: \"include\", body: {body}}}); \
             return {{status: response.status, body: await response.text()}}; \
             }})()"
        )
    }

    /// The call's JSON body, from the script's `{status, body}`. 401 and 403 mean the session is
    /// gone; any other status that is not 2xx is an answer droidless does not know.
    pub(crate) fn answer(&self, answer: &Value) -> Result<Value> {
        let path = &self.path;
        let status = answer.get("status").and_then(Value::as_u64);
        let body = answer.get("body").and_then(Value::as_str);
        let (Some(status), Some(body)) = (status, body) else {
            return Err(Error::new(
                Stage::ConsoleShape,
                format!("the page answered the read of {path} in a shape droidless does not know"),
            )
            .with_fix(CONSOLE_FIX));
        };
        let code = u16::try_from(status).unwrap_or(u16::MAX);
        if matches!(code, 401 | 403) {
            return Err(Error::new(
                Stage::WebSession,
                format!("the Console answered {code} to {path}: the session is gone"),
            )
            .with_fix(SIGN_IN_FIX)
            .with_status(code));
        }
        if !(200..300).contains(&code) {
            return Err(Error::new(
                Stage::ConsoleShape,
                format!("the Console answered {code} to {path}"),
            )
            .with_fix(CONSOLE_FIX)
            .with_status(code));
        }
        serde_json::from_str(body).map_err(|_| {
            Error::new(
                Stage::ConsoleShape,
                format!("the Console's answer to {path} is not JSON"),
            )
            .with_fix(CONSOLE_FIX)
        })
    }
}

#[cfg(test)]
#[path = "rpc_test.rs"]
mod tests;
