use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use droidless_core::{Clock, EnvPolicy, Output, Stage, Streams};
use droidless_testkit::{AdvancingSleeper, FakeClock, ScriptedProcessRunner};
use zeroize::Zeroizing;

use super::*;
use crate::launch::tests::chrome;

const PROFILE: &str = "/home/me/.cache/droidless/console-profile";
const CONSOLE: &str = "https://play.google.com/console?hl=en";

fn quit() -> Output {
    Output {
        status: 0,
        stdout: Zeroizing::new(Vec::new()),
        stderr: Zeroizing::new(Vec::new()),
    }
}

#[test]
fn run_window_starts_the_browser_without_pipe_or_headless_when_the_user_quits_it() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then(quit());
    let clock = Arc::new(FakeClock::at(SystemTime::UNIX_EPOCH));
    let sleeper = AdvancingSleeper::new(Arc::clone(&clock));
    // Act
    let ran = run_window(
        &runner,
        &chrome(),
        &PathBuf::from(PROFILE),
        CONSOLE,
        &*clock,
        &sleeper,
    );
    // Assert
    assert!(ran.is_ok());
    let started = runner.ran();
    assert_eq!(started.len(), 1);
    assert_eq!(started[0].program, "/opt/chrome/chrome");
    assert_eq!(
        started[0].args,
        [
            "--user-data-dir=/home/me/.cache/droidless/console-profile",
            "--no-first-run",
            "--no-default-browser-check",
            CONSOLE,
        ]
    );
    assert_eq!(started[0].env_policy, EnvPolicy::Tool);
    assert_eq!(started[0].streams, Streams::Null);
    assert_eq!(runner.killed(), 0);
}

#[test]
fn run_window_kills_the_browser_and_refuses_when_ten_minutes_pass() {
    // Arrange: the user never quits the browser.
    let runner = ScriptedProcessRunner::new();
    let clock = Arc::new(FakeClock::at(SystemTime::UNIX_EPOCH));
    let sleeper = AdvancingSleeper::new(Arc::clone(&clock));
    // Act
    let error = run_window(
        &runner,
        &chrome(),
        &PathBuf::from(PROFILE),
        CONSOLE,
        &*clock,
        &sleeper,
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::WebSession);
    assert_eq!(
        error.cause(),
        "the browser droidless opened was still open after 10 minutes"
    );
    assert_eq!(
        error.fix(),
        Some("run droidless auth login again, and quit the browser once the Play Console shows")
    );
    assert_eq!(runner.killed(), 1);
    assert_eq!(clock.monotonic(), Duration::from_secs(600));
}
