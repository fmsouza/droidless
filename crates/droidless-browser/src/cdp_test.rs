use std::io::{PipeReader, PipeWriter, Read, Write};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime};

use droidless_core::{Clock, DevtoolsPipe, Secret, Sleeper, Stage, SystemClock, ThreadSleeper};
use droidless_testkit::{AdvancingSleeper, FakeClock};
use serde_json::{Value, json};

use super::*;
use crate::launch::tests::PacedSleeper;

/// The browser's ends of the two pipes: it reads commands and writes answers and events.
struct Browser {
    commands: PipeReader,
    answers: PipeWriter,
}

impl Browser {
    /// One frame's bytes, without its NUL.
    fn read_raw(&mut self) -> Vec<u8> {
        let mut frame = Vec::new();
        let mut byte = [0u8; 1];
        loop {
            self.commands.read_exact(&mut byte).unwrap();
            if byte[0] == 0 {
                return frame;
            }
            frame.push(byte[0]);
        }
    }

    fn read(&mut self) -> Value {
        serde_json::from_slice(&self.read_raw()).unwrap()
    }

    fn send(&mut self, message: Value) {
        let mut bytes = serde_json::to_vec(&message).unwrap();
        bytes.push(0);
        self.answers.write_all(&bytes).unwrap();
    }
}

fn connect(clock: Arc<dyn Clock>, sleeper: Arc<dyn Sleeper>) -> (Cdp, Browser) {
    let (commands, to_child) = std::io::pipe().unwrap();
    let (from_child, answers) = std::io::pipe().unwrap();
    let pipe = DevtoolsPipe {
        to_child: Box::new(to_child),
        from_child: Box::new(from_child),
    };
    (
        Cdp::new(pipe, clock, sleeper, None),
        Browser { commands, answers },
    )
}

fn connect_real() -> (Cdp, Browser) {
    connect(Arc::new(SystemClock), Arc::new(ThreadSleeper))
}

#[test]
fn call_returns_the_result_when_the_answer_has_the_same_id() {
    // Arrange
    let (mut cdp, mut browser) = connect_real();
    let played = thread::spawn(move || {
        let first = browser.read();
        browser.send(json!({"id": 99, "result": {"frameId": "stale"}}));
        browser.send(json!({"id": first["id"], "result": {"frameId": "F1"}}));
        let second = browser.read();
        browser.send(json!({"id": second["id"], "result": {}}));
        (first, second)
    });

    // Act
    let answer = cdp
        .call(
            None,
            "Page.navigate",
            json!({"url": "https://example.com/"}),
        )
        .unwrap();
    let next = cdp.call(None, "Page.enable", json!({})).unwrap();

    // Assert
    let (first, second) = played.join().unwrap();
    assert_eq!(answer, json!({"frameId": "F1"}));
    assert_eq!(next, json!({}));
    assert_eq!(
        first,
        json!({"id": 1, "method": "Page.navigate", "params": {"url": "https://example.com/"}})
    );
    assert_eq!(
        second,
        json!({"id": 2, "method": "Page.enable", "params": {}})
    );
}

#[test]
fn call_keeps_events_when_they_arrive_before_the_answer() {
    // Arrange
    let (mut cdp, mut browser) = connect_real();
    let played = thread::spawn(move || {
        let command = browser.read();
        browser.send(json!({"method": "Page.loadEventFired", "params": {"timestamp": 1.5}}));
        browser.send(json!({"method": "Page.frameNavigated", "params": {"frame": {"id": "F1"}}}));
        browser.send(json!({"method": "Page.loadEventFired", "params": {"timestamp": 2.5}}));
        browser.send(json!({"id": command["id"], "result": {}}));
    });

    // Act
    cdp.call(None, "Page.reload", json!({})).unwrap();
    let loads = cdp.events("Page.loadEventFired");
    let loads_again = cdp.events("Page.loadEventFired");
    let navigations = cdp.events("Page.frameNavigated");

    // Assert
    played.join().unwrap();
    assert_eq!(
        loads,
        vec![json!({"timestamp": 1.5}), json!({"timestamp": 2.5})]
    );
    assert!(loads_again.is_empty());
    assert_eq!(navigations, vec![json!({"frame": {"id": "F1"}})]);
}

#[test]
fn call_sends_session_id_when_a_session_is_given() {
    // Arrange
    let (mut cdp, mut browser) = connect_real();
    let played = thread::spawn(move || {
        let command = browser.read();
        browser.send(json!({"id": command["id"], "sessionId": "S1", "result": {}}));
        command
    });

    // Act
    cdp.call(Some("S1"), "Runtime.enable", json!({})).unwrap();

    // Assert
    let command = played.join().unwrap();
    assert_eq!(
        command,
        json!({"id": 1, "sessionId": "S1", "method": "Runtime.enable", "params": {}})
    );
}

#[test]
fn call_refuses_with_the_method_when_the_browser_answers_an_error() {
    // Arrange
    let (mut cdp, mut browser) = connect_real();
    thread::spawn(move || {
        let command = browser.read();
        browser.send(json!({
            "id": command["id"],
            "error": {"code": -32601, "message": "'Page.fly' wasn't found"}
        }));
    });

    // Act
    let refused = cdp.call(None, "Page.fly", json!({})).unwrap_err();

    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "the browser refused Page.fly: 'Page.fly' wasn't found"
    );
}

#[test]
fn call_reports_a_closed_browser_when_the_pipe_ends() {
    // Arrange
    let (mut cdp, mut browser) = connect_real();
    thread::spawn(move || {
        browser.read();
        // The browser exits: both of its ends close.
    });

    // Act
    let refused = cdp.call(None, "Page.enable", json!({})).unwrap_err();

    // Assert
    assert_eq!(refused.stage(), Stage::WebSession);
    assert_eq!(refused.cause(), "the browser closed");
}

#[test]
fn wait_event_returns_the_event_when_it_comes_while_waiting() {
    // Arrange
    let (mut cdp, mut browser) = connect_real();
    let played = thread::spawn(move || {
        browser.send(json!({"method": "Page.frameNavigated", "params": {"frame": {"id": "F1"}}}));
        browser.send(json!({"method": "Page.loadEventFired", "params": {"timestamp": 3.0}}));
        browser
    });

    // Act
    let load = cdp
        .wait_event("Page.loadEventFired", Duration::from_secs(60))
        .unwrap();

    // Assert
    let _browser = played.join().unwrap();
    assert_eq!(load, json!({"timestamp": 3.0}));
    assert_eq!(
        cdp.events("Page.frameNavigated"),
        vec![json!({"frame": {"id": "F1"}})]
    );
}

#[test]
fn wait_event_refuses_when_no_event_comes_in_time() {
    // Arrange
    let clock = Arc::new(FakeClock::at(SystemTime::UNIX_EPOCH));
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    let (mut cdp, _browser) = connect(clock.clone(), sleeper.clone());

    // Act
    let refused = cdp
        .wait_event("Page.loadEventFired", Duration::from_secs(60))
        .unwrap_err();

    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "the browser sent no Page.loadEventFired in 60 s"
    );
    assert_eq!(clock.monotonic(), Duration::from_secs(60));
    let slept = sleeper.slept();
    assert_eq!(slept.len(), 1200);
    assert!(slept.iter().all(|step| *step == Duration::from_millis(50)));
}

#[test]
fn call_refuses_when_no_answer_comes_in_time() {
    // Arrange
    let clock = Arc::new(FakeClock::at(SystemTime::UNIX_EPOCH));
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    let (mut cdp, _browser) = connect(clock.clone(), sleeper.clone());

    // Act
    let refused = cdp
        .call(
            None,
            "Runtime.evaluate",
            json!({"expression": "new Promise(() => {})", "awaitPromise": true}),
        )
        .unwrap_err();

    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "the browser did not answer Runtime.evaluate in 60 s"
    );
    assert_eq!(
        refused.fix(),
        Some(
            "the page may be stuck; run the command again, and droidless live-check --web if it keeps happening"
        )
    );
    assert_eq!(clock.monotonic(), Duration::from_secs(60));
    let slept = sleeper.slept();
    assert_eq!(slept.len(), 1200);
    assert!(slept.iter().all(|step| *step == Duration::from_millis(50)));
}

#[test]
fn call_secret_sends_the_value_only_in_the_frame_when_filling() {
    // Arrange
    let value = "pa\"ss\\wo\u{0}rd\n\u{1}é";
    let secret = Secret::new(value.as_bytes().to_vec());
    let (mut cdp, mut browser) = connect_real();
    let played = thread::spawn(move || {
        let command = browser.read();
        browser.send(json!({"id": command["id"], "result": {"result": {"type": "undefined"}}}));
        command
    });
    let params = json!({
        "functionDeclaration": "function (v) { this.value = v; }",
        "objectId": "O1",
        "arguments": [{"value": null}]
    });

    // Act
    let answer = cdp
        .call_secret(
            Some("S1"),
            "Runtime.callFunctionOn",
            params.clone(),
            "/arguments/0/value",
            &secret,
        )
        .unwrap();

    // Assert
    let command = played.join().unwrap();
    assert_eq!(
        command,
        json!({
            "id": 1,
            "sessionId": "S1",
            "method": "Runtime.callFunctionOn",
            "params": {
                "functionDeclaration": "function (v) { this.value = v; }",
                "objectId": "O1",
                "arguments": [{"value": value}]
            }
        })
    );
    assert_eq!(answer, json!({"result": {"type": "undefined"}}));
    assert_eq!(params["arguments"][0]["value"], Value::Null);
}

#[test]
fn call_secret_refuses_when_the_slot_is_missing() {
    // Arrange
    let secret = Secret::new(b"hunter2".to_vec());
    let (mut cdp, _browser) = connect_real();

    // Act
    let refused = cdp
        .call_secret(
            None,
            "Runtime.callFunctionOn",
            json!({"arguments": []}),
            "/arguments/0/value",
            &secret,
        )
        .unwrap_err();

    // Assert
    assert_eq!(refused.stage(), Stage::Run);
    assert_eq!(
        refused.cause(),
        "Runtime.callFunctionOn has no /arguments/0/value to put a secret in"
    );
}

#[test]
fn call_secret_refuses_when_the_secret_is_not_text() {
    // Arrange
    let secret = Secret::new(vec![0x66, 0xff, 0x6f]);
    let (mut cdp, _browser) = connect_real();

    // Act
    let refused = cdp
        .call_secret(
            None,
            "Runtime.callFunctionOn",
            json!({"arguments": [{"value": null}]}),
            "/arguments/0/value",
            &secret,
        )
        .unwrap_err();

    // Assert
    assert_eq!(refused.stage(), Stage::Input);
    assert_eq!(
        refused.cause(),
        "the secret for Runtime.callFunctionOn is not UTF-8 text"
    );
}

#[test]
fn send_only_writes_the_command_and_returns_when_no_answer_comes() {
    // Arrange
    let clock = Arc::new(FakeClock::at(SystemTime::UNIX_EPOCH));
    let sleeper = Arc::new(AdvancingSleeper::new(Arc::clone(&clock)));
    let (mut cdp, mut browser) = connect(clock.clone(), sleeper.clone());

    // Act
    cdp.send_only(None, "Browser.close", json!({})).unwrap();

    // Assert
    assert_eq!(
        browser.read(),
        json!({"id": 1, "method": "Browser.close", "params": {}})
    );
    assert!(sleeper.slept().is_empty());
}

#[test]
fn call_or_refusal_gives_the_refusal_message_when_the_browser_answers_an_error() {
    // Arrange
    let (mut cdp, mut browser) = connect_real();
    let played = thread::spawn(move || {
        let command = browser.read();
        browser.send(json!({"id": command["id"], "error": {"code": -32000, "message": "Execution context was destroyed."}}));
        browser
    });

    // Act
    let answer = cdp
        .call_or_refusal(Some("S1"), "Runtime.evaluate", json!({"expression": "1"}))
        .unwrap();

    // Assert
    let _browser = played.join().unwrap();
    assert_eq!(answer, Err("Execution context was destroyed.".to_owned()));
}

/// A sink that records every trace line a test's `Cdp` writes.
#[derive(Debug)]
struct Recording {
    lines: std::sync::Mutex<Vec<String>>,
}

impl TraceSink for Recording {
    fn line(&self, text: &str) {
        self.lines.lock().unwrap().push(text.to_owned());
    }
}

/// Connects a `Cdp` with a trace sink given.
fn connect_with_sink(
    clock: Arc<dyn Clock>,
    sleeper: Arc<dyn Sleeper>,
    sink: Arc<dyn TraceSink>,
) -> (Cdp, Browser) {
    let (commands, to_child) = std::io::pipe().unwrap();
    let (from_child, answers) = std::io::pipe().unwrap();
    let pipe = DevtoolsPipe {
        to_child: Box::new(to_child),
        from_child: Box::new(from_child),
    };
    (
        Cdp::new(pipe, clock, sleeper, Some(sink)),
        Browser { commands, answers },
    )
}

#[test]
fn call_traces_the_command_and_answer_when_a_sink_is_given() {
    // Arrange
    let clock = Arc::new(FakeClock::at(SystemTime::UNIX_EPOCH));
    // Paced: a sleeper that only moves the fake clock lets the 60 s wait run out before the
    // thread playing the browser answers.
    let sleeper = Arc::new(PacedSleeper(AdvancingSleeper::new(Arc::clone(&clock))));
    let sink = Arc::new(Recording {
        lines: std::sync::Mutex::new(Vec::new()),
    });
    let (mut cdp, mut browser) = connect_with_sink(clock.clone(), sleeper.clone(), sink.clone());
    let played = thread::spawn(move || {
        let command = browser.read();
        browser.send(json!({"id": command["id"], "result": {"type": "string"}}));
        command
    });

    // Act
    cdp.call(None, "Runtime.evaluate", json!({"expression": "1"}))
        .unwrap();

    // Assert
    let command = played.join().unwrap();
    let lines = sink.lines.lock().unwrap();
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("> Runtime.evaluate"))
    );
    assert!(lines.iter().any(|line| line.starts_with("<")));
    assert_eq!(command["method"], json!("Runtime.evaluate"));
}

#[test]
fn traces_the_pointer_when_the_secret_is_spliced() {
    // Arrange
    let secret = Secret::new(b"hunter2".to_vec());
    let clock = Arc::new(FakeClock::at(SystemTime::UNIX_EPOCH));
    // Paced: a sleeper that only moves the fake clock lets the 60 s wait run out before the
    // thread playing the browser answers.
    let sleeper = Arc::new(PacedSleeper(AdvancingSleeper::new(Arc::clone(&clock))));
    let sink = Arc::new(Recording {
        lines: std::sync::Mutex::new(Vec::new()),
    });
    let (mut cdp, mut browser) = connect_with_sink(clock.clone(), sleeper.clone(), sink.clone());
    let played = thread::spawn(move || {
        let command = browser.read();
        browser.send(json!({"id": command["id"], "result": {"type": "undefined"}}));
        command
    });

    // Act
    cdp.call_secret(
        Some("S1"),
        "Runtime.callFunctionOn",
        json!({"arguments": [{"value": null}]}),
        "/arguments/0/value",
        &secret,
    )
    .unwrap();

    // Assert
    let _command = played.join().unwrap();
    let lines = sink.lines.lock().unwrap();
    assert!(lines.iter().any(|line| line.contains("/arguments/0/value")));
    assert!(!lines.iter().any(|line| line.contains("hunter2")));
}

#[test]
fn measures_the_time_when_the_clock_seam_runs() {
    // Arrange
    let clock = Arc::new(FakeClock::at(SystemTime::UNIX_EPOCH));
    // Paced: a sleeper that only moves the fake clock lets the 60 s wait run out before the
    // thread playing the browser answers.
    let sleeper = Arc::new(PacedSleeper(AdvancingSleeper::new(Arc::clone(&clock))));
    let sink = Arc::new(Recording {
        lines: std::sync::Mutex::new(Vec::new()),
    });
    let (mut cdp, mut browser) = connect_with_sink(clock.clone(), sleeper.clone(), sink.clone());
    thread::spawn(move || {
        let command = browser.read();
        browser.send(json!({"id": command["id"], "result": {}}));
    });

    // Act
    cdp.call(None, "Page.enable", json!({})).unwrap();

    // Assert
    let lines = sink.lines.lock().unwrap();
    assert!(lines.iter().any(|line| line.contains("ms")));
}

#[test]
fn call_traces_nothing_when_the_sink_is_absent() {
    // Arrange
    let (mut cdp, mut browser) = connect_real();
    thread::spawn(move || {
        let command = browser.read();
        browser.send(json!({"id": command["id"], "result": {}}));
    });

    // Act
    let answer = cdp.call(None, "Page.enable", json!({})).unwrap();

    // Assert
    assert_eq!(answer, json!({}));
}

#[test]
fn hides_the_values_when_field_names_are_secret() {
    // Arrange
    let clock = Arc::new(FakeClock::at(SystemTime::UNIX_EPOCH));
    // Paced: a sleeper that only moves the fake clock lets the 60 s wait run out before the
    // thread playing the browser answers.
    let sleeper = Arc::new(PacedSleeper(AdvancingSleeper::new(Arc::clone(&clock))));
    let sink = Arc::new(Recording {
        lines: std::sync::Mutex::new(Vec::new()),
    });
    let (mut cdp, mut browser) = connect_with_sink(clock.clone(), sleeper.clone(), sink.clone());
    thread::spawn(move || {
        let command = browser.read();
        browser.send(json!({"id": command["id"], "result": {"token": "abc"}}));
    });

    // Act
    cdp.call(None, "Runtime.evaluate", json!({"expression": "1"}))
        .unwrap();

    // Assert
    let lines = sink.lines.lock().unwrap();
    assert!(!lines.iter().any(|line| line.contains("abc")));
}
