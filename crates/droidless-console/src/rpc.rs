//! A read: one call to the Console's private hosts, sent by `fetch` from inside the Console page.
//! The injected script uses the page's `SAPISID` cookie there to build the Authorization header;
//! droidless's program never receives the cookie or the hash.

use droidless_core::{Error, Result, Stage};
use serde_json::{Value, json};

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

/// The JavaScript function, run inside the Console page, that builds a read's headers as the
/// Console's own calls send them: `Name:value` lines joined by CRLF, for the `$httpHeaders` query
/// parameter. It answers `{headers}`, or `{missing}` naming what the page lacks: its page data
/// (`startup data`), the `/u/{n}/` account of its address (`account`), or the `SAPISID` cookie
/// (`sign-in`). The cookie and the hash made from it stay in the page: they go only into the
/// headers, which go only into the request, and no answer or error carries them.
pub(crate) const CONSOLE_HEADERS_JS: &str = r#"async () => {
  let page = null;
  try {
    const meta = document.querySelector('meta.initialChunks[itemprop="startupData"]');
    const text = meta ? meta.getAttribute("content") : window.serializedInitialChunks.startupData;
    page = JSON.parse(text)["1"];
  } catch (e) { page = null; }
  const key = page ? page["8"] : null;
  const session = page ? page["27"] : null;
  if (typeof key !== "string" || typeof session !== "string") return {missing: "startup data"};
  const user = /\/console\/u\/(\d+)\//.exec(location.pathname);
  if (!user) return {missing: "account"};
  const cookie = document.cookie.split(";").map((c) => c.trim()).find((c) => c.startsWith("SAPISID="));
  if (!cookie) return {missing: "sign-in"};
  const ts = Math.floor(Date.now() / 1000);
  const text = new TextEncoder().encode(ts + " " + cookie.slice(8) + " " + location.origin);
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-1", text));
  const hash = Array.from(digest, (b) => b.toString(16).padStart(2, "0")).join("");
  return {headers: [
    "Content-Type:application/json+protobuf",
    "X-Goog-AuthUser:" + user[1],
    "Authorization:SAPISIDHASH " + ts + "_" + hash,
    "X-Goog-Api-Key:" + key,
    "X-Play-Console-Session-Id:" + session,
  ].join("\r\n")};
}"#;

/// What marks the read's script, for a test's `ScriptedPage`.
pub(crate) const READ: &str = "droidless: read";

/// The fix for an answer droidless cannot use.
pub(crate) const CONSOLE_FIX: &str =
    "the Console may have changed; run droidless live-check --web, and report it if it fails";

/// The fix for a session Google no longer accepts.
pub(crate) const SIGN_IN_FIX: &str = "run droidless auth login";

/// An app as the Console's bodies name it: `{"1": {"1": developer}, "2": {"1": app}}`.
#[must_use]
pub fn app_ref(developer: &str, app: &str) -> Value {
    json!({"1": {"1": developer}, "2": {"1": app}})
}

impl Rpc {
    /// The page-data read of an app page, `page` being its path below `/v1/developers/apps/`
    /// (`appContent/privacyPolicy`): a `POST` of the app, whose answer is a
    /// [`google.protobuf.Any`](crate::Any).
    #[must_use]
    pub fn startup_data(page: &str, developer: &str, app: &str) -> Rpc {
        Self::startup_data_with(page, json!({"2": app_ref(developer, app)}))
    }

    /// As [`startup_data`](Self::startup_data), for a page that takes a body of its own
    /// (`appContent/policyDeclarations`).
    #[must_use]
    pub fn startup_data_with(page: &str, body: Value) -> Rpc {
        Rpc {
            host: Host::Apps,
            method: "POST",
            path: format!("v1/developers/apps/{page}:startupData"),
            body: Some(body),
        }
    }

    /// The call's URL: the host's origin, or `origin` in its place, then the path.
    pub(crate) fn url(&self, origin: Option<&str>) -> String {
        let origin = origin.unwrap_or(self.host.origin());
        format!("{origin}/{}", self.path.trim_start_matches('/'))
    }

    /// The script that sends the call from the page and answers `{status, body}`, or `{missing}`
    /// when the page cannot build the headers. The headers are built by `CONSOLE_HEADERS_JS`
    /// inside the page and sent in the `$httpHeaders` query parameter, as the Console's own calls
    /// send them; the body travels as JSON text, so the call needs no CORS preflight.
    pub(crate) fn script(&self, origin: Option<&str>) -> String {
        let url = Value::from(self.url(origin));
        let method = Value::from(self.method);
        let body = self
            .body
            .as_ref()
            .map_or(Value::Null, |body| Value::from(body.to_string()));
        format!(
            "/* {READ} */ (async () => {{ \
             const built = await ({CONSOLE_HEADERS_JS})(); \
             if (!built.headers) return {{missing: built.missing}}; \
             const base = {url}; \
             const url = base + (base.includes(\"?\") ? \"&\" : \"?\") + \"$httpHeaders=\" + encodeURIComponent(built.headers); \
             const response = await fetch(url, {{method: {method}, headers: {{\"Accept-Language\": \"en\"}}, credentials: \"include\", body: {body}}}); \
             return {{status: response.status, body: await response.text()}}; \
             }})()"
        )
    }

    /// The call's JSON body, from the script's `{status, body}`. 401 and 403 mean the session is
    /// gone; any other status that is not 2xx is an answer droidless does not know.
    pub(crate) fn answer(&self, answer: &Value) -> Result<Value> {
        let path = &self.path;
        if let Some(missing) = answer.get("missing") {
            return Err(unbuilt(missing));
        }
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

/// The refusal for a page that could not build a read's headers, from the part it lacks.
fn unbuilt(what: &Value) -> Error {
    match what.as_str() {
        Some("sign-in") => Error::new(
            Stage::WebSession,
            "the Console page holds no Google sign-in",
        )
        .with_fix(SIGN_IN_FIX),
        Some("account") => Error::new(
            Stage::ConsoleShape,
            "the page droidless reads from is not under a Console account (/u/N/)",
        )
        .with_fix(CONSOLE_FIX),
        _ => Error::new(Stage::ConsoleShape, "the Console page has no startup data")
            .with_fix(CONSOLE_FIX),
    }
}

#[cfg(test)]
#[path = "rpc_test.rs"]
mod tests;
