use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use droidless_browser::{BrowserKind, BrowserPath, Page, ScriptedPage};
use droidless_core::{Interaction, Messages, OsRandom, Output, Result, Stage};
use droidless_testkit::{AdvancingSleeper, FakeClock, ScriptedProcessRunner};
use tempfile::TempDir;

use super::*;

const DEV: &str = "1111111111111111111";
const APP_LIST: &str =
    "https://play.google.com/console/u/0/developers/1111111111111111111/app-list?hl=en";
const SIGN_IN: &str = "https://accounts.google.com/v3/signin/identifier?continue=x";
const SIGN_IN_TEXT: &str = "Sign in to Google in the browser droidless opened, then quit the browser once the Play Console shows\n";

/// 1 700 000 000 s after the epoch: 2023-11-14T22:13:20Z.
fn clock() -> Arc<FakeClock> {
    Arc::new(FakeClock::at(
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000),
    ))
}

/// The pages each headless start gives, in order, and every start asked for, in order: a
/// window the user quits, or a headless browser, and its URL.
#[derive(Default)]
struct Starts {
    pages: RefCell<VecDeque<ScriptedPage>>,
    asked: RefCell<Vec<(&'static str, String)>>,
}

impl Starts {
    fn of(pages: &[&ScriptedPage]) -> Self {
        Self {
            pages: RefCell::new(pages.iter().map(|page| (*page).clone()).collect()),
            asked: RefCell::default(),
        }
    }

    fn headless(&self, url: &str) -> Result<Box<dyn Page>> {
        self.asked.borrow_mut().push(("headless", url.to_owned()));
        let page = self.pages.borrow_mut().pop_front().unwrap();
        Ok(Box::new(page))
    }

    fn window(&self, url: &str) -> Result<()> {
        self.asked.borrow_mut().push(("window", url.to_owned()));
        Ok(())
    }

    fn asked(&self) -> Vec<(&'static str, String)> {
        self.asked.borrow().clone()
    }
}

fn at_terminal() -> Interaction {
    Interaction {
        yes: false,
        no_input: false,
        terminal: true,
    }
}

#[test]
fn login_writes_the_developer_the_headless_start_lands_on_when_the_window_is_quit() {
    // Arrange
    let data = TempDir::new().unwrap();
    let page = ScriptedPage::new();
    page.at("https://play.google.com/console/u/0/developers/5166846112789481355/app-list");
    let starts = Starts::of(&[&page]);
    let (messages, said) = Messages::capture();
    let clock = clock();
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    // Act
    let file = Session::login_with(
        &mut |url| starts.headless(url),
        &mut |url| starts.window(url),
        data.path(),
        &OsRandom,
        &messages,
        clock,
        sleeper,
    )
    .unwrap();
    // Assert
    let expected = SessionFile {
        developers: vec![DeveloperRef {
            id: "5166846112789481355".to_owned(),
            name: String::new(),
        }],
        signed_in: "2023-11-14T22:13:20Z".to_owned(),
        last_worked: None,
    };
    assert_eq!(file, expected);
    assert_eq!(SessionFile::read(data.path()).unwrap(), Some(expected));
    assert_eq!(
        starts.asked(),
        [
            ("window", "https://play.google.com/console?hl=en".to_owned()),
            (
                "headless",
                "https://play.google.com/console?hl=en".to_owned()
            ),
        ]
    );
    assert!(page.closed());
    assert!(fs::is_dir(&profile_dir(data.path())));
    assert_eq!(said.text(), SIGN_IN_TEXT);
}

#[test]
fn login_refuses_when_the_headless_start_lands_on_sign_in() {
    // Arrange
    let data = TempDir::new().unwrap();
    let page = ScriptedPage::new();
    page.at(SIGN_IN);
    let starts = Starts::of(&[&page]);
    let (messages, _said) = Messages::capture();
    let clock = clock();
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    // Act
    let error = Session::login_with(
        &mut |url| starts.headless(url),
        &mut |url| starts.window(url),
        data.path(),
        &OsRandom,
        &messages,
        clock,
        sleeper,
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::WebSession);
    assert_eq!(
        error.cause(),
        "the sign-in was not finished before the browser was quit"
    );
    assert_eq!(
        error.fix(),
        Some("run droidless auth login and quit the browser only once the Play Console shows")
    );
    assert!(page.closed());
    assert_eq!(SessionFile::read(data.path()).unwrap(), None);
}

#[test]
fn login_leaves_the_devtools_pipe_out_when_it_starts_the_window() {
    // Arrange: the window exits at once, as when a browser is already open on the profile.
    let data = TempDir::new().unwrap();
    let quit = Output {
        status: 0,
        stdout: Default::default(),
        stderr: Default::default(),
    };
    let runner = ScriptedProcessRunner::new().then(quit);
    let browser = BrowserPath {
        kind: BrowserKind::Chrome,
        program: PathBuf::from("/opt/chrome/chrome"),
    };
    let profile = profile_dir(data.path());
    let page = ScriptedPage::new();
    page.at(APP_LIST);
    let starts = Starts::of(&[&page]);
    let (messages, _said) = Messages::capture();
    let clock = clock();
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    let mut window = windower(
        &runner,
        &browser,
        &profile,
        Arc::clone(&clock) as Arc<dyn Clock>,
        Arc::clone(&sleeper) as Arc<dyn Sleeper>,
    );
    // Act
    let file = Session::login_with(
        &mut |url| starts.headless(url),
        &mut window,
        data.path(),
        &OsRandom,
        &messages,
        clock,
        sleeper,
    );
    // Assert
    let error = file.unwrap_err();
    assert_eq!(
        error.cause(),
        "a browser is already open on droidless's profile"
    );
    assert_eq!(runner.watched(), ["/opt/chrome/chrome"]);
    let ran = runner.ran();
    assert_eq!(ran.len(), 1);
    assert_eq!(
        ran[0].args.last().map(String::as_str),
        Some("https://play.google.com/console?hl=en")
    );
    assert!(
        !ran[0]
            .args
            .iter()
            .any(|arg| arg == "--remote-debugging-pipe")
    );
    assert!(!ran[0].args.iter().any(|arg| arg.starts_with("--headless")));
}

#[test]
fn open_refuses_under_no_input_when_google_asks_to_sign_in() {
    // Arrange
    let page = ScriptedPage::new();
    page.at(SIGN_IN);
    let starts = Starts::of(&[&page]);
    let (messages, said) = Messages::capture();
    let clock = clock();
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    let interaction = Interaction {
        no_input: true,
        ..at_terminal()
    };
    // Act
    let error = Session::open_with(
        &mut |url| starts.headless(url),
        &mut |url| starts.window(url),
        DEV,
        interaction,
        &messages,
        clock,
        sleeper,
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::WebSession);
    assert_eq!(error.cause(), "Google asked to sign in again");
    assert_eq!(error.fix(), Some("run droidless auth login"));
    assert_eq!(starts.asked(), [("headless", APP_LIST.to_owned())]);
    assert!(page.closed());
    assert_eq!(said.text(), "");
}

#[test]
fn open_signs_in_through_a_window_without_the_devtools_pipe_when_headless_lands_on_sign_in() {
    // Arrange
    let challenged = ScriptedPage::new();
    challenged.at(SIGN_IN);
    let headless = ScriptedPage::new();
    headless.at("https://play.google.com/console/u/0/developers/1111111111111111111/app-list");
    let starts = Starts::of(&[&challenged, &headless]);
    let (messages, said) = Messages::capture();
    let clock = clock();
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    // Act
    let session = Session::open_with(
        &mut |url| starts.headless(url),
        &mut |url| starts.window(url),
        DEV,
        at_terminal(),
        &messages,
        clock,
        sleeper,
    )
    .unwrap();
    // Assert
    assert_eq!(session.developer(), DEV);
    assert_eq!(
        starts.asked(),
        [
            ("headless", APP_LIST.to_owned()),
            ("window", APP_LIST.to_owned()),
            ("headless", APP_LIST.to_owned()),
        ]
    );
    assert!(challenged.closed());
    assert!(!headless.closed());
    assert_eq!(said.text(), SIGN_IN_TEXT);
}

#[test]
fn drop_closes_the_page_when_the_session_ends() {
    // Arrange
    let page = ScriptedPage::new();
    let clock = clock();
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    let session = Session::with_page(Box::new(page.clone()), DEV, clock, sleeper);
    // Act
    drop(session);
    // Assert
    assert!(page.closed());
}
