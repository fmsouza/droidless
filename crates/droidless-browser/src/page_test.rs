use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::Duration;

use droidless_core::{Secret, Sleeper, Stage, ThreadSleeper};
use droidless_testkit::ScriptedProcessRunner;
use serde_json::{Value, json};

use super::*;
use crate::Browser;
use crate::launch::tests::{FakeBrowser, Time, launch_with};

/// A browser launched against a thread that opens its page, then plays `play`. The thread gives
/// back the fake browser with what `play` returns, so its end of the pipe stays open until joined.
fn browser_with<T: Send + 'static>(
    time: &Time,
    play: impl FnOnce(&mut FakeBrowser) -> T + Send + 'static,
) -> (Browser, JoinHandle<(T, FakeBrowser)>) {
    let (browser, _runner, played) = launch_with(ScriptedProcessRunner::new(), time, |mut fake| {
        fake.open_page();
        (play(&mut fake), fake)
    });
    (browser.unwrap(), played)
}

#[test]
fn navigate_waits_for_load_when_the_event_comes_late() {
    // Arrange
    let time = Time::real();
    let (mut browser, played) = browser_with(&time, |fake| {
        let navigate = fake.reply("Page.navigate", json!({"frameId": "F1"}));
        ThreadSleeper.sleep(Duration::from_millis(100));
        fake.send(json!({"method": "Page.loadEventFired", "sessionId": "S1", "params": {"timestamp": 2.0}}));
        navigate
    });
    let mut page = browser.page().unwrap();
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
    let (mut browser, played) = browser_with(&time, |fake| {
        fake.reply("Page.navigate", json!({"frameId": "F1"}));
    });
    let mut page = browser.page().unwrap();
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
    let (mut browser, played) = browser_with(&time, |fake| {
        // The last page's load comes in while a script runs, and is kept.
        let evaluate = fake.expect("Runtime.evaluate");
        fake.send(json!({"method": "Page.loadEventFired", "sessionId": "S1", "params": {"timestamp": 1.0}}));
        fake.answer(
            &evaluate,
            json!({"result": {"type": "boolean", "value": true}}),
        );
        fake.reply("Page.navigate", json!({"frameId": "F1"}));
    });
    let mut page = browser.page().unwrap();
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
    let (mut browser, played) = browser_with(&time, |fake| {
        fake.reply(
            "Page.navigate",
            json!({"frameId": "F1", "errorText": "net::ERR_NAME_NOT_RESOLVED"}),
        );
    });
    let mut page = browser.page().unwrap();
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
    let (mut browser, played) = browser_with(&time, |fake| {
        fake.reply(
            "Runtime.evaluate",
            json!({"result": {"type": "number", "value": 3}}),
        )
    });
    let mut page = browser.page().unwrap();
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
    let (mut browser, played) = browser_with(&time, |fake| {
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
    let mut page = browser.page().unwrap();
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
    let (mut browser, played) = browser_with(&time, |fake| {
        fake.reply(
            "Runtime.evaluate",
            json!({"result": {"type": "string", "value": "https://play.example/console/u/0"}}),
        )
    });
    let mut page = browser.page().unwrap();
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
    let (mut browser, played) = browser_with(&time, |fake| {
        (0..3)
            .map(|_| fake.reply("Input.dispatchMouseEvent", json!({})))
            .collect::<Vec<_>>()
    });
    let mut page = browser.page().unwrap();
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
fn wait_until_returns_when_the_script_turns_true() {
    // Arrange
    let time = Time::paced();
    let (mut browser, played) = browser_with(&time, |fake| {
        [false, false, true].map(|done| {
            fake.reply(
                "Runtime.evaluate",
                json!({"result": {"type": "boolean", "value": done}}),
            )
        })
    });
    let mut page = browser.page().unwrap();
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
    let (mut browser, played) = browser_with(&time, |fake| {
        fake.answer_all(&json!({"result": {"type": "boolean", "value": false}}))
    });
    let mut page = browser.page().unwrap();
    // Act
    let refused = page
        .wait_until(
            "the saved banner",
            "!!document.querySelector('.saved')",
            Duration::from_secs(10),
        )
        .unwrap_err();
    drop(page);
    drop(browser);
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
    let (mut browser, played) = browser_with(&time, |fake| {
        fake.reply("Browser.setDownloadBehavior", json!({}))
    });
    let mut page = browser.page().unwrap();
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
    let (mut browser, played) = browser_with(&time, |fake| {
        fake.reply("Browser.setDownloadBehavior", json!({}));
        download(fake, &["inProgress", "completed"], None);
    });
    let mut page = browser.page().unwrap();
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
    let (mut browser, played) = browser_with(&time, |fake| {
        fake.reply("Browser.setDownloadBehavior", json!({}));
        download(
            fake,
            &["completed"],
            Some("/tmp/droidless/download/report (1).csv"),
        );
    });
    let mut page = browser.page().unwrap();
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
    let (mut browser, played) = browser_with(&time, |fake| {
        fake.reply("Browser.setDownloadBehavior", json!({}));
        download(fake, &["inProgress", "canceled"], None);
    });
    let mut page = browser.page().unwrap();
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
    let (mut browser, played) = browser_with(&time, |fake| {
        fake.reply("Browser.setDownloadBehavior", json!({}));
        download(fake, &["inProgress"], None);
    });
    let mut page = browser.page().unwrap();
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
    let (mut browser, played) = browser_with(&time, |_| ());
    let mut page = browser.page().unwrap();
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
    let (mut browser, played) = browser_with(&time, |fake| {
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
    let mut page = browser.page().unwrap();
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
