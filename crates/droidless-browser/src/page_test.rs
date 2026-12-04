use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::Duration;

use droidless_core::{Secret, Sleeper, Stage, ThreadSleeper};
use droidless_testkit::ScriptedProcessRunner;
use serde_json::{Value, json};

use super::*;
use crate::launch::tests::{FakeBrowser, Time, launch_with};

/// The page of a browser launched against a thread that opens it, then plays `play`, and the
/// runner that started it. The thread gives back the fake browser with what `play` returns, so its
/// end of the pipe stays open until joined.
fn page_on<T: Send + 'static>(
    time: &Time,
    play: impl FnOnce(&mut FakeBrowser) -> T + Send + 'static,
) -> (
    BrowserPage,
    ScriptedProcessRunner,
    JoinHandle<(T, FakeBrowser)>,
) {
    let (browser, runner, played) = launch_with(ScriptedProcessRunner::new(), time, |mut fake| {
        fake.open_page();
        (play(&mut fake), fake)
    });
    (browser.unwrap().into_page().unwrap(), runner, played)
}

/// As `page_on`, without the runner.
fn page_with<T: Send + 'static>(
    time: &Time,
    play: impl FnOnce(&mut FakeBrowser) -> T + Send + 'static,
) -> (BrowserPage, JoinHandle<(T, FakeBrowser)>) {
    let (page, _runner, played) = page_on(time, play);
    (page, played)
}

#[test]
fn navigate_waits_for_load_when_the_event_comes_late() {
    // Arrange
    let time = Time::real();
    let (mut page, played) = page_with(&time, |fake| {
        let navigate = fake.reply("Page.navigate", json!({"frameId": "F1", "loaderId": "L2"}));
        ThreadSleeper.sleep(Duration::from_millis(100));
        fake.send(json!({"method": "Page.loadEventFired", "sessionId": "S1", "params": {"timestamp": 2.0}}));
        navigate
    });
    // Act
    let navigated = page.navigate("https://play.example/console");
    // Assert
    assert!(navigated.is_ok(), "{navigated:?}");
    let navigate = played.join().unwrap().0;
    assert_eq!(navigate["sessionId"], "S1");
    assert_eq!(
        navigate["params"],
        json!({"url": "https://play.example/console"})
    );
}

#[test]
fn navigate_refuses_when_no_load_comes_in_60_s() {
    // Arrange
    let time = Time::paced();
    let (mut page, played) = page_with(&time, |fake| {
        fake.reply("Page.navigate", json!({"frameId": "F1", "loaderId": "L2"}));
    });
    // Act
    let refused = page.navigate("https://play.example/console").unwrap_err();
    // Assert
    played.join().unwrap();
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "the browser sent no Page.loadEventFired in 60 s"
    );
}

#[test]
fn navigate_refuses_when_only_a_load_from_before_was_kept() {
    // Arrange
    let time = Time::paced();
    let (mut page, played) = page_with(&time, |fake| {
        // The last page's load comes in while a script runs, and is kept.
        let evaluate = fake.expect("Runtime.evaluate");
        fake.send(json!({"method": "Page.loadEventFired", "sessionId": "S1", "params": {"timestamp": 1.0}}));
        fake.answer(
            &evaluate,
            json!({"result": {"type": "boolean", "value": true}}),
        );
        fake.reply("Page.navigate", json!({"frameId": "F1", "loaderId": "L2"}));
    });
    page.evaluate("document.readyState === 'complete'").unwrap();
    // Act
    let refused = page.navigate("https://play.example/console").unwrap_err();
    // Assert
    played.join().unwrap();
    assert_eq!(
        refused.cause(),
        "the browser sent no Page.loadEventFired in 60 s"
    );
}

#[test]
fn navigate_refuses_with_the_reason_when_the_browser_cannot_open_the_address() {
    // Arrange
    let time = Time::real();
    let (mut page, played) = page_with(&time, |fake| {
        fake.reply(
            "Page.navigate",
            json!({"frameId": "F1", "errorText": "net::ERR_NAME_NOT_RESOLVED"}),
        );
    });
    // Act
    let refused = page.navigate("https://play.example/console").unwrap_err();
    // Assert
    played.join().unwrap();
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "the browser could not open https://play.example/console: net::ERR_NAME_NOT_RESOLVED"
    );
}

#[test]
fn evaluate_returns_the_value_when_the_script_settles() {
    // Arrange
    let time = Time::real();
    let (mut page, played) = page_with(&time, |fake| {
        fake.reply(
            "Runtime.evaluate",
            json!({"result": {"type": "number", "value": 3}}),
        )
    });
    // Act
    let value = page.evaluate("Promise.resolve(1 + 2)").unwrap();
    // Assert
    let evaluate = played.join().unwrap().0;
    assert_eq!(value, json!(3));
    assert_eq!(evaluate["sessionId"], "S1");
    assert_eq!(
        evaluate["params"],
        json!({"expression": "Promise.resolve(1 + 2)", "awaitPromise": true, "returnByValue": true})
    );
}

#[test]
fn evaluate_refuses_with_console_shape_when_the_script_throws() {
    // Arrange
    let time = Time::real();
    let (mut page, played) = page_with(&time, |fake| {
        fake.reply(
            "Runtime.evaluate",
            json!({
                "result": {"type": "object", "subtype": "error"},
                "exceptionDetails": {
                    "text": "Uncaught",
                    "exception": {"description": "TypeError: x is null\n    at <anonymous>:1:3"}
                }
            }),
        );
    });
    // Act
    let refused = page.evaluate("x.click()").unwrap_err();
    // Assert
    played.join().unwrap();
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "a script in the page failed: TypeError: x is null at <anonymous>:1:3"
    );
}

#[test]
fn url_returns_the_address_when_the_page_is_open() {
    // Arrange
    let time = Time::real();
    let (mut page, played) = page_with(&time, |fake| {
        fake.reply(
            "Runtime.evaluate",
            json!({"result": {"type": "string", "value": "https://play.example/console/u/0"}}),
        )
    });
    // Act
    let url = page.url().unwrap();
    // Assert
    let evaluate = played.join().unwrap().0;
    assert_eq!(url, "https://play.example/console/u/0");
    assert_eq!(evaluate["params"]["expression"], "location.href");
}

#[test]
fn click_at_sends_move_press_release_when_clicking() {
    // Arrange
    let time = Time::real();
    let (mut page, played) = page_with(&time, |fake| {
        (0..3)
            .map(|_| fake.reply("Input.dispatchMouseEvent", json!({})))
            .collect::<Vec<_>>()
    });
    // Act
    page.click_at(120.5, 48.0).unwrap();
    // Assert
    let sent = played.join().unwrap().0;
    let params: Vec<&Value> = sent.iter().map(|command| &command["params"]).collect();
    assert_eq!(
        params,
        [
            &json!({"type": "mouseMoved", "x": 120.5, "y": 48.0}),
            &json!({"type": "mousePressed", "x": 120.5, "y": 48.0, "button": "left", "clickCount": 1}),
            &json!({"type": "mouseReleased", "x": 120.5, "y": 48.0, "button": "left", "clickCount": 1}),
        ]
    );
    assert!(sent.iter().all(|command| command["sessionId"] == "S1"));
}

#[test]
fn press_enter_sends_key_down_and_up_when_pressing() {
    // Arrange
    let time = Time::real();
    let (mut page, played) = page_with(&time, |fake| {
        (0..2)
            .map(|_| fake.reply("Input.dispatchKeyEvent", json!({})))
            .collect::<Vec<_>>()
    });
    // Act
    page.press_enter().unwrap();
    // Assert
    let sent = played.join().unwrap().0;
    let params: Vec<&Value> = sent.iter().map(|command| &command["params"]).collect();
    assert_eq!(
        params,
        [
            &json!({"type": "keyDown", "key": "Enter", "code": "Enter", "windowsVirtualKeyCode": 13, "nativeVirtualKeyCode": 13, "text": "\r"}),
            &json!({"type": "keyUp", "key": "Enter", "code": "Enter", "windowsVirtualKeyCode": 13, "nativeVirtualKeyCode": 13}),
        ]
    );
    assert!(sent.iter().all(|command| command["sessionId"] == "S1"));
}

#[test]
fn wait_until_returns_when_the_script_turns_true() {
    // Arrange
    let time = Time::paced();
    let (mut page, played) = page_with(&time, |fake| {
        [false, false, true].map(|done| {
            fake.reply(
                "Runtime.evaluate",
                json!({"result": {"type": "boolean", "value": done}}),
            )
        })
    });
    // Act
    let waited = page.wait_until(
        "the saved banner",
        "!!document.querySelector('.saved')",
        Duration::from_secs(10),
    );
    // Assert
    assert!(waited.is_ok(), "{waited:?}");
    let scripts = played.join().unwrap().0;
    assert!(
        scripts
            .iter()
            .all(|command| command["params"]["expression"] == "!!document.querySelector('.saved')")
    );
}

#[test]
fn wait_until_times_out_with_what_it_waited_for_when_never_true() {
    // Arrange
    let time = Time::paced();
    let (mut page, played) = page_with(&time, |fake| {
        fake.answer_all(&json!({"result": {"type": "boolean", "value": false}}))
    });
    // Act
    let refused = page
        .wait_until(
            "the saved banner",
            "!!document.querySelector('.saved')",
            Duration::from_secs(10),
        )
        .unwrap_err();
    drop(page);
    // Assert
    let scripts = played.join().unwrap().0;
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "the Console did not show the saved banner in 10 s"
    );
    assert!(scripts.len() >= 2, "{}", scripts.len());
    assert!(time.passed() >= Duration::from_secs(10));
}

#[test]
fn allow_downloads_sends_allow_with_events_when_given_a_directory() {
    // Arrange
    let time = Time::real();
    let (mut page, played) = page_with(&time, |fake| {
        fake.reply("Browser.setDownloadBehavior", json!({}))
    });
    // Act
    page.allow_downloads(Path::new("/tmp/droidless/download"))
        .unwrap();
    // Assert
    let behaviour = played.join().unwrap().0;
    assert_eq!(behaviour.get("sessionId"), None);
    assert_eq!(
        behaviour["params"],
        json!({"behavior": "allow", "downloadPath": "/tmp/droidless/download", "eventsEnabled": true})
    );
}

/// Sends a download's start and its progress, by state.
fn download(fake: &mut FakeBrowser, states: &[&str], file_path: Option<&str>) {
    fake.send(json!({"method": "Browser.downloadWillBegin", "params": {
        "frameId": "F1", "guid": "G1", "url": "https://play.example/report", "suggestedFilename": "report.csv"
    }}));
    for state in states {
        let mut params =
            json!({"guid": "G1", "totalBytes": 10, "receivedBytes": 10, "state": state});
        if let Some(file_path) = file_path {
            params["filePath"] = json!(file_path);
        }
        fake.send(json!({"method": "Browser.downloadProgress", "params": params}));
    }
}

#[test]
fn wait_download_returns_the_file_in_the_directory_when_the_download_completes() {
    // Arrange
    let time = Time::real();
    let (mut page, played) = page_with(&time, |fake| {
        fake.reply("Browser.setDownloadBehavior", json!({}));
        download(fake, &["inProgress", "completed"], None);
    });
    page.allow_downloads(Path::new("/tmp/droidless/download"))
        .unwrap();
    // Act
    let file = page.wait_download(Duration::from_secs(60)).unwrap();
    // Assert
    played.join().unwrap();
    assert_eq!(file, PathBuf::from("/tmp/droidless/download/report.csv"));
}

#[test]
fn wait_download_returns_the_browser_s_path_when_it_names_one() {
    // Arrange
    let time = Time::real();
    let (mut page, played) = page_with(&time, |fake| {
        fake.reply("Browser.setDownloadBehavior", json!({}));
        download(
            fake,
            &["completed"],
            Some("/tmp/droidless/download/report (1).csv"),
        );
    });
    page.allow_downloads(Path::new("/tmp/droidless/download"))
        .unwrap();
    // Act
    let file = page.wait_download(Duration::from_secs(60)).unwrap();
    // Assert
    played.join().unwrap();
    assert_eq!(
        file,
        PathBuf::from("/tmp/droidless/download/report (1).csv")
    );
}

#[test]
fn wait_download_refuses_when_the_download_is_canceled() {
    // Arrange
    let time = Time::real();
    let (mut page, played) = page_with(&time, |fake| {
        fake.reply("Browser.setDownloadBehavior", json!({}));
        download(fake, &["inProgress", "canceled"], None);
    });
    page.allow_downloads(Path::new("/tmp/droidless/download"))
        .unwrap();
    // Act
    let refused = page.wait_download(Duration::from_secs(60)).unwrap_err();
    // Assert
    played.join().unwrap();
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(refused.cause(), "the browser canceled the download");
}

#[test]
fn wait_download_refuses_when_no_download_finishes_in_time() {
    // Arrange
    let time = Time::paced();
    let (mut page, played) = page_with(&time, |fake| {
        fake.reply("Browser.setDownloadBehavior", json!({}));
        download(fake, &["inProgress"], None);
    });
    page.allow_downloads(Path::new("/tmp/droidless/download"))
        .unwrap();
    // Act
    let refused = page.wait_download(Duration::from_secs(30)).unwrap_err();
    // Assert
    played.join().unwrap();
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(refused.cause(), "the download did not finish in 30 s");
}

#[test]
fn wait_download_refuses_when_downloads_were_not_allowed() {
    // Arrange
    let time = Time::real();
    let (mut page, played) = page_with(&time, |_| ());
    // Act
    let refused = page.wait_download(Duration::from_secs(30)).unwrap_err();
    // Assert
    played.join().unwrap();
    assert_eq!(refused.stage(), Stage::Run);
}

#[test]
fn call_with_secret_sends_the_value_only_in_the_frame_when_filling() {
    // Arrange
    let time = Time::real();
    let (mut page, played) = page_with(&time, |fake| {
        let document = fake.reply(
            "Runtime.evaluate",
            json!({"result": {"type": "object", "objectId": "O1"}}),
        );
        let call = fake.reply(
            "Runtime.callFunctionOn",
            json!({"result": {"type": "boolean", "value": true}}),
        );
        (document, call)
    });
    let secret = Secret::from("hunter\"2".to_owned());
    // Act
    let value = page
        .call_with_secret(
            "function (value) { this.body.dataset.v = value; return true; }",
            &secret,
        )
        .unwrap();
    // Assert
    let (document, call) = played.join().unwrap().0;
    assert_eq!(value, json!(true));
    assert_eq!(document["sessionId"], "S1");
    assert_eq!(document["params"], json!({"expression": "document"}));
    assert_eq!(call["sessionId"], "S1");
    assert_eq!(
        call["params"],
        json!({
            "functionDeclaration": "function (value) { this.body.dataset.v = value; return true; }",
            "objectId": "O1",
            "arguments": [{"value": "hunter\"2"}],
            "awaitPromise": true,
            "returnByValue": true
        })
    );
}

#[test]
fn navigate_returns_without_a_load_when_the_navigation_stays_in_the_document() {
    // Arrange
    let time = Time::paced();
    let (mut page, played) = page_with(&time, |fake| {
        fake.reply("Page.navigate", json!({"frameId": "F1"}));
    });
    // Act
    let navigated = page.navigate("https://play.example/console#reviews");
    // Assert
    played.join().unwrap();
    assert!(navigated.is_ok(), "{navigated:?}");
}

#[test]
fn wait_until_waits_past_a_refused_evaluate_when_the_page_is_navigating() {
    // Arrange
    let time = Time::paced();
    let (mut page, played) = page_with(&time, |fake| {
        let refused = fake.expect("Runtime.evaluate");
        fake.send(json!({"id": refused["id"], "error": {"code": -32000, "message": "Execution context was destroyed."}}));
        fake.reply(
            "Runtime.evaluate",
            json!({"result": {"type": "boolean", "value": true}}),
        );
    });
    // Act
    let waited = page.wait_until(
        "the saved banner",
        "!!document.querySelector('.saved')",
        Duration::from_secs(10),
    );
    // Assert
    assert!(waited.is_ok(), "{waited:?}");
    drop(page);
    played.join().unwrap();
}

#[test]
fn wait_until_times_out_with_what_it_waited_for_when_every_evaluate_is_refused() {
    // Arrange
    let time = Time::paced();
    let (mut page, played) = page_with(&time, |fake| {
        let mut refused = 0;
        while let Some(command) = fake.next() {
            fake.send(json!({"id": command["id"], "error": {"code": -32000, "message": "Execution context was destroyed."}}));
            refused += 1;
        }
        refused
    });
    // Act
    let refused = page
        .wait_until(
            "the saved banner",
            "!!document.querySelector('.saved')",
            Duration::from_secs(10),
        )
        .unwrap_err();
    drop(page);
    // Assert
    let evaluations = played.join().unwrap().0;
    assert_eq!(
        refused.cause(),
        "the Console did not show the saved banner in 10 s"
    );
    assert!(evaluations >= 2, "{evaluations}");
}

#[test]
fn wait_until_refuses_at_once_when_the_script_throws() {
    // Arrange
    let time = Time::paced();
    let (mut page, played) = page_with(&time, |fake| {
        fake.reply(
            "Runtime.evaluate",
            json!({
                "result": {"type": "object", "subtype": "error"},
                "exceptionDetails": {"text": "Uncaught", "exception": {"description": "ReferenceError: saved is not defined"}}
            }),
        );
        // Any second evaluation is answered, so only the code under test can end the wait.
        fake.answer_all(&json!({"result": {"type": "boolean", "value": true}}))
            .len()
    });
    // Act
    let refused = page
        .wait_until("the saved banner", "saved", Duration::from_secs(10))
        .unwrap_err();
    drop(page);
    // Assert
    let later = played.join().unwrap().0;
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "a script in the page failed: ReferenceError: saved is not defined"
    );
    assert_eq!(later, 0);
}

#[test]
fn call_with_secret_keeps_the_value_out_of_the_error_when_the_function_throws() {
    // Arrange
    let time = Time::real();
    let (mut page, played) = page_with(&time, |fake| {
        fake.reply(
            "Runtime.evaluate",
            json!({"result": {"type": "object", "objectId": "O1"}}),
        );
        fake.reply(
            "Runtime.callFunctionOn",
            json!({
                "result": {"type": "object", "subtype": "error"},
                "exceptionDetails": {
                    "text": "Uncaught",
                    "exception": {"description": "SyntaxError: Unexpected token 'h', \"hunter2\" is not valid JSON"}
                }
            }),
        );
    });
    let secret = Secret::from("hunter2".to_owned());
    // Act
    let refused = page
        .call_with_secret("function (value) { JSON.parse(value); }", &secret)
        .unwrap_err();
    // Assert
    played.join().unwrap();
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(refused.cause(), "the page's fill function failed");
    assert!(!refused.to_string().contains("hunter2"), "{refused}");
}

#[test]
fn close_closes_the_browser_when_the_page_is_boxed_as_a_page() {
    // Arrange
    let time = Time::paced();
    let (page, runner, played) = page_on(&time, |fake| fake.next());
    let page: Box<dyn Page> = Box::new(page);
    // Act
    let closed = page.close();
    // Assert
    let close = played.join().unwrap().0;
    assert!(closed.is_ok(), "{closed:?}");
    assert_eq!(close.unwrap()["method"], "Browser.close");
    assert_eq!(runner.killed(), 1);
}

#[test]
fn drop_kills_the_browser_when_the_boxed_page_was_not_closed() {
    // Arrange
    let time = Time::real();
    let (page, runner, played) = page_on(&time, |_| ());
    let page: Box<dyn Page> = Box::new(page);
    // Act
    drop(page);
    // Assert
    played.join().unwrap();
    assert_eq!(runner.killed(), 1);
}

#[test]
fn browser_page_can_be_held_by_a_session_when_it_moves_across_threads() {
    // Arrange
    fn held<T: Page + Send + 'static>(_: &T) {}
    let time = Time::real();
    let (page, played) = page_with(&time, |_| ());
    // Act
    held(&page);
    let moved = std::thread::spawn(move || drop(page)).join();
    // Assert
    played.join().unwrap();
    assert!(moved.is_ok());
}

/// What a holder generic over its page does with it: `PageConsole<P: Page>` holds a `Box<dyn Page>`.
fn drive_then_close<P: Page>(mut page: P) -> (String, Value) {
    page.navigate("https://example.test/next").unwrap();
    let url = page.url().unwrap();
    let title = page.evaluate("document.title").unwrap();
    Box::new(page).close().unwrap();
    (url, title)
}

#[test]
fn boxed_page_drives_and_closes_the_page_inside_when_given_a_box() {
    // Arrange
    let page = crate::ScriptedPage::new();
    page.at("https://example.test/").on("title", json!("t"));
    let boxed: Box<dyn Page> = Box::new(page.clone());
    // Act
    let (url, title) = drive_then_close(boxed);
    // Assert
    assert_eq!(url, "https://example.test/");
    assert_eq!(title, json!("t"));
    assert_eq!(page.navigations(), ["https://example.test/next"]);
    assert!(page.closed());
}
