use std::io::{PipeReader, PipeWriter, Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime};

use droidless_core::{
    Clock, DevtoolsPipe, EnvPolicy, Output, Sleeper, Streams, SystemClock, ThreadSleeper,
};
use droidless_testkit::{AdvancingSleeper, FakeClock, ScriptedProcessRunner};
use serde_json::{Value, json};
use zeroize::Zeroizing;

use super::*;
use crate::{BrowserKind, BrowserPath};

/// The browser's ends of the two pipes: it reads commands and writes answers and events.
pub(crate) struct FakeBrowser {
    commands: PipeReader,
    answers: PipeWriter,
}

impl FakeBrowser {
    /// The next command, or `None` once droidless has closed its end.
    pub(crate) fn next(&mut self) -> Option<Value> {
        let mut frame = Vec::new();
        let mut byte = [0u8; 1];
        loop {
            if self.commands.read_exact(&mut byte).is_err() {
                return None;
            }
            if byte[0] == 0 {
                return Some(serde_json::from_slice(&frame).unwrap());
            }
            frame.push(byte[0]);
        }
    }

    /// The next command, which must be `method`.
    pub(crate) fn expect(&mut self, method: &str) -> Value {
        let command = self.next().unwrap();
        assert_eq!(command["method"], method, "{command}");
        command
    }

    pub(crate) fn send(&mut self, message: Value) {
        let mut bytes = serde_json::to_vec(&message).unwrap();
        bytes.push(0);
        self.answers.write_all(&bytes).unwrap();
    }

    pub(crate) fn answer(&mut self, command: &Value, result: Value) {
        self.send(json!({"id": command["id"], "result": result}));
    }

    /// Answers the next command, which must be `method`, with `result`, and returns it.
    pub(crate) fn reply(&mut self, method: &str, result: Value) -> Value {
        let command = self.expect(method);
        self.answer(&command, result);
        command
    }

    /// Answers launch's check and `Browser::page`'s attach, with one page target `T1` attached
    /// as session `S1`.
    pub(crate) fn open_page(&mut self) {
        self.reply("Target.getTargets", json!({"targetInfos": []}));
        self.reply(
            "Target.getTargets",
            json!({"targetInfos": [
                {"targetId": "B1", "type": "browser", "url": ""},
                {"targetId": "T1", "type": "page", "url": "about:blank"}
            ]}),
        );
        self.reply("Target.attachToTarget", json!({"sessionId": "S1"}));
        self.reply("Page.enable", json!({}));
    }

    /// Answers every command left with `result` until droidless closes its end; returns them.
    pub(crate) fn answer_all(&mut self, result: &Value) -> Vec<Value> {
        let mut commands = Vec::new();
        while let Some(command) = self.next() {
            self.answer(&command, result.clone());
            commands.push(command);
        }
        commands
    }
}

fn piped() -> (DevtoolsPipe, FakeBrowser) {
    let (commands, to_child) = std::io::pipe().unwrap();
    let (from_child, answers) = std::io::pipe().unwrap();
    let pipe = DevtoolsPipe {
        to_child: Box::new(to_child),
        from_child: Box::new(from_child),
    };
    (pipe, FakeBrowser { commands, answers })
}

/// A sleeper that moves a fake clock on by what it is asked to sleep, as `AdvancingSleeper` does,
/// and also sleeps a millisecond, so the thread playing the browser has time to answer.
#[derive(Debug)]
pub(crate) struct PacedSleeper(pub(crate) AdvancingSleeper);

impl Sleeper for PacedSleeper {
    fn sleep(&self, duration: Duration) {
        self.0.sleep(duration);
        ThreadSleeper.sleep(Duration::from_millis(1));
    }
}

/// The time a test runs on: real, or a fake clock that the sleeper moves.
pub(crate) struct Time {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) sleeper: Arc<dyn Sleeper>,
    pub(crate) fake: Option<Arc<FakeClock>>,
}

impl Time {
    pub(crate) fn real() -> Self {
        Self {
            clock: Arc::new(SystemClock),
            sleeper: Arc::new(ThreadSleeper),
            fake: None,
        }
    }

    pub(crate) fn paced() -> Self {
        let fake = Arc::new(FakeClock::at(SystemTime::UNIX_EPOCH));
        Self {
            clock: fake.clone(),
            sleeper: Arc::new(PacedSleeper(AdvancingSleeper::new(Arc::clone(&fake)))),
            fake: Some(fake),
        }
    }

    /// How far the fake clock has moved.
    pub(crate) fn passed(&self) -> Duration {
        self.fake.as_ref().unwrap().monotonic()
    }
}

pub(crate) fn chrome() -> BrowserPath {
    BrowserPath {
        kind: BrowserKind::Chrome,
        program: PathBuf::from("/opt/chrome/chrome"),
    }
}

pub(crate) fn options(headless: bool) -> LaunchOptions {
    LaunchOptions {
        profile: PathBuf::from("/home/me/.cache/droidless/console/profile"),
        headless,
        url: "about:blank".to_owned(),
    }
}

/// Launches through `runner` against a thread playing the browser with `play`.
pub(crate) fn launch_with<T: Send + 'static>(
    runner: ScriptedProcessRunner,
    time: &Time,
    play: impl FnOnce(FakeBrowser) -> T + Send + 'static,
) -> (Result<Browser>, ScriptedProcessRunner, JoinHandle<T>) {
    let (pipe, fake) = piped();
    let runner = runner.then_piped(pipe);
    let played = thread::spawn(move || play(fake));
    let browser = Browser::launch(
        &runner,
        &chrome(),
        &options(false),
        Arc::clone(&time.clock),
        Arc::clone(&time.sleeper),
    );
    (browser, runner, played)
}

#[test]
fn launch_passes_pipe_profile_and_headless_when_headless_is_asked() {
    // Arrange
    let (pipe, mut fake) = piped();
    let runner = ScriptedProcessRunner::new().then_piped(pipe);
    let played = thread::spawn(move || {
        let check = fake.reply("Target.getTargets", json!({"targetInfos": []}));
        (check, fake)
    });
    let time = Time::real();
    // Act
    let browser = Browser::launch(
        &runner,
        &chrome(),
        &options(true),
        Arc::clone(&time.clock),
        Arc::clone(&time.sleeper),
    )
    .unwrap();
    // Assert
    let (check, _fake) = played.join().unwrap();
    assert_eq!(check["params"], json!({}));
    let ran = runner.ran();
    assert_eq!(ran.len(), 1);
    assert_eq!(ran[0].program, "/opt/chrome/chrome");
    assert_eq!(
        ran[0].args,
        [
            "--remote-debugging-pipe",
            "--user-data-dir=/home/me/.cache/droidless/console/profile",
            "--no-first-run",
            "--no-default-browser-check",
            "--headless=new",
            "about:blank",
        ]
    );
    assert_eq!(ran[0].env_policy, EnvPolicy::Tool);
    assert_eq!(ran[0].streams, Streams::Null);
    drop(browser);
}

#[test]
fn launch_leaves_headless_out_when_a_window_is_asked() {
    // Arrange
    let time = Time::real();
    // Act
    let (browser, runner, played) = launch_with(ScriptedProcessRunner::new(), &time, |mut fake| {
        fake.reply("Target.getTargets", json!({"targetInfos": []}));
        fake
    });
    // Assert
    let _fake = played.join().unwrap();
    assert!(browser.is_ok());
    assert!(
        !runner.ran()[0]
            .args
            .iter()
            .any(|arg| arg.starts_with("--headless"))
    );
}

#[test]
fn launch_kills_the_browser_when_it_closes_before_answering() {
    // Arrange
    let time = Time::real();
    // Act: the browser hands off to one already open on the profile, and exits.
    let (browser, runner, played) = launch_with(ScriptedProcessRunner::new(), &time, drop);
    // Assert
    played.join().unwrap();
    let error = browser.unwrap_err();
    assert_eq!(error.stage(), Stage::WebSession);
    assert_eq!(error.cause(), "the browser closed");
    assert_eq!(runner.killed(), 1);
}

#[test]
fn into_page_attaches_flat_to_the_first_page_and_enables_its_events_when_opened() {
    // Arrange
    let time = Time::real();
    let (browser, _runner, played) =
        launch_with(ScriptedProcessRunner::new(), &time, |mut fake| {
            fake.reply("Target.getTargets", json!({"targetInfos": []}));
            fake.reply(
                "Target.getTargets",
                json!({"targetInfos": [
                    {"targetId": "B1", "type": "browser", "url": ""},
                    {"targetId": "T1", "type": "page", "url": "about:blank"},
                    {"targetId": "T2", "type": "page", "url": "about:blank"}
                ]}),
            );
            let attach = fake.reply("Target.attachToTarget", json!({"sessionId": "S1"}));
            let enable = fake.reply("Page.enable", json!({}));
            (attach, enable, fake)
        });
    let browser = browser.unwrap();
    // Act
    let page = browser.into_page();
    // Assert
    assert!(page.is_ok());
    let (attach, enable, _fake) = played.join().unwrap();
    assert_eq!(attach["params"], json!({"targetId": "T1", "flatten": true}));
    assert_eq!(enable["sessionId"], "S1");
}

#[test]
fn into_page_kills_and_refuses_with_web_session_when_the_browser_has_no_page() {
    // Arrange
    let time = Time::real();
    let (browser, runner, played) = launch_with(ScriptedProcessRunner::new(), &time, |mut fake| {
        fake.reply("Target.getTargets", json!({"targetInfos": []}));
        fake.reply(
            "Target.getTargets",
            json!({"targetInfos": [{"targetId": "B1", "type": "browser", "url": ""}]}),
        );
        fake
    });
    let browser = browser.unwrap();
    // Act
    let refused = browser.into_page().map(drop).unwrap_err();
    // Assert
    let _fake = played.join().unwrap();
    assert_eq!(runner.killed(), 1);
    assert_eq!(refused.stage(), Stage::WebSession);
    assert_eq!(refused.cause(), "the browser opened no page");
}

#[test]
fn close_kills_the_browser_when_it_does_not_exit_in_5_s() {
    // Arrange
    let time = Time::paced();
    let (browser, runner, played) = launch_with(ScriptedProcessRunner::new(), &time, |mut fake| {
        fake.reply("Target.getTargets", json!({"targetInfos": []}));
        let close = fake.next();
        (close, fake)
    });
    let browser = browser.unwrap();
    let launched = time.passed();
    // Act
    browser.close().unwrap();
    // Assert
    let (close, _fake) = played.join().unwrap();
    assert_eq!(close.unwrap()["method"], "Browser.close");
    assert_eq!(runner.killed(), 1);
    assert_eq!(time.passed() - launched, Duration::from_secs(5));
}

#[test]
fn close_leaves_the_browser_be_when_it_exits_on_browser_close() {
    // Arrange
    let time = Time::paced();
    let exited = Output {
        status: 0,
        stdout: Zeroizing::new(Vec::new()),
        stderr: Zeroizing::new(Vec::new()),
    };
    let (browser, runner, played) = launch_with(
        ScriptedProcessRunner::new().then(exited),
        &time,
        |mut fake| {
            fake.reply("Target.getTargets", json!({"targetInfos": []}));
            fake
        },
    );
    let browser = browser.unwrap();
    // Act
    browser.close().unwrap();
    // Assert
    let _fake = played.join().unwrap();
    assert_eq!(runner.killed(), 0);
}

#[test]
fn drop_kills_the_browser_when_close_was_not_called() {
    // Arrange
    let time = Time::real();
    let (browser, runner, played) = launch_with(ScriptedProcessRunner::new(), &time, |mut fake| {
        fake.reply("Target.getTargets", json!({"targetInfos": []}));
        fake
    });
    let browser = browser.unwrap();
    // Act
    drop(browser);
    // Assert
    let _fake = played.join().unwrap();
    assert_eq!(runner.killed(), 1);
}

#[cfg(unix)]
mod cleanup {
    use std::sync::atomic::{AtomicU32, Ordering};

    use droidless_core::{Env, ProcessHooks, SystemProcessRunner};

    use super::*;

    static STARTED: AtomicU32 = AtomicU32::new(0);
    static ENDED: AtomicU32 = AtomicU32::new(0);

    /// A program that answers the first command, launch's check, then reads until its pipe closes.
    const PLAYS_A_BROWSER: &str = "#!/bin/sh\n\
        head -c 1 <&3 >/dev/null\n\
        printf '{\"id\":1,\"result\":{\"targetInfos\":[]}}\\000' >&4\n\
        exec cat <&3 >/dev/null\n";

    #[test]
    fn launch_registers_the_browser_for_cleanup_when_spawned() {
        // Arrange
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::TempDir::new().unwrap();
        let program = dir.path().join("chrome");
        std::fs::write(&program, PLAYS_A_BROWSER).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = Env::from_process()
            .get("PATH")
            .unwrap_or_default()
            .to_owned();
        let runner = SystemProcessRunner::new(Env::from_pairs([("PATH".to_owned(), path)]))
            .with_hooks(ProcessHooks {
                pre_spawn: |_| {},
                kill_tree: |_| {},
                started: |pid| STARTED.store(pid, Ordering::SeqCst),
                ended: |pid| ENDED.store(pid, Ordering::SeqCst),
            });
        let browser = BrowserPath {
            kind: BrowserKind::Chrome,
            program,
        };
        let time = Time::real();
        // Act
        let launched = Browser::launch(
            &runner,
            &browser,
            &options(true),
            Arc::clone(&time.clock),
            Arc::clone(&time.sleeper),
        )
        .unwrap();
        let started = STARTED.load(Ordering::SeqCst);
        let ended_while_open = ENDED.load(Ordering::SeqCst);
        drop(launched);
        // Assert
        assert_ne!(started, 0);
        assert_eq!(ended_while_open, 0);
        assert_eq!(ENDED.load(Ordering::SeqCst), started);
    }
}

#[test]
fn launch_retries_the_spawn_once_when_the_first_attempt_times_out() {
    // Arrange: the first pipe never answers, the second does.
    let time = Time::paced();
    let (first_pipe, mut first) = piped();
    let (second_pipe, mut second) = piped();
    let runner = ScriptedProcessRunner::new()
        .then_piped(first_pipe)
        .then_piped(second_pipe);
    let silent = thread::spawn(move || {
        // The first browser never answers on its pipe; the end stays open while droidless waits.
        let _ignored = first.commands.read(&mut [0u8; 64]);
        first
    });
    let played =
        thread::spawn(move || second.reply("Target.getTargets", json!({"targetInfos": []})));

    // Act
    let browser = Browser::launch(
        &runner,
        &chrome(),
        &options(false),
        Arc::clone(&time.clock),
        Arc::clone(&time.sleeper),
    );

    // Assert
    assert_eq!(runner.ran().len(), 2);
    assert!(browser.is_ok());
    let _first = silent.join().unwrap();
    let _played = played.join().unwrap();
}

#[test]
fn launch_reports_the_timeout_error_when_the_retry_also_times_out() {
    // Arrange: neither attempt answers.
    let time = Time::paced();
    let (first_pipe, mut first) = piped();
    let (second_pipe, mut second) = piped();
    let runner = ScriptedProcessRunner::new()
        .then_piped(first_pipe)
        .then_piped(second_pipe);
    let quiet = thread::spawn(move || {
        // Neither browser answers on its pipe; the ends stay open while droidless waits.
        let _ignored = first.commands.read(&mut [0u8; 64]);
        let _ignored = second.commands.read(&mut [0u8; 64]);
        (first, second)
    });

    // Act
    let browser = Browser::launch(
        &runner,
        &chrome(),
        &options(false),
        Arc::clone(&time.clock),
        Arc::clone(&time.sleeper),
    );

    // Assert
    assert_eq!(runner.ran().len(), 2);
    let error = browser.unwrap_err();
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert!(error.cause().contains("did not answer"));
    let _quiet = quiet.join().unwrap();
}
