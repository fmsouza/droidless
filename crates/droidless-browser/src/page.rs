//! One page of the browser, driven through the DevTools protocol, and the `Page` trait the
//! Console steps drive it through.
//!
//! `CdpPage` speaks to its page as one flattened session on the browser's connection. Events are
//! kept by method, whatever session sent them (see `Cdp::events`), so a `Browser` drives one page
//! at a time.

use std::path::{Path, PathBuf};
use std::time::Duration;

use droidless_core::{Error, Result, Secret, Stage, quoted};
use serde_json::{Value, json};

use crate::Browser;
use crate::launch::unexpected;

/// How long a navigation waits for its page to load.
const LOAD_WAIT: Duration = Duration::from_secs(60);

/// How often `wait_until` evaluates its script.
const WAIT_POLL: Duration = Duration::from_millis(250);

/// How much of the browser's own text an error quotes.
const QUOTED: usize = 200;

/// What the Console steps do to a page.
pub trait Page {
    /// Opens `url` and waits up to 60 s for its load event.
    fn navigate(&mut self, url: &str) -> Result<()>;
    /// The address the page is at.
    fn url(&mut self) -> Result<String>;
    /// Runs `script` in the page, waits for it if it is a promise, and returns its value. A
    /// script that throws is `Stage::ConsoleShape`.
    fn evaluate(&mut self, script: &str) -> Result<Value>;
    /// Moves the mouse to the point, then presses and releases its left button there.
    fn click_at(&mut self, x: f64, y: f64) -> Result<()>;
    /// Evaluates `script` every 250 ms until it is `true`. After `timeout` it is
    /// `Stage::ConsoleShape`, naming `what` was waited for.
    fn wait_until(&mut self, what: &str, script: &str, timeout: Duration) -> Result<()>;
    /// Lets the page download files into `dir`, and report each download.
    fn allow_downloads(&mut self, dir: &Path) -> Result<()>;
    /// Waits up to `timeout` for a download to complete, and returns its file.
    fn wait_download(&mut self, timeout: Duration) -> Result<PathBuf>;
    /// Calls the JavaScript `function` with the page's `document` as `this` and the secret as its
    /// one argument, and returns its value. The secret is never part of a script's text.
    fn call_with_secret(&mut self, function: &str, secret: &Secret) -> Result<Value>;
}

/// The browser's page, attached by `Browser::page`.
#[derive(Debug)]
pub struct CdpPage<'a> {
    browser: &'a mut Browser,
    session: String,
    /// Where `allow_downloads` sent downloads.
    downloads: Option<PathBuf>,
}

impl<'a> CdpPage<'a> {
    pub(crate) fn new(browser: &'a mut Browser, session: String) -> Self {
        Self {
            browser,
            session,
            downloads: None,
        }
    }

    /// Sends `method` to this page's session.
    fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.browser.cdp.call(Some(&self.session), method, params)
    }

    fn mouse(&mut self, params: Value) -> Result<()> {
        self.call("Input.dispatchMouseEvent", params).map(drop)
    }

    /// The file a completed download wrote: the path the browser gives, or the name it suggested
    /// in the download directory.
    fn downloaded(&mut self, progress: &Value, dir: &Path) -> Result<PathBuf> {
        if let Some(path) = progress.get("filePath").and_then(Value::as_str) {
            return Ok(PathBuf::from(path));
        }
        let guid = progress.get("guid");
        self.browser
            .cdp
            .events("Browser.downloadWillBegin")
            .iter()
            .filter(|begun| begun.get("guid") == guid)
            .find_map(|begun| begun.get("suggestedFilename").and_then(Value::as_str))
            .and_then(|name| Path::new(name).file_name())
            .map(|name| dir.join(name))
            .ok_or_else(|| unexpected("Browser.downloadWillBegin"))
    }
}

impl Page for CdpPage<'_> {
    /// A load event kept from before is dropped first, so only this navigation's load ends the
    /// wait. One still on its way when `Page.navigate` is sent cannot be told apart.
    fn navigate(&mut self, url: &str) -> Result<()> {
        let _stale = self.browser.cdp.events("Page.loadEventFired");
        let answer = self.call("Page.navigate", json!({"url": url}))?;
        if let Some(reason) = answer.get("errorText").and_then(Value::as_str) {
            return Err(Error::new(
                Stage::ConsoleShape,
                format!(
                    "the browser could not open {url}: {}",
                    quoted(reason, QUOTED)
                ),
            )
            .with_fix("check the network connection, then run it again"));
        }
        self.browser
            .cdp
            .wait_event("Page.loadEventFired", LOAD_WAIT)
            .map(drop)
    }

    fn url(&mut self) -> Result<String> {
        match self.evaluate("location.href")? {
            Value::String(url) => Ok(url),
            _ => Err(unexpected("Runtime.evaluate")),
        }
    }

    fn evaluate(&mut self, script: &str) -> Result<Value> {
        let answer = self.call(
            "Runtime.evaluate",
            json!({"expression": script, "awaitPromise": true, "returnByValue": true}),
        )?;
        value(answer)
    }

    fn click_at(&mut self, x: f64, y: f64) -> Result<()> {
        self.mouse(json!({"type": "mouseMoved", "x": x, "y": y}))?;
        for kind in ["mousePressed", "mouseReleased"] {
            self.mouse(json!({"type": kind, "x": x, "y": y, "button": "left", "clickCount": 1}))?;
        }
        Ok(())
    }

    fn wait_until(&mut self, what: &str, script: &str, timeout: Duration) -> Result<()> {
        let start = self.browser.clock.monotonic();
        loop {
            if self.evaluate(script)? == Value::Bool(true) {
                return Ok(());
            }
            if self.browser.clock.monotonic().saturating_sub(start) >= timeout {
                return Err(not_shown(what, timeout));
            }
            self.browser.sleeper.sleep(WAIT_POLL);
        }
    }

    /// Download events are the browser's, not the page's: the behaviour is set on the browser.
    /// Events kept from an earlier download are dropped before it is set.
    fn allow_downloads(&mut self, dir: &Path) -> Result<()> {
        let path = dir.to_str().ok_or_else(|| {
            Error::new(
                Stage::Config,
                format!("the download directory {} is not UTF-8 text", dir.display()),
            )
            .with_fix("use a cache directory whose path is UTF-8 text")
        })?;
        let _stale = self.browser.cdp.events("Browser.downloadWillBegin");
        let _stale = self.browser.cdp.events("Browser.downloadProgress");
        self.browser.cdp.call(
            None,
            "Browser.setDownloadBehavior",
            json!({"behavior": "allow", "downloadPath": path, "eventsEnabled": true}),
        )?;
        self.downloads = Some(dir.to_path_buf());
        Ok(())
    }

    fn wait_download(&mut self, timeout: Duration) -> Result<PathBuf> {
        let dir = self.downloads.clone().ok_or_else(|| {
            Error::new(
                Stage::Run,
                "a download was awaited before downloads were allowed",
            )
            .with_fix("report this as a droidless bug")
        })?;
        let start = self.browser.clock.monotonic();
        loop {
            let passed = self.browser.clock.monotonic().saturating_sub(start);
            let left = timeout.saturating_sub(passed);
            if left.is_zero() {
                return Err(unfinished(timeout));
            }
            // A wait that runs out is the only `ConsoleShape` it gives; a closed browser is not.
            let progress = match self
                .browser
                .cdp
                .wait_event("Browser.downloadProgress", left)
            {
                Ok(progress) => progress,
                Err(e) if e.stage() == Stage::ConsoleShape => return Err(unfinished(timeout)),
                Err(e) => return Err(e),
            };
            match progress.get("state").and_then(Value::as_str) {
                Some("completed") => return self.downloaded(&progress, &dir),
                Some("canceled") => {
                    return Err(Error::new(
                        Stage::ConsoleShape,
                        "the browser canceled the download",
                    )
                    .with_fix("check the free space in droidless's cache, then run it again"));
                }
                _ => {}
            }
        }
    }

    fn call_with_secret(&mut self, function: &str, secret: &Secret) -> Result<Value> {
        let document = self.call("Runtime.evaluate", json!({"expression": "document"}))?;
        if let Some(details) = document.get("exceptionDetails") {
            return Err(threw(details));
        }
        let object = document
            .pointer("/result/objectId")
            .and_then(Value::as_str)
            .ok_or_else(|| unexpected("Runtime.evaluate"))?
            .to_owned();
        let params = json!({
            "functionDeclaration": function,
            "objectId": object,
            "arguments": [{"value": ""}],
            "awaitPromise": true,
            "returnByValue": true,
        });
        let answer = self.browser.cdp.call_secret(
            Some(&self.session),
            "Runtime.callFunctionOn",
            params,
            "/arguments/0/value",
            secret,
        )?;
        value(answer)
    }
}

/// The value in a `Runtime.evaluate` or `Runtime.callFunctionOn` answer; `undefined` is `null`.
fn value(answer: Value) -> Result<Value> {
    if let Some(details) = answer.get("exceptionDetails") {
        return Err(threw(details));
    }
    Ok(answer
        .pointer("/result/value")
        .cloned()
        .unwrap_or(Value::Null))
}

/// A script that threw, by the exception's description, or the browser's text for it.
fn threw(details: &Value) -> Error {
    let text = details
        .pointer("/exception/description")
        .or_else(|| details.get("text"))
        .and_then(Value::as_str)
        .unwrap_or("no message");
    Error::new(
        Stage::ConsoleShape,
        format!("a script in the page failed: {}", quoted(text, QUOTED)),
    )
    .with_fix(
        "the Console may have changed; run droidless live-check --web, and report it if it fails",
    )
}

/// `wait_until`'s timeout; `ScriptedPage` gives the same.
pub(crate) fn not_shown(what: &str, timeout: Duration) -> Error {
    Error::new(
        Stage::ConsoleShape,
        format!("the Console did not show {what} in {} s", timeout.as_secs()),
    )
    .with_fix(
        "the Console may have changed; run droidless live-check --web, and report it if it fails",
    )
}

fn unfinished(timeout: Duration) -> Error {
    Error::new(
        Stage::ConsoleShape,
        format!("the download did not finish in {} s", timeout.as_secs()),
    )
    .with_fix("check the network connection, then run it again")
}

#[cfg(test)]
#[path = "page_test.rs"]
mod tests;
