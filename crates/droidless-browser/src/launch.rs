//! Starting the browser on droidless's own profile with a DevTools pipe, and closing it.
//!
//! The browser is spawned through the `ProcessRunner`, which tells its `started` hook the pid, so
//! an interrupt stops the browser, and tells `ended` once the browser is reaped by `close` or
//! `Drop`. On the real runner the browser leads a process group of its own, and a kill takes the
//! group, with the renderer, GPU and utility helpers that would otherwise hold the profile.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use droidless_core::{
    Child, Clock, Command, EnvPolicy, Error, ProcessRunner, Result, Sleeper, Stage, Streams,
};
use serde_json::{Value, json};

use crate::trace::TraceSink;
use crate::{BrowserPage, BrowserPath, Cdp};

/// How long `close` waits for the browser to exit before it kills it.
const EXIT_WAIT: Duration = Duration::from_secs(5);

/// How often `close` looks whether the browser has exited.
const EXIT_POLL: Duration = Duration::from_millis(50);

/// How the browser is started: on which profile, with or without a window, and at which page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchOptions {
    pub profile: PathBuf,
    pub headless: bool,
    pub url: String,
}

/// A browser droidless started, and its DevTools connection. Dropped without `close`, it is
/// killed.
#[derive(Debug)]
pub struct Browser {
    pub(crate) cdp: Cdp,
    child: Box<dyn Child>,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) sleeper: Arc<dyn Sleeper>,
    /// Whether `close` has dealt with the process, so `Drop` leaves it be.
    closed: bool,
}

impl Browser {
    /// Starts the browser at `path` on `options.profile` with a DevTools pipe, and checks that it
    /// answers on it. A browser that hands off to one already open on the profile exits at once:
    /// that is `Stage::WebSession`, the browser closed.
    pub fn launch(
        runner: &dyn ProcessRunner,
        path: &BrowserPath,
        options: &LaunchOptions,
        clock: Arc<dyn Clock>,
        sleeper: Arc<dyn Sleeper>,
    ) -> Result<Browser> {
        Self::launch_traced(runner, path, options, clock, sleeper, None)
    }

    /// As [`Browser::launch`], tracing the DevTools exchange to `trace` when it is given
    /// (`--verbose`), on the retry too.
    pub fn launch_traced(
        runner: &dyn ProcessRunner,
        path: &BrowserPath,
        options: &LaunchOptions,
        clock: Arc<dyn Clock>,
        sleeper: Arc<dyn Sleeper>,
        trace: Option<Arc<dyn TraceSink>>,
    ) -> Result<Browser> {
        let mut command = Command::new(path.program.display().to_string())
            .arg("--remote-debugging-pipe")
            .arg(format!("--user-data-dir={}", options.profile.display()))
            .arg("--no-first-run")
            .arg("--no-default-browser-check");
        if options.headless {
            command = command.arg("--headless=new");
        }
        let command = command
            .arg(options.url.as_str())
            .env_policy(EnvPolicy::Tool)
            .streams(Streams::Null);
        let mut browser = Self::spawn_browser(
            runner,
            &command,
            Arc::clone(&clock),
            Arc::clone(&sleeper),
            trace.clone(),
        )?;
        match browser.targets() {
            Ok(_) => Ok(browser),
            // A browser that did not answer is retried once on a fresh spawn.
            Err(error)
                if error.stage() == Stage::ConsoleShape
                    && error.cause().contains("did not answer") =>
            {
                drop(browser);
                let mut browser = Self::spawn_browser(runner, &command, clock, sleeper, trace)?;
                browser.targets()?;
                Ok(browser)
            }
            Err(error) => Err(error),
        }
    }

    /// Spawns the browser on `command` with a DevTools pipe, as `launch` does for each attempt.
    fn spawn_browser(
        runner: &dyn ProcessRunner,
        command: &Command,
        clock: Arc<dyn Clock>,
        sleeper: Arc<dyn Sleeper>,
        trace: Option<Arc<dyn TraceSink>>,
    ) -> Result<Browser> {
        let (child, pipe) = runner.spawn_with_devtools_pipe(command)?;
        Ok(Browser {
            cdp: Cdp::new(pipe, Arc::clone(&clock), Arc::clone(&sleeper), trace),
            child,
            clock,
            sleeper,
            closed: false,
        })
    }

    /// Attaches to the browser's first page, flattened into this connection, turns on its page
    /// events, and returns the page, which owns the browser from then on. On an error the browser
    /// is dropped, and so killed.
    pub fn into_page(mut self) -> Result<BrowserPage> {
        let targets = self.targets()?;
        let target = targets
            .iter()
            .find(|target| target.get("type").and_then(Value::as_str) == Some("page"))
            .and_then(|target| target.get("targetId"))
            .and_then(Value::as_str)
            .ok_or_else(|| {
                Error::new(Stage::WebSession, "the browser opened no page").with_fix(
                    "close any browser still open on droidless's profile, then run it again",
                )
            })?
            .to_owned();
        let attached = self.cdp.call(
            None,
            "Target.attachToTarget",
            json!({"targetId": target, "flatten": true}),
        )?;
        let session = attached
            .get("sessionId")
            .and_then(Value::as_str)
            .ok_or_else(|| unexpected("Target.attachToTarget"))?
            .to_owned();
        self.cdp.call(Some(&session), "Page.enable", json!({}))?;
        Ok(BrowserPage::new(self, session))
    }

    /// Asks the browser to close, waits up to 5 s for it to exit, then kills it. `Browser.close`
    /// is sent without waiting for its answer, which a closing browser may never send.
    pub fn close(mut self) -> Result<()> {
        // A browser that already went away cannot be asked; the wait below sees it gone.
        let _ = self.cdp.send_only(None, "Browser.close", json!({}));
        let start = self.clock.monotonic();
        // On an error from `try_wait`, `Drop` kills it.
        loop {
            if self.child.try_wait()?.is_some() {
                self.closed = true;
                return Ok(());
            }
            if self.clock.monotonic().saturating_sub(start) >= EXIT_WAIT {
                self.closed = true;
                return self.child.kill();
            }
            self.sleeper.sleep(EXIT_POLL);
        }
    }

    /// The browser's targets, each as the protocol's `TargetInfo`.
    fn targets(&mut self) -> Result<Vec<Value>> {
        let answer = self.cdp.call(None, "Target.getTargets", json!({}))?;
        match answer.get("targetInfos") {
            Some(Value::Array(targets)) => Ok(targets.clone()),
            _ => Err(unexpected("Target.getTargets")),
        }
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        if !self.closed {
            // Nothing more can be done about a browser that cannot be killed here.
            let _ = self.child.kill();
        }
    }
}

/// The browser answered `method` without what the protocol says it holds.
pub(crate) fn unexpected(method: &str) -> Error {
    Error::new(
        Stage::ConsoleShape,
        format!("the browser answered {method} in a shape droidless does not know"),
    )
    .with_fix("update the browser, or report it as a droidless bug with the browser's version")
}

#[cfg(test)]
#[path = "launch_test.rs"]
pub(crate) mod tests;
