use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use droidless_core::{Child, Clock, Command, EnvPolicy, Output, Stage, Streams};
use droidless_testkit::{AdvancingSleeper, FakeClock, ScriptedProcessRunner};

use super::*;
use crate::launch::tests::chrome;

const PROFILE: &str = "/home/me/.cache/droidless/console-profile";
const CONSOLE: &str = "https://play.google.com/console?hl=en";

/// A runner whose window the user quits after it was looked at `polls` times (every 500 ms);
/// it records each command and whether it was spawned watched.
#[derive(Debug)]
struct QuitsAfter {
    polls: usize,
    spawned: Mutex<Vec<(Command, bool)>>,
    looked: Arc<AtomicUsize>,
}

impl QuitsAfter {
    fn new(polls: usize) -> Self {
        Self {
            polls,
            spawned: Mutex::new(Vec::new()),
            looked: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn start(&self, command: &Command, watched: bool) -> Box<dyn Child> {
        self.spawned
            .lock()
            .unwrap()
            .push((command.clone(), watched));
        Box::new(Window {
            polls: self.polls,
            looked: Arc::clone(&self.looked),
        })
    }
}

impl ProcessRunner for QuitsAfter {
    fn run(&self, command: &Command) -> droidless_core::Result<Output> {
        panic!("the window is spawned, not run: {}", command.program)
    }

    fn spawn(&self, command: &Command) -> droidless_core::Result<Box<dyn Child>> {
        Ok(self.start(command, false))
    }

    fn spawn_watched(&self, command: &Command) -> droidless_core::Result<Box<dyn Child>> {
        Ok(self.start(command, true))
    }
}

#[derive(Debug)]
struct Window {
    polls: usize,
    looked: Arc<AtomicUsize>,
}

impl Child for Window {
    fn id(&self) -> u32 {
        7
    }

    fn wait(&mut self) -> droidless_core::Result<i32> {
        Ok(0)
    }

    fn try_wait(&mut self) -> droidless_core::Result<Option<i32>> {
        let looked = self.looked.fetch_add(1, Ordering::SeqCst);
        Ok((looked >= self.polls).then_some(0))
    }

    fn kill(&mut self) -> droidless_core::Result<()> {
        Ok(())
    }
}

#[test]
fn run_window_starts_the_browser_watched_when_the_user_quits_it_later() {
    // Arrange: the user quits the browser a minute after it opened.
    let runner = QuitsAfter::new(120);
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
    assert!(ran.is_ok(), "{ran:?}");
    let spawned = runner.spawned.lock().unwrap().clone();
    assert_eq!(spawned.len(), 1);
    assert!(spawned[0].1, "the window was not spawned watched");
    assert_eq!(spawned[0].0.streams, Streams::Null);
}

#[test]
fn run_window_says_a_browser_is_already_open_when_the_window_exits_within_two_seconds() {
    // Arrange: the browser hands the URL to one already open on the profile and exits at 1 s.
    let runner = QuitsAfter::new(2);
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
        "a browser is already open on droidless's profile"
    );
    assert_eq!(
        error.fix(),
        Some("quit it and run droidless auth login again")
    );
}

#[test]
fn run_window_returns_when_the_window_exits_after_two_seconds() {
    // Arrange: the user quits at 2 s, the earliest that counts as a sign-in.
    let runner = QuitsAfter::new(4);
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
    assert!(ran.is_ok(), "{ran:?}");
}

#[test]
fn run_window_starts_the_browser_without_pipe_or_headless_when_the_user_quits_it() {
    // Arrange
    let runner = QuitsAfter::new(120);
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
    let started = runner.spawned.lock().unwrap().clone();
    assert_eq!(started.len(), 1);
    let started = &started[0].0;
    assert_eq!(started.program, "/opt/chrome/chrome");
    assert_eq!(
        started.args,
        [
            "--user-data-dir=/home/me/.cache/droidless/console-profile",
            "--no-first-run",
            "--no-default-browser-check",
            CONSOLE,
        ]
    );
    assert_eq!(started.env_policy, EnvPolicy::Tool);
    assert_eq!(started.streams, Streams::Null);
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
