//! Starting the browser visibly on droidless's own profile, without a DevTools pipe, for the user
//! to sign in, and waiting until they quit it.
//!
//! Google refuses a sign-in in a browser started with `--remote-debugging-pipe`, so the window the
//! user signs in through has none; droidless reads what the sign-in reached afterwards, in a
//! headless browser started by [`Browser::launch`](crate::Browser::launch).

use std::path::Path;
use std::time::Duration;

use droidless_core::{
    Clock, Command, EnvPolicy, Error, ProcessRunner, Result, Sleeper, Stage, Streams,
};

use crate::BrowserPath;

/// How long the user has to sign in and quit the browser.
const QUIT_WAIT: Duration = Duration::from_secs(600);

/// How often the browser is looked at to see whether it has exited.
const QUIT_POLL: Duration = Duration::from_millis(500);

/// Starts the browser at `path` on `profile`, visibly and without a DevTools pipe, at `url`, and
/// waits up to 10 minutes for the user to quit it. Its output is not shown: a browser prints
/// noise on stderr. Past the wait the browser is killed.
///
/// # Errors
///
/// Fails in the `web` stage when the browser is still open after 10 minutes, and when it cannot
/// be started or looked at.
pub fn run_window(
    runner: &dyn ProcessRunner,
    path: &BrowserPath,
    profile: &Path,
    url: &str,
    clock: &dyn Clock,
    sleeper: &dyn Sleeper,
) -> Result<()> {
    let command = Command::new(path.program.display().to_string())
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg(url)
        .env_policy(EnvPolicy::Tool)
        .streams(Streams::Null);
    let mut child = runner.spawn(&command)?;
    let start = clock.monotonic();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return Ok(()),
            Ok(None) => {}
            Err(error) => {
                // The error that matters is the one above; a browser that cannot be killed here
                // stays for the user to quit.
                let _ = child.kill();
                return Err(error);
            }
        }
        if clock.monotonic().saturating_sub(start) >= QUIT_WAIT {
            // As above: the user is told the wait ran out either way.
            let _ = child.kill();
            return Err(Error::new(
                Stage::WebSession,
                format!(
                    "the browser droidless opened was still open after {} minutes",
                    QUIT_WAIT.as_secs() / 60
                ),
            )
            .with_fix(
                "run droidless auth login again, and quit the browser once the Play Console shows",
            ));
        }
        sleeper.sleep(QUIT_POLL);
    }
}

#[cfg(test)]
#[path = "window_test.rs"]
mod tests;
