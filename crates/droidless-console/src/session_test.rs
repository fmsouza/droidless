use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use droidless_browser::{BrowserKind, BrowserPath, Page, ScriptedPage};
use droidless_core::{Interaction, Messages, OsRandom, Output, Result, Stage};
use droidless_testkit::{AdvancingSleeper, FakeClock, ScriptedProcessRunner};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::page_console::{DIALOG, SAVED as SAVED_SCRIPT};

use super::*;

const DEV: &str = "1111111111111111111";
const APP_LIST: &str =
    "https://play.google.com/console/u/0/developers/1111111111111111111/app-list?hl=en";
const SIGN_IN: &str = "https://accounts.google.com/v3/signin/identifier?continue=x";
const SIGN_IN_TEXT: &str = "Sign in to Google in the browser droidless opened, then quit the browser once the Play Console shows\n";
const PICKER: &str = "https://play.google.com/console/u/0/developers/?hl=en";

/// What the picker page's script answers when its data lists `developers` (`startupData["4"]`,
/// each id with its name).
fn developer_list(developers: &[(&str, &str)]) -> Value {
    let list: Vec<Value> = developers
        .iter()
        .map(|(id, name)| json!({"1": {"1": id}, "3": name, "5": "USD", "9": "US"}))
        .collect();
    json!({"list": list, "page": null})
}

/// A page on `url` whose picker lists `developers`.
fn page_listing(url: &str, developers: &[(&str, &str)]) -> ScriptedPage {
    let page = ScriptedPage::new();
    page.at(url);
    page.on(DEVELOPERS, developer_list(developers));
    page
}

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
    /// Whether each page's address follows its navigations.
    moving: bool,
}

/// A scripted page whose address is the last one it navigated to.
struct Moves(ScriptedPage);

impl Page for Moves {
    fn navigate(&mut self, url: &str) -> Result<()> {
        self.0.navigate(url)?;
        self.0.at(url);
        Ok(())
    }

    fn url(&mut self) -> Result<String> {
        self.0.url()
    }

    fn evaluate(&mut self, script: &str) -> Result<Value> {
        self.0.evaluate(script)
    }

    fn click_at(&mut self, x: f64, y: f64) -> Result<()> {
        self.0.click_at(x, y)
    }

    fn press_enter(&mut self) -> Result<()> {
        self.0.press_enter()
    }

    fn wait_until(&mut self, script: &str, timeout: Duration) -> Result<bool> {
        self.0.wait_until(script, timeout)
    }

    fn allow_downloads(&mut self, dir: &std::path::Path) -> Result<()> {
        self.0.allow_downloads(dir)
    }

    fn wait_download(&mut self, timeout: Duration) -> Result<PathBuf> {
        self.0.wait_download(timeout)
    }

    fn call_with_secret(
        &mut self,
        function: &str,
        secret: &droidless_core::Secret,
    ) -> Result<Value> {
        self.0.call_with_secret(function, secret)
    }

    fn close(self: Box<Self>) -> Result<()> {
        Box::new(self.0).close()
    }
}

impl Starts {
    fn of(pages: &[&ScriptedPage]) -> Self {
        Self {
            pages: RefCell::new(pages.iter().map(|page| (*page).clone()).collect()),
            asked: RefCell::default(),
            moving: false,
        }
    }

    /// As `of`, with each page's address following its navigations.
    fn moving(pages: &[&ScriptedPage]) -> Self {
        Self {
            moving: true,
            ..Self::of(pages)
        }
    }

    fn headless(&self, url: &str) -> Result<Box<dyn Page>> {
        self.asked.borrow_mut().push(("headless", url.to_owned()));
        let page = self.pages.borrow_mut().pop_front().unwrap();
        if self.moving {
            return Ok(Box::new(Moves(page)));
        }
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
    let page = page_listing(
        "https://play.google.com/console/u/0/developers/5166846112789481355/app-list",
        &[("5166846112789481355", "")],
    );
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

#[cfg(unix)]
#[test]
fn login_tightens_the_profile_to_0700_when_it_already_exists_open_to_others() {
    // Arrange
    use std::os::unix::fs::PermissionsExt;
    let data = TempDir::new().unwrap();
    let profile = profile_dir(data.path());
    std::fs::create_dir(&profile).unwrap();
    std::fs::set_permissions(&profile, std::fs::Permissions::from_mode(0o755)).unwrap();
    let page = ScriptedPage::new();
    page.at(SIGN_IN);
    let starts = Starts::of(&[&page]);
    let (messages, _said) = Messages::capture();
    let clock = clock();
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    // Act
    let _refused = Session::login_with(
        &mut |url| starts.headless(url),
        &mut |url| starts.window(url),
        data.path(),
        &OsRandom,
        &messages,
        clock,
        sleeper,
    );
    // Assert
    let mode = fs::owner_and_mode(&profile).unwrap().map(|(_, mode)| mode);
    assert_eq!(mode, Some(0o700));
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
    let page = page_listing(APP_LIST, &[(DEV, "")]);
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
    let headless = page_listing(
        "https://play.google.com/console/u/0/developers/1111111111111111111/app-list",
        &[(DEV, "Example Developer")],
    );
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

#[test]
fn login_lists_every_reached_developer_when_the_list_is_read() {
    // Arrange: the Console lands on the second of the two developers the account reaches.
    let data = TempDir::new().unwrap();
    let page = page_listing(
        "https://play.google.com/console/u/0/developers/3333333333333333333/app-list",
        &[
            (DEV, "Example Developer"),
            ("3333333333333333333", "Other Developer"),
        ],
    );
    let starts = Starts::of(&[&page]);
    let (messages, _said) = Messages::capture();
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
    assert_eq!(
        file.developers,
        [
            DeveloperRef {
                id: "3333333333333333333".to_owned(),
                name: "Other Developer".to_owned(),
            },
            DeveloperRef {
                id: DEV.to_owned(),
                name: "Example Developer".to_owned(),
            },
        ]
    );
    assert_eq!(
        SessionFile::read(data.path()).unwrap().unwrap().developers,
        file.developers
    );
    assert_eq!(page.navigations(), [PICKER]);
    assert!(page.closed());
}

#[test]
fn login_refuses_and_closes_the_page_when_the_picker_is_neither_a_list_nor_a_developer_page() {
    // Arrange: the picker stays on its own address and carries no list and no developer.
    let data = TempDir::new().unwrap();
    let page = ScriptedPage::new();
    page.at(APP_LIST);
    page.on(DEVELOPERS, json!({"list": null, "page": null}));
    let starts = Starts::moving(&[&page]);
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
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(error.cause(), "the Console page has no developer list");
    assert!(page.closed());
    assert_eq!(SessionFile::read(data.path()).unwrap(), None);
}

#[test]
fn login_keeps_the_landed_developer_when_the_picker_has_no_list() {
    // Arrange: the picker sends the one developer's page back, whose data has no list.
    let data = TempDir::new().unwrap();
    let page = ScriptedPage::new();
    page.at("https://play.google.com/console/u/0/developers/3333333333333333333/app-list");
    page.on(
        DEVELOPERS,
        json!({"list": null, "page": "/console/u/0/developers/3333333333333333333"}),
    );
    let starts = Starts::of(&[&page]);
    let (messages, _said) = Messages::capture();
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
    assert_eq!(
        file.developers,
        [DeveloperRef {
            id: "3333333333333333333".to_owned(),
            name: String::new(),
        }]
    );
    assert!(page.closed());
}

#[test]
fn open_proceeds_when_the_picker_redirects_to_the_one_developer() {
    // Arrange: the picker's address becomes the developer's page, with no list in its data.
    let page = ScriptedPage::new();
    page.at(APP_LIST);
    page.on(DEVELOPERS, json!({"list": null, "page": null}));
    let starts = Starts::of(&[&page]);
    let (messages, _said) = Messages::capture();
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
    assert!(!page.closed());
}

#[test]
fn open_proceeds_when_the_page_data_names_the_developer_and_the_address_does_not() {
    // Arrange: the picker keeps its address; its data is a developer page's.
    let page = ScriptedPage::new();
    page.at(APP_LIST);
    page.on(
        DEVELOPERS,
        json!({"list": null, "page": "/console/u/0/developers/1111111111111111111"}),
    );
    let starts = Starts::moving(&[&page]);
    let (messages, _said) = Messages::capture();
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
    );
    // Assert
    assert!(session.is_ok(), "{session:?}");
    assert_eq!(page.navigations(), [PICKER, APP_LIST]);
}

#[test]
fn open_names_the_one_reached_developer_when_the_picker_redirects_to_another() {
    // Arrange: the one developer the account reaches is not DEV.
    let page = ScriptedPage::new();
    page.at("https://play.google.com/console/u/0/developers/3333333333333333333/app-list");
    page.on(DEVELOPERS, json!({"list": null, "page": null}));
    let starts = Starts::of(&[&page]);
    let (messages, _said) = Messages::capture();
    let clock = clock();
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    // Act
    let error = Session::open_with(
        &mut |url| starts.headless(url),
        &mut |url| starts.window(url),
        DEV,
        at_terminal(),
        &messages,
        clock,
        sleeper,
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 24);
    assert!(
        error.cause().ends_with("it reaches 3333333333333333333 ()"),
        "{}",
        error.cause()
    );
    assert!(page.closed());
}

#[test]
fn open_names_the_reached_accounts_when_the_developer_is_another() {
    // Arrange: the account reaches two developers, neither of them DEV.
    let page = page_listing(
        "https://play.google.com/console/u/0/developers/3333333333333333333/app-list",
        &[
            ("3333333333333333333", "Other Developer"),
            ("4444444444444444444", "Third Developer"),
        ],
    );
    let starts = Starts::of(&[&page]);
    let (messages, _said) = Messages::capture();
    let clock = clock();
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    // Act
    let error = Session::open_with(
        &mut |url| starts.headless(url),
        &mut |url| starts.window(url),
        DEV,
        at_terminal(),
        &messages,
        clock,
        sleeper,
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::WebSession);
    assert_eq!(error.exit_code(), 24);
    assert_eq!(
        error.cause(),
        "the Google account signed in does not reach developer 1111111111111111111; it reaches \
         3333333333333333333 (Other Developer), 4444444444444444444 (Third Developer)"
    );
    assert_eq!(
        error.fix(),
        Some(
            "sign in with the Google account that has developer 1111111111111111111 (droidless \
             auth login), or set the right developer"
        )
    );
    assert!(page.closed());
}

#[test]
fn open_returns_to_the_app_list_when_the_developer_is_reached() {
    // Arrange
    let page = page_listing(APP_LIST, &[(DEV, "Example Developer")]);
    let starts = Starts::of(&[&page]);
    let (messages, _said) = Messages::capture();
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
    assert_eq!(page.navigations(), [PICKER, APP_LIST]);
    assert!(!page.closed());
}

#[test]
fn open_closes_the_page_when_the_console_does_not_open_in_60_s() {
    // Arrange: the page stays on about:blank.
    let page = ScriptedPage::new();
    let starts = Starts::of(&[&page]);
    let (messages, _said) = Messages::capture();
    let clock = clock();
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    // Act
    let error = Session::open_with(
        &mut |url| starts.headless(url),
        &mut |url| starts.window(url),
        DEV,
        at_terminal(),
        &messages,
        clock,
        sleeper,
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.cause(), "the Play Console did not open in 60 s");
    assert!(page.closed());
}

#[test]
fn open_refuses_when_google_still_asks_to_sign_in_after_the_window() {
    // Arrange
    let challenged = ScriptedPage::new();
    challenged.at(SIGN_IN);
    let still = ScriptedPage::new();
    still.at(SIGN_IN);
    let starts = Starts::of(&[&challenged, &still]);
    let (messages, _said) = Messages::capture();
    let clock = clock();
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    // Act
    let error = Session::open_with(
        &mut |url| starts.headless(url),
        &mut |url| starts.window(url),
        DEV,
        at_terminal(),
        &messages,
        clock,
        sleeper,
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::WebSession);
    assert_eq!(error.exit_code(), 24);
    assert_eq!(error.cause(), "Google asked to sign in again");
    assert_eq!(starts.asked().len(), 3);
    assert!(challenged.closed());
    assert!(still.closed());
}

#[test]
fn open_passes_the_window_error_through_when_the_window_fails() {
    // Arrange
    let challenged = ScriptedPage::new();
    challenged.at(SIGN_IN);
    let starts = Starts::of(&[&challenged]);
    let (messages, _said) = Messages::capture();
    let clock = clock();
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    // Act
    let error = Session::open_with(
        &mut |url| starts.headless(url),
        &mut |_| {
            Err(
                droidless_core::Error::new(Stage::WebSession, "the window failed")
                    .with_fix("the window's fix"),
            )
        },
        DEV,
        at_terminal(),
        &messages,
        clock,
        sleeper,
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.cause(), "the window failed");
    assert_eq!(error.fix(), Some("the window's fix"));
    assert_eq!(starts.asked(), [("headless", APP_LIST.to_owned())]);
}

#[test]
fn launcher_starts_the_browser_headless_with_the_devtools_pipe_when_asked_for_a_page() {
    // Arrange: no pipe is queued, so the start fails once the command is recorded.
    let data = TempDir::new().unwrap();
    let runner = ScriptedProcessRunner::new();
    let browser = BrowserPath {
        kind: BrowserKind::Chrome,
        program: PathBuf::from("/opt/chrome/chrome"),
    };
    let profile = profile_dir(data.path());
    let clock = clock();
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    let mut launch = launcher(&runner, &browser, &profile, clock, sleeper, None);
    // Act
    let started = launch(APP_LIST);
    // Assert
    assert!(started.is_err());
    let ran = runner.ran();
    assert_eq!(ran.len(), 1);
    assert!(ran[0].args.iter().any(|arg| arg == "--headless=new"));
    assert!(
        ran[0]
            .args
            .iter()
            .any(|arg| arg == "--remote-debugging-pipe")
    );
    assert_eq!(ran[0].args.last().map(String::as_str), Some(APP_LIST));
}

/// A trace sink that keeps its lines.
#[derive(Debug, Default)]
struct Kept(std::sync::Mutex<Vec<String>>);

impl droidless_browser::TraceSink for Kept {
    fn line(&self, text: &str) {
        self.0.lock().unwrap().push(text.to_owned());
    }
}

#[test]
fn launcher_traces_the_browsers_first_command_when_given_a_trace() {
    // Arrange: one pipe whose browser never answers, kept open, and none for the retry.
    let data = TempDir::new().unwrap();
    let (commands, to_child) = std::io::pipe().unwrap();
    let (from_child, answers) = std::io::pipe().unwrap();
    let runner = ScriptedProcessRunner::new().then_piped(droidless_core::DevtoolsPipe {
        to_child: Box::new(to_child),
        from_child: Box::new(from_child),
    });
    let browser = BrowserPath {
        kind: BrowserKind::Chrome,
        program: PathBuf::from("/opt/chrome/chrome"),
    };
    let profile = profile_dir(data.path());
    let clock = clock();
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    let kept = Arc::new(Kept::default());
    let trace: Arc<dyn droidless_browser::TraceSink> = kept.clone();
    let mut launch = launcher(&runner, &browser, &profile, clock, sleeper, Some(trace));
    // Act
    let started = launch(APP_LIST);
    // Assert
    assert!(started.is_err());
    let lines = kept.0.lock().unwrap().clone();
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("> Target.getTargets")),
        "{lines:?}"
    );
    drop((commands, answers));
}

#[test]
fn wait_saved_waits_for_the_consoles_snackbar_when_the_session_saves() {
    // Arrange
    let page = ScriptedPage::new();
    page.at(APP_LIST);
    page.on(DIALOG, json!({"state": "none"}));
    page.on(DIALOG, json!({"state": "none"}));
    page.on(SAVED_SCRIPT, Value::Bool(true));
    let clock = clock();
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    let mut session = Session::with_page(Box::new(page.clone()), DEV, clock, sleeper);
    // Act
    let saved = session.wait_saved();
    // Assert
    assert!(matches!(saved, Ok(true)), "{saved:?}");
    let waited = page
        .scripts()
        .into_iter()
        .find(|script| script.contains(SAVED_SCRIPT))
        .unwrap();
    assert!(
        waited.contains(r#"["material-snackbar-panel"]"#),
        "{waited}"
    );
}

const ROOT_PICKER: &str = "https://play.google.com/console/developers/?hl=en";

#[test]
fn landed_knows_the_picker_when_its_path_has_no_account_segment() {
    // Arrange
    let mut page = ScriptedPage::new();
    page.at(ROOT_PICKER);
    let clock = clock();
    let sleeper = AdvancingSleeper::new(Arc::clone(&clock));
    // Act
    let landing = landed(&mut page, &*clock, &sleeper).unwrap();
    // Assert
    assert!(matches!(landing, Landed::Picker));
    assert!(sleeper.slept().is_empty());
}

#[test]
fn landed_knows_the_picker_when_its_path_has_an_account_segment() {
    // Arrange
    let mut page = ScriptedPage::new();
    page.at("https://play.google.com/console/u/1/developers#top");
    let clock = clock();
    let sleeper = AdvancingSleeper::new(Arc::clone(&clock));
    // Act
    let landing = landed(&mut page, &*clock, &sleeper).unwrap();
    // Assert
    assert!(matches!(landing, Landed::Picker));
}

#[test]
fn landed_waits_when_the_console_path_is_neither_picker_nor_developer() {
    // Arrange: a path below `developers/` that is not a developer id.
    let mut page = ScriptedPage::new();
    page.at("https://play.google.com/console/developers/create");
    let clock = clock();
    let sleeper = AdvancingSleeper::new(Arc::clone(&clock));
    // Act
    let error = landed(&mut page, &*clock, &sleeper).unwrap_err();
    // Assert
    assert_eq!(error.cause(), "the Play Console did not open in 60 s");
}

#[test]
fn login_reads_the_developers_from_the_picker_when_the_console_lands_there() {
    // Arrange: the account reaches two developers, so the Console stays on its picker.
    let data = TempDir::new().unwrap();
    let page = page_listing(
        ROOT_PICKER,
        &[
            (DEV, "Example Developer"),
            ("3333333333333333333", "Other Developer"),
        ],
    );
    let starts = Starts::of(&[&page]);
    let (messages, _said) = Messages::capture();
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
    assert_eq!(
        file.developers,
        [
            DeveloperRef {
                id: DEV.to_owned(),
                name: "Example Developer".to_owned(),
            },
            DeveloperRef {
                id: "3333333333333333333".to_owned(),
                name: "Other Developer".to_owned(),
            },
        ]
    );
    assert!(page.navigations().is_empty());
    assert!(page.closed());
}

#[test]
fn login_refuses_when_the_picker_lists_no_developer() {
    // Arrange
    let data = TempDir::new().unwrap();
    let page = page_listing(ROOT_PICKER, &[]);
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
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(error.exit_code(), 25);
    assert_eq!(
        error.cause(),
        "the Console's developer picker lists no developer account"
    );
    assert!(page.closed());
    assert_eq!(SessionFile::read(data.path()).unwrap(), None);
}

#[test]
fn open_names_the_reached_accounts_when_the_console_lands_on_the_picker() {
    // Arrange: the developer's app list sends this sign-in to the picker.
    let page = page_listing(
        ROOT_PICKER,
        &[
            ("3333333333333333333", "Other Developer"),
            ("4444444444444444444", "Third Developer"),
        ],
    );
    let starts = Starts::of(&[&page]);
    let (messages, _said) = Messages::capture();
    let clock = clock();
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    // Act
    let error = Session::open_with(
        &mut |url| starts.headless(url),
        &mut |url| starts.window(url),
        DEV,
        at_terminal(),
        &messages,
        clock,
        sleeper,
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::WebSession);
    assert_eq!(error.exit_code(), 24);
    assert_eq!(
        error.cause(),
        "the Google account signed in does not reach developer 1111111111111111111; it reaches \
         3333333333333333333 (Other Developer), 4444444444444444444 (Third Developer)"
    );
    assert!(page.navigations().is_empty());
    assert!(page.closed());
}

#[test]
fn developer_list_reads_the_startup_data_meta_tag_when_the_console_serves_one() {
    // Arrange: the Console moved its page data from a global into a meta tag (2026-12-17).
    let recipe = DEVELOPER_LIST_JS;
    // Act
    let reads_meta = recipe.contains(r#"meta.initialChunks[itemprop="startupData"]"#);
    let keeps_global = recipe.contains("window.serializedInitialChunks");
    // Assert
    assert!(reads_meta, "{recipe}");
    assert!(keeps_global, "{recipe}");
}

#[test]
fn listed_waits_for_the_page_data_when_the_picker_has_just_opened() {
    // Arrange: the picker's address shows before its page data, which ends a 1.3 MB page.
    let mut page = page_listing(ROOT_PICKER, &[(DEV, "Example Developer")]);
    page.on(PAGE_DATA, Value::Bool(true));
    // Act
    let developers = listed(&mut page).unwrap();
    // Assert
    assert_eq!(developers.len(), 1);
    let scripts = page.scripts();
    let waited = scripts.iter().position(|script| script.contains(PAGE_DATA));
    let read = scripts
        .iter()
        .position(|script| script.contains(DEVELOPERS));
    assert!(waited.is_some() && waited < read, "{scripts:?}");
}
