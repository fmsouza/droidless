use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use droidless_browser::ScriptedPage;
use droidless_core::{Secret, Stage};
use droidless_testkit::{AdvancingSleeper, FakeClock};
use serde_json::{Value, json};

use super::*;
use crate::rpc::READ;
use crate::{Host, Rpc};

const DEV: &str = "1111111111111111111";

const SAVED_NOTICE: Control = Control {
    name: "saved notice",
    selectors: &["[role=status]"],
};

const SAVE: Control = Control {
    name: "Save button",
    selectors: &[r#"[debug-id="missing"]"#, r#"[debug-id="save-button"]"#],
};

const CONSENT: Control = Control {
    name: "consent checkbox",
    selectors: &[r#"[formcontrolname="consent"]"#],
};

const LIST_CHECKBOX: Control = Control {
    name: "email list checkbox",
    selectors: &[r#"[debug-id="email-list-table"] mat-checkbox"#],
};

const EMAILS: Control = Control {
    name: "email addresses field",
    selectors: &[r#"[debug-id="email-input"]"#],
};

const PASSWORD: Control = Control {
    name: "password field",
    selectors: &[r#"input[formcontrolname="password"]"#],
};

fn console(page: &ScriptedPage) -> PageConsole<ScriptedPage> {
    let clock = Arc::new(FakeClock::at(SystemTime::UNIX_EPOCH));
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    PageConsole::new(page.clone(), DEV.to_owned(), SAVED_NOTICE, clock, sleeper)
}

fn apps_read() -> Rpc {
    Rpc {
        host: Host::Apps,
        method: "POST",
        path: "v1/developers/1111111111111111111/apps:list".to_owned(),
        body: Some(json!([1])),
    }
}

fn found(index: usize, x: f64, y: f64, checked: Value) -> Value {
    json!({"index": index, "x": x, "y": y, "checked": checked})
}

/// A `ScriptedPage` that lands on Google's sign-in once a wait has run, as a session that
/// expires during a save or a download does.
#[derive(Debug)]
struct SignsOutWhileWaiting {
    page: ScriptedPage,
    waited: bool,
}

impl Page for SignsOutWhileWaiting {
    fn navigate(&mut self, url: &str) -> droidless_core::Result<()> {
        self.page.navigate(url)
    }

    fn url(&mut self) -> droidless_core::Result<String> {
        if self.waited {
            return Ok("https://accounts.google.com/v3/signin/challenge".to_owned());
        }
        self.page.url()
    }

    fn evaluate(&mut self, script: &str) -> droidless_core::Result<Value> {
        self.page.evaluate(script)
    }

    fn click_at(&mut self, x: f64, y: f64) -> droidless_core::Result<()> {
        self.page.click_at(x, y)
    }

    fn press_enter(&mut self) -> droidless_core::Result<()> {
        self.page.press_enter()
    }

    fn wait_until(&mut self, script: &str, timeout: Duration) -> droidless_core::Result<bool> {
        self.waited = true;
        self.page.wait_until(script, timeout)
    }

    fn allow_downloads(&mut self, dir: &Path) -> droidless_core::Result<()> {
        self.page.allow_downloads(dir)
    }

    fn wait_download(&mut self, timeout: Duration) -> droidless_core::Result<PathBuf> {
        self.waited = true;
        self.page.wait_download(timeout)
    }

    fn call_with_secret(
        &mut self,
        function: &str,
        secret: &Secret,
    ) -> droidless_core::Result<Value> {
        self.page.call_with_secret(function, secret)
    }

    fn close(self: Box<Self>) -> droidless_core::Result<()> {
        Box::new(self.page).close()
    }
}

fn signs_out(page: &ScriptedPage) -> PageConsole<SignsOutWhileWaiting> {
    let clock = Arc::new(FakeClock::at(SystemTime::UNIX_EPOCH));
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    let page = SignsOutWhileWaiting {
        page: page.clone(),
        waited: false,
    };
    PageConsole::new(page, DEV.to_owned(), SAVED_NOTICE, clock, sleeper)
}

fn no_dialog() -> Value {
    json!({"state": "none"})
}

/// A dialog holding a next control at `(x, y)` and the tour's pagination circles.
fn tour(x: f64, y: f64) -> Value {
    json!({"state": "next", "x": x, "y": y, "circles": true})
}

/// A dialog holding a next control at `(x, y)` but no pagination circles: not the tour.
fn stepper_dialog(x: f64, y: f64) -> Value {
    json!({"state": "next", "x": x, "y": y, "circles": false})
}

#[test]
fn read_returns_the_body_when_the_console_answers_200() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(
        READ,
        json!({"status": 200, "body": "[[\"2222222222222222222\"]]"}),
    );
    let mut console = console(&page);
    // Act
    let body = console.read(&apps_read()).unwrap();
    // Assert
    assert_eq!(body, json!([["2222222222222222222"]]));
    let scripts = page.scripts();
    assert_eq!(scripts.len(), 1);
    assert!(scripts[0].contains(
        "https://playconsoleapps-pa.clients6.google.com/v1/developers/1111111111111111111/apps:list"
    ));
}

#[test]
fn read_reports_the_session_gone_when_the_console_answers_401() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(READ, json!({"status": 401, "body": ""}));
    let mut console = console(&page);
    // Act
    let refused = console.read(&apps_read()).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::WebSession);
    assert_eq!(
        refused.cause(),
        "the Console answered 401 to v1/developers/1111111111111111111/apps:list: the session is gone"
    );
}

#[test]
fn read_refuses_with_path_and_status_when_the_console_answers_500() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(READ, json!({"status": 500, "body": "oops"}));
    let mut console = console(&page);
    // Act
    let refused = console.read(&apps_read()).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "the Console answered 500 to v1/developers/1111111111111111111/apps:list"
    );
    assert_eq!(refused.status(), Some(500));
}

#[test]
fn press_clicks_the_centre_of_the_first_matching_selector_when_the_first_is_missing() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(DIALOG, no_dialog())
        .on(LOCATE, found(1, 40.5, 12.0, Value::Null))
        .on(MARK, Value::Null);
    let mut console = console(&page);
    // Act
    console.press(&SAVE).unwrap();
    // Assert
    assert_eq!(page.clicks(), [(40.5, 12.0)]);
    let locate = page
        .scripts()
        .into_iter()
        .find(|script| script.contains(LOCATE))
        .unwrap();
    assert!(locate.contains(r#"["[debug-id=\"missing\"]","[debug-id=\"save-button\"]"]"#));
}

#[test]
fn set_checked_does_not_click_when_already_in_that_state() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(LOCATE, found(0, 10.0, 20.0, json!(true)));
    let mut console = console(&page);
    // Act
    console.set_checked(&CONSENT, true).unwrap();
    // Assert
    assert!(page.clicks().is_empty());
}

#[test]
fn set_checked_clicks_once_and_waits_for_the_change_when_the_state_differs() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(LOCATE, found(0, 10.0, 20.0, json!(false)))
        .on(LOCATE, found(0, 10.0, 20.0, json!(false)))
        .on(LOCATE, found(0, 10.0, 20.0, json!(true)));
    let mut console = console(&page);
    // Act
    console.set_checked(&CONSENT, true).unwrap();
    // Assert
    assert_eq!(page.clicks(), [(10.0, 20.0)]);
}

#[test]
fn set_checked_refuses_when_the_click_does_not_change_the_state() {
    // Arrange
    let page = ScriptedPage::new();
    for _ in 0..80 {
        page.on(LOCATE, found(0, 10.0, 20.0, json!(true)));
    }
    let mut console = console(&page);
    // Act
    let refused = console.set_checked(&CONSENT, false).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "the consent checkbox did not change when droidless clicked it"
    );
    assert_eq!(page.clicks(), [(10.0, 20.0)]);
}

#[test]
fn set_checked_refuses_when_the_control_has_no_checked_state() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(LOCATE, found(0, 10.0, 20.0, Value::Null));
    let mut console = console(&page);
    // Act
    let refused = console.set_checked(&CONSENT, true).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "the consent checkbox shows no checked state"
    );
    assert!(page.clicks().is_empty());
}

#[test]
fn fill_secret_keeps_the_value_out_of_every_script_when_filling() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(FILL, json!(0)).on(FILL, Value::Null);
    let mut console = console(&page);
    let secret = Secret::from("hunter2-reviewer".to_owned());
    // Act
    console.fill_secret(&PASSWORD, &secret).unwrap();
    let refused = console.fill_secret(&PASSWORD, &secret).unwrap_err();
    // Assert
    let scripts = page.scripts();
    assert_eq!(scripts.len(), 2);
    assert!(scripts.iter().all(|script| script.contains("<secret>")));
    assert!(scripts.iter().all(|script| !script.contains("hunter2")));
    assert!(!format!("{refused}").contains("hunter2"));
    assert_eq!(refused.cause(), "the Console page has no password field");
}

#[test]
fn fill_sets_the_value_and_tells_the_page_when_a_selector_matches() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(FILL, json!(0));
    let mut console = console(&page);
    // Act
    console
        .fill(&PASSWORD, "https://example.com/\"privacy\"")
        .unwrap();
    // Assert
    let script = &page.scripts()[0];
    assert!(script.contains(r#""https://example.com/\"privacy\"""#));
    assert!(script.contains(r#"input[formcontrolname=\"password\"]"#));
}

#[test]
fn fill_refuses_naming_the_control_when_no_selector_matches() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(FILL, Value::Null);
    let mut console = console(&page);
    // Act
    let refused = console.fill(&PASSWORD, "x").unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(refused.cause(), "the Console page has no password field");
}

#[test]
fn open_adds_hl_en_when_navigating() {
    // Arrange
    let page = ScriptedPage::new();
    let mut console = console(&page);
    // Act
    console.open("app-list").unwrap();
    console
        .open("/app/2222222222222222222/app-content?tab=1")
        .unwrap();
    // Assert
    assert_eq!(
        page.navigations(),
        [
            "https://play.google.com/console/u/0/developers/1111111111111111111/app-list?hl=en",
            "https://play.google.com/console/u/0/developers/1111111111111111111/app/2222222222222222222/app-content?tab=1&hl=en",
        ]
    );
}

#[test]
fn any_step_reports_a_challenge_when_the_page_is_on_accounts_google_com() {
    // Arrange
    let page = ScriptedPage::new();
    page.at("https://accounts.google.com/v3/signin/identifier?continue=x");
    let mut console = console(&page);
    let secret = Secret::from("s".to_owned());
    let dir = Path::new("/tmp/downloads");
    // Act
    let refusals = [
        console.read(&apps_read()).map(drop),
        console.open("app-list"),
        console.fill(&PASSWORD, "x"),
        console.fill_secret(&PASSWORD, &secret),
        console.set_checked(&CONSENT, true),
        console.press(&SAVE),
        console.present(&SAVE).map(drop),
        console.wait_saved().map(drop),
        console.download(&SAVE, dir).map(drop),
    ];
    // Assert
    for refused in refusals {
        let refused = refused.unwrap_err();
        assert_eq!(refused.stage(), Stage::WebSession);
        assert_eq!(refused.cause(), "Google asked to sign in again");
        assert_eq!(refused.fix(), Some("run droidless auth login"));
    }
    assert!(page.clicks().is_empty());
}

#[test]
fn present_returns_the_selector_index_when_a_fallback_matches() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(LOCATE, found(1, 1.0, 2.0, Value::Null))
        .on(LOCATE, Value::Null);
    let mut console = console(&page);
    // Act
    let fallback = console.present(&SAVE).unwrap();
    let missing = console.present(&SAVE).unwrap();
    // Assert
    assert_eq!(fallback, Some(1));
    assert_eq!(missing, None);
    assert!(page.clicks().is_empty());
}

#[test]
fn wait_for_finds_the_control_when_it_shows_after_the_page_loads() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(LOCATE, Value::Null)
        .on(LOCATE, Value::Null)
        .on(LOCATE, found(1, 1.0, 2.0, Value::Null));
    let mut console = console(&page);
    // Act
    let index = console.wait_for(&SAVE);
    // Assert
    assert_eq!(index.unwrap(), 1);
    assert_eq!(
        page.scripts()
            .iter()
            .filter(|script| script.contains(LOCATE))
            .count(),
        3
    );
    assert!(page.clicks().is_empty());
}

#[test]
fn wait_for_refuses_with_25_naming_the_control_and_page_when_it_never_shows() {
    // Arrange
    let page = ScriptedPage::new();
    for _ in 0..200 {
        page.on(LOCATE, Value::Null);
    }
    let mut console = console(&page);
    console
        .open("app/2222222222222222222/app-content/health")
        .unwrap();
    // Act
    let refused = console.wait_for(&SAVE).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(refused.exit_code(), 25);
    assert_eq!(
        refused.cause(),
        "the Console page app/2222222222222222222/app-content/health showed no Save button within 20 s"
    );
    let looks = page
        .scripts()
        .iter()
        .filter(|script| script.contains(LOCATE))
        .count();
    assert!((80..=82).contains(&looks), "{looks}");
}

#[test]
fn wait_gone_returns_when_the_control_goes() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(LOCATE, found(0, 1.0, 2.0, Value::Null))
        .on(LOCATE, found(0, 1.0, 2.0, Value::Null))
        .on(LOCATE, Value::Null);
    let mut console = console(&page);
    // Act
    let gone = console.wait_gone(&SAVE);
    // Assert
    gone.unwrap();
    assert_eq!(
        page.scripts()
            .iter()
            .filter(|script| script.contains(LOCATE))
            .count(),
        3
    );
    assert!(page.clicks().is_empty());
}

#[test]
fn wait_gone_refuses_with_25_naming_the_control_and_page_when_it_stays() {
    // Arrange
    let page = ScriptedPage::new();
    for _ in 0..200 {
        page.on(LOCATE, found(0, 1.0, 2.0, Value::Null));
    }
    let mut console = console(&page);
    console
        .open("app/2222222222222222222/app-content/testing-credentials")
        .unwrap();
    // Act
    let refused = console.wait_gone(&SAVE).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(refused.exit_code(), 25);
    assert_eq!(
        refused.cause(),
        "the Console page app/2222222222222222222/app-content/testing-credentials still showed the Save button after 20 s"
    );
    let looks = page
        .scripts()
        .iter()
        .filter(|script| script.contains(LOCATE))
        .count();
    assert!((80..=82).contains(&looks), "{looks}");
}

#[test]
fn press_refuses_when_an_unexpected_dialog_is_open() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(DIALOG, json!({"state": "dialog"}))
        .on(LOCATE, found(0, 1.0, 2.0, Value::Null));
    let mut console = console(&page);
    // Act
    let refused = console.press(&SAVE).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "the Console showed a dialog droidless does not expect"
    );
    assert!(page.clicks().is_empty());
}

#[test]
fn press_closes_the_tour_when_a_tour_dialog_is_open() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(DIALOG, tour(5.0, 6.0))
        .on(DIALOG, no_dialog())
        .on(LOCATE, found(0, 50.0, 60.0, Value::Null))
        .on(MARK, Value::Null);
    let mut console = console(&page);
    // Act
    console.press(&SAVE).unwrap();
    // Assert
    assert_eq!(page.clicks(), [(5.0, 6.0), (50.0, 60.0)]);
    let dialog = page
        .scripts()
        .into_iter()
        .find(|script| script.contains(DIALOG))
        .unwrap();
    assert!(dialog.contains(r#"[debug-id=\"save-button\"]"#));
}

#[test]
fn press_presses_next_until_the_carousel_goes_when_a_tour_has_several_pages() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(DIALOG, tour(5.0, 6.0))
        .on(DIALOG, tour(7.0, 8.0))
        .on(DIALOG, no_dialog())
        .on(LOCATE, found(0, 50.0, 60.0, Value::Null))
        .on(MARK, Value::Null);
    let mut console = console(&page);
    // Act
    console.press(&SAVE).unwrap();
    // Assert
    assert_eq!(page.clicks(), [(5.0, 6.0), (7.0, 8.0), (50.0, 60.0)]);
    let dialog = page
        .scripts()
        .into_iter()
        .find(|script| script.contains(DIALOG))
        .unwrap();
    assert!(dialog.contains(r#"[debug-id=\"desktop-navigation-next-button\"]"#));
    assert!(dialog.contains(r#"[debug-id=\"next-button\"]"#));
}

#[test]
fn press_refuses_without_pressing_the_control_when_the_tour_never_goes() {
    // Arrange
    let page = ScriptedPage::new();
    for _ in 0..=TOUR_PRESSES {
        page.on(DIALOG, tour(5.0, 6.0));
    }
    let mut console = console(&page);
    // Act
    let refused = console.press(&SAVE).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert!(refused.cause().contains("tour"), "{}", refused.cause());
    assert_eq!(page.clicks().len(), TOUR_PRESSES);
}

#[test]
fn press_refuses_without_a_click_when_a_dialog_holds_next_but_no_pagination_circle() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(DIALOG, stepper_dialog(5.0, 6.0));
    let mut console = console(&page);
    // Act
    let refused = console.press(&SAVE).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "the Console showed a dialog droidless does not expect"
    );
    assert!(page.clicks().is_empty());
    let dialog = page
        .scripts()
        .into_iter()
        .find(|script| script.contains(DIALOG))
        .unwrap();
    assert!(dialog.contains(r#"[debug-id=\"pagination-circle\"]"#));
}

#[test]
fn wait_saved_refuses_without_a_click_when_a_dialog_holds_next_but_no_pagination_circle() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(DIALOG, no_dialog())
        .on(SAVED, json!(true))
        .on(DIALOG, stepper_dialog(5.0, 6.0));
    let mut console = console(&page);
    // Act
    let refused = console.wait_saved().unwrap_err();
    // Assert
    assert_eq!(refused.exit_code(), 25);
    assert_eq!(
        refused.cause(),
        "the Console showed a dialog droidless does not expect"
    );
    assert!(page.clicks().is_empty());
}

#[test]
fn wait_saved_returns_when_the_saved_notice_shows() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(DIALOG, no_dialog())
        .on(SAVED, json!(false))
        .on(SAVED, json!(true))
        .on(DIALOG, no_dialog());
    let mut console = console(&page);
    // Act
    let shown = console.wait_saved().unwrap();
    // Assert
    assert!(shown);
    let saved = page
        .scripts()
        .into_iter()
        .find(|script| script.contains(SAVED))
        .unwrap();
    assert!(saved.contains(r#"["[role=status]"]"#));
}

#[test]
fn wait_saved_refuses_when_an_unexpected_dialog_opens_while_waiting() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(DIALOG, no_dialog())
        .on(SAVED, json!(true))
        .on(DIALOG, json!({"state": "dialog"}));
    let mut console = console(&page);
    // Act
    let refused = console.wait_saved().unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "the Console showed a dialog droidless does not expect"
    );
}

#[test]
fn wait_saved_quotes_the_dialogs_text_when_an_unexpected_dialog_opens() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(DIALOG, no_dialog()).on(SAVED, json!(true)).on(
        DIALOG,
        json!({"state": "dialog", "text": "Changes saved Send for review"}),
    );
    let mut console = console(&page);
    // Act
    let refused = console.wait_saved().unwrap_err();
    // Assert
    assert_eq!(
        refused.cause(),
        "the Console showed a dialog droidless does not expect: \"Changes saved Send for review\""
    );
}

#[test]
fn wait_saved_closes_the_save_confirmation_when_the_console_asks_to_go_to_publishing() {
    // Arrange: since 2026-12 a save ends in "Go to Publishing overview?", not a snackbar.
    let page = ScriptedPage::new();
    page.on(DIALOG, no_dialog())
        .on(SAVED, json!(true))
        .on(DIALOG, json!({"state": "saved", "x": 3.0, "y": 4.0}));
    let mut console = console(&page);
    // Act
    let saved = console.wait_saved().unwrap();
    // Assert
    assert!(saved);
    assert_eq!(page.clicks(), [(3.0, 4.0)]);
}

#[test]
fn wait_saved_looks_for_the_save_confirmations_controls_when_it_checks_for_dialogs() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(DIALOG, no_dialog())
        .on(SAVED, json!(true))
        .on(DIALOG, no_dialog());
    let mut console = console(&page);
    // Act
    console.wait_saved().unwrap();
    // Assert
    let checks: Vec<String> = page
        .scripts()
        .into_iter()
        .filter(|script| script.contains(DIALOG))
        .collect();
    let last = checks.last().unwrap();
    for control in ["yes-button", "no-button", "message", "close-icon-button"] {
        assert!(last.contains(control), "{control} in {last}");
    }
}

#[test]
fn press_refuses_the_save_confirmations_shape_when_no_save_was_made() {
    // Arrange: outside a save, a dialog of that shape is any other dialog.
    let page = ScriptedPage::new();
    page.on(DIALOG, json!({"state": "saved", "x": 3.0, "y": 4.0}));
    let mut console = console(&page);
    // Act
    let refused = console.press(&SAVE).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert!(page.clicks().is_empty());
}

#[test]
fn download_returns_the_file_when_its_control_is_pressed() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(DIALOG, no_dialog())
        .on(LOCATE, found(0, 7.0, 8.0, Value::Null))
        .on(MARK, Value::Null)
        .download(PathBuf::from("/tmp/downloads/report.csv"));
    let mut console = console(&page);
    // Act
    let file = console
        .download(&SAVE, Path::new("/tmp/downloads"))
        .unwrap();
    // Assert
    assert_eq!(file, PathBuf::from("/tmp/downloads/report.csv"));
    assert_eq!(page.clicks(), [(7.0, 8.0)]);
}

#[test]
fn close_closes_the_page_when_the_console_is_done() {
    // Arrange
    let page = ScriptedPage::new();
    let console = console(&page);
    // Act
    console.close().unwrap();
    // Assert
    assert!(page.closed());
}

#[test]
fn wait_saved_ignores_a_notice_that_was_showing_before_the_press_when_waiting() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(DIALOG, no_dialog())
        .on(LOCATE, found(0, 7.0, 8.0, Value::Null))
        .on(MARK, Value::Null)
        .on(DIALOG, no_dialog())
        .on(SAVED, json!(true))
        .on(DIALOG, no_dialog());
    let mut console = console(&page);
    // Act
    console.press(&SAVE).unwrap();
    console.wait_saved().unwrap();
    // Assert
    let scripts = page.scripts();
    let mark = scripts.iter().position(|s| s.contains(MARK)).unwrap();
    let locate = scripts.iter().position(|s| s.contains(LOCATE)).unwrap();
    assert!(
        locate < mark,
        "the notices are marked just before the click"
    );
    assert!(scripts[mark].contains(r#"["[role=status]"]"#));
    assert!(scripts[mark].contains("data-droidless-seen"));
    let saved = scripts.iter().find(|s| s.contains(SAVED)).unwrap();
    assert!(saved.contains(r#"fresh(["[role=status]"])"#));
    assert_eq!(page.clicks(), [(7.0, 8.0)]);
}

#[test]
fn wait_saved_reports_a_challenge_when_the_page_lands_on_sign_in_while_waiting() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(DIALOG, no_dialog()).on(SAVED, json!(false));
    let mut console = signs_out(&page);
    // Act
    let refused = console.wait_saved().unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::WebSession);
    assert_eq!(refused.cause(), "Google asked to sign in again");
}

#[test]
fn download_reports_a_challenge_when_the_page_lands_on_sign_in_while_waiting() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(DIALOG, no_dialog())
        .on(LOCATE, found(0, 7.0, 8.0, Value::Null))
        .on(MARK, Value::Null);
    let mut console = signs_out(&page);
    // Act
    let refused = console
        .download(&SAVE, Path::new("/tmp/downloads"))
        .unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::WebSession);
    assert_eq!(refused.cause(), "Google asked to sign in again");
}

#[test]
fn wait_saved_returns_false_when_no_notice_shows_and_the_page_stays_off_sign_in() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(DIALOG, no_dialog()).on(SAVED, json!(false));
    let mut console = console(&page);
    // Act
    let shown = console.wait_saved();
    // Assert
    assert!(matches!(shown, Ok(false)), "{shown:?}");
}

#[test]
fn open_puts_hl_en_before_the_fragment_when_the_path_has_one() {
    // Arrange
    let page = ScriptedPage::new();
    let mut console = console(&page);
    // Act
    console
        .open("app/2222222222222222222/main?x=1#store")
        .unwrap();
    console.open("app-list#top").unwrap();
    // Assert
    assert_eq!(
        page.navigations(),
        [
            "https://play.google.com/console/u/0/developers/1111111111111111111/app/2222222222222222222/main?x=1&hl=en#store",
            "https://play.google.com/console/u/0/developers/1111111111111111111/app-list?hl=en#top",
        ]
    );
}

const CATEGORY: Control = Control {
    name: "category read-out",
    selectors: &[r#"[debug-id="category-value"]"#],
};

#[test]
fn text_returns_the_trimmed_rendered_text_when_the_control_shows() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(TEXT, json!("  Travel & Local\n"));
    let mut console = console(&page);
    // Act
    let text = console.text(&CATEGORY).unwrap();
    // Assert
    assert_eq!(text, "Travel & Local");
    let script = &page.scripts()[0];
    assert!(
        script.contains(r#"[debug-id=\"category-value\"]"#),
        "{script}"
    );
    assert!(script.contains("innerText"), "{script}");
    assert!(page.clicks().is_empty());
}

#[test]
fn text_refuses_with_25_naming_the_control_when_no_selector_matches() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(TEXT, Value::Null);
    let mut console = console(&page);
    // Act
    let refused = console.text(&CATEGORY).unwrap_err();
    // Assert
    assert_eq!(refused.exit_code(), 25);
    assert_eq!(refused.cause(), "the Console page has no category read-out");
}

#[test]
fn enter_fills_the_field_then_presses_enter_when_the_field_shows() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(FILL, json!(0));
    let mut console = console(&page);
    // Act
    console.enter(&EMAILS, "a@example.com").unwrap();
    // Assert
    let script = &page.scripts()[0];
    assert!(script.contains(r#""a@example.com""#));
    assert!(script.contains(r#"[debug-id=\"email-input\"]"#));
    assert_eq!(page.keys(), ["Enter"]);
}

#[test]
fn enter_refuses_naming_the_control_and_presses_nothing_when_no_selector_matches() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(FILL, Value::Null);
    let mut console = console(&page);
    // Act
    let refused = console.enter(&EMAILS, "a@example.com").unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "the Console page has no email addresses field"
    );
    assert!(page.keys().is_empty());
}

#[test]
fn set_checked_labelled_selects_the_row_by_its_escaped_label_when_the_name_has_quotes() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(LOCATE, found(0, 10.0, 20.0, json!(false)))
        .on(LOCATE, found(0, 10.0, 20.0, json!(true)));
    let mut console = console(&page);
    // Act
    console
        .set_checked_labelled(&LIST_CHECKBOX, r#"QA "core" \ team"#, true)
        .unwrap();
    // Assert
    let script = &page.scripts()[0];
    let selector = Value::from(
        r#"[debug-id="email-list-table"] mat-checkbox[aria-label="QA \"core\" \\ team"]"#,
    )
    .to_string();
    assert!(script.contains(&selector), "{script}");
    assert_eq!(page.clicks(), [(10.0, 20.0)]);
}

#[test]
fn set_checked_labelled_refuses_naming_the_label_when_no_row_has_it() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(LOCATE, Value::Null);
    let mut console = console(&page);
    // Act
    let refused = console
        .set_checked_labelled(&LIST_CHECKBOX, "Beta testers", true)
        .unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "the Console page has no email list checkbox labelled \"Beta testers\""
    );
    assert!(page.clicks().is_empty());
}

const APP_OPTION: Control = Control {
    name: "app option",
    selectors: &["[role=option]"],
};

#[test]
fn pick_clicks_the_option_whose_label_ends_with_the_text_when_it_shows() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(DIALOG, no_dialog())
        .on(LOCATE, found(0, 30.0, 40.0, Value::Null));
    let mut console = console(&page);
    // Act
    console.pick(&APP_OPTION, ", com.example.app").unwrap();
    // Assert
    assert_eq!(page.clicks(), [(30.0, 40.0)]);
    let selector = Value::from(r#"[role=option][aria-label$=", com.example.app"]"#).to_string();
    let scripts = page.scripts();
    let locate = scripts
        .iter()
        .find(|script| script.contains(LOCATE))
        .unwrap();
    assert!(locate.contains(&selector), "{locate}");
    let dialog = scripts
        .iter()
        .find(|script| script.contains(DIALOG))
        .unwrap();
    assert!(dialog.contains(&selector), "{dialog}");
}

#[test]
fn pick_refuses_naming_the_label_when_no_option_has_it() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(DIALOG, no_dialog()).on(LOCATE, Value::Null);
    let mut console = console(&page);
    // Act
    let refused = console.pick(&APP_OPTION, ", com.example.app").unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "the Console page has no app option labelled \u{2026}\", com.example.app\""
    );
    assert!(page.clicks().is_empty());
}

#[test]
fn pick_refuses_without_a_click_when_an_unexpected_dialog_is_open() {
    // Arrange
    let page = ScriptedPage::new();
    page.on(DIALOG, json!({"state": "dialog"}))
        .on(LOCATE, found(0, 1.0, 2.0, Value::Null));
    let mut console = console(&page);
    // Act
    let refused = console.pick(&APP_OPTION, ", com.example.app").unwrap_err();
    // Assert
    assert_eq!(
        refused.cause(),
        "the Console showed a dialog droidless does not expect"
    );
    assert!(page.clicks().is_empty());
}
