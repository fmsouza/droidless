use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use droidless_browser::{Page, ScriptedPage};
use droidless_core::{Interaction, Messages, OsRandom, Result, Stage};
use droidless_testkit::{AdvancingSleeper, FakeClock};
use tempfile::TempDir;

use super::*;

const DEV: &str = "1111111111111111111";
const APP_LIST: &str =
    "https://play.google.com/console/u/0/developers/1111111111111111111/app-list?hl=en";
const SIGN_IN: &str = "https://accounts.google.com/v3/signin/identifier?continue=x";

/// 1 700 000 000 s after the epoch: 2023-11-14T22:13:20Z.
fn clock() -> Arc<FakeClock> {
    Arc::new(FakeClock::at(
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000),
    ))
}

/// The pages each launch gives, in order, and the launches asked for: the URL and whether
/// headless.
#[derive(Default)]
struct Launches {
    pages: RefCell<VecDeque<ScriptedPage>>,
    asked: RefCell<Vec<(String, bool)>>,
}

impl Launches {
    fn of(pages: &[&ScriptedPage]) -> Self {
        Self {
            pages: RefCell::new(pages.iter().map(|page| (*page).clone()).collect()),
            asked: RefCell::default(),
        }
    }

    fn launch(&self, url: &str, headless: bool) -> Result<Box<dyn Page>> {
        self.asked.borrow_mut().push((url.to_owned(), headless));
        let page = self.pages.borrow_mut().pop_front().unwrap();
        Ok(Box::new(page))
    }

    fn asked(&self) -> Vec<(String, bool)> {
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
fn login_writes_the_session_file_when_a_developer_page_appears() {
    // Arrange
    let data = TempDir::new().unwrap();
    let page = ScriptedPage::new();
    page.at("https://play.google.com/console/u/0/developers/5166846112789481355/app-list");
    let launches = Launches::of(&[&page]);
    let (messages, said) = Messages::capture();
    let clock = clock();
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    // Act
    let file = Session::login_with(
        &mut |url, headless| launches.launch(url, headless),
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
        launches.asked(),
        [("https://play.google.com/console?hl=en".to_owned(), false)]
    );
    assert!(page.closed());
    assert!(fs::is_dir(&profile_dir(data.path())));
    assert_eq!(
        said.text(),
        "Sign in to Google in the browser droidless opened; it closes by itself\n"
    );
}

#[test]
fn open_refuses_under_no_input_when_google_asks_to_sign_in() {
    // Arrange
    let page = ScriptedPage::new();
    page.at(SIGN_IN);
    let launches = Launches::of(&[&page]);
    let (messages, said) = Messages::capture();
    let clock = clock();
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    let interaction = Interaction {
        no_input: true,
        ..at_terminal()
    };
    // Act
    let error = Session::open_with(
        &mut |url, headless| launches.launch(url, headless),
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
    assert_eq!(launches.asked(), [(APP_LIST.to_owned(), true)]);
    assert!(page.closed());
    assert_eq!(said.text(), "");
}

#[test]
fn open_signs_in_in_a_visible_browser_then_goes_on_headless_when_google_asks_at_a_terminal() {
    // Arrange
    let challenged = ScriptedPage::new();
    challenged.at(SIGN_IN);
    let visible = ScriptedPage::new();
    visible.at("https://play.google.com/console/u/0/developers/1111111111111111111/app-list");
    let headless = ScriptedPage::new();
    headless.at("https://play.google.com/console/u/0/developers/1111111111111111111/app-list");
    let launches = Launches::of(&[&challenged, &visible, &headless]);
    let (messages, said) = Messages::capture();
    let clock = clock();
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    // Act
    let session = Session::open_with(
        &mut |url, headless| launches.launch(url, headless),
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
        launches.asked(),
        [
            (APP_LIST.to_owned(), true),
            (APP_LIST.to_owned(), false),
            (APP_LIST.to_owned(), true),
        ]
    );
    assert!(challenged.closed());
    assert!(visible.closed());
    assert!(!headless.closed());
    assert_eq!(
        said.text(),
        "Sign in to Google in the browser droidless opened; it closes by itself\n"
    );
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
