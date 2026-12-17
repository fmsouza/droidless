//! The Chrome DevTools protocol over `--remote-debugging-pipe`: the browser reads commands from
//! its fd 3 and writes answers and events to its fd 4, each message one JSON object followed by a
//! NUL byte.
//!
//! One thread reads the browser's pipe into a channel. Every wait looks at the channel every
//! 50 ms through the `Sleeper`, against the `Clock`'s monotonic reading, so a browser that never
//! answers is a timeout and not a hang, and no wait reads the real clock.

use std::io::{ErrorKind, Read, Write};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::Duration;
use std::{fmt, str};

use droidless_core::{Clock, DevtoolsPipe, Error, Result, Secret, Sleeper, Stage};
use serde_json::{Map, Value};
use zeroize::Zeroizing;

use crate::trace::{TraceSink, hides_secret};

/// How often a wait looks at what the browser sent.
const POLL: Duration = Duration::from_millis(50);

/// How long a command's answer is waited for. A hung page or a promise that never settles keeps
/// the pipe open and never answers, so the wait needs its own end.
const ANSWER_WAIT: Duration = Duration::from_secs(60);

/// What ends each message on the pipe.
const END: u8 = 0;

/// What a secret's slot holds while its frame is serialised. NUL never comes out of
/// `serde_json` unescaped, so the quoted stand-in cannot be confused with the rest of a frame.
const STAND_IN: &str = "\u{0}droidless-secret\u{0}";

/// A connection to a browser started with `--remote-debugging-pipe`.
pub struct Cdp {
    to_browser: Box<dyn Write + Send>,
    from_browser: Receiver<Value>,
    clock: Arc<dyn Clock>,
    sleeper: Arc<dyn Sleeper>,
    /// The `--verbose` trace sink, `None` when tracing is off.
    sink: Option<Arc<dyn TraceSink>>,
    last_id: u64,
    /// Events read while waiting for something else, oldest first: method and params.
    kept: Vec<(String, Value)>,
}

impl fmt::Debug for Cdp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cdp")
            .field("last_id", &self.last_id)
            .field("kept", &self.kept.len())
            .finish_non_exhaustive()
    }
}

/// What the channel held when it was looked at.
enum Drained {
    /// The answer that was waited for.
    Answer(Value),
    /// Nothing more for now; the browser is still there.
    Open,
    /// The browser closed its end, and everything it sent before has been read.
    Closed,
}

impl Cdp {
    /// Starts reading the browser's answers and events on a thread of their own, tracing the
    /// exchange when `sink` is given.
    pub fn new(
        pipe: DevtoolsPipe,
        clock: Arc<dyn Clock>,
        sleeper: Arc<dyn Sleeper>,
        sink: Option<Arc<dyn TraceSink>>,
    ) -> Self {
        let (sender, from_browser) = mpsc::channel();
        let mut from_child = pipe.from_child;
        thread::spawn(move || read_messages(&mut *from_child, &sender));
        Self {
            to_browser: pipe.to_child,
            from_browser,
            clock,
            sleeper,
            sink,
            last_id: 0,
            kept: Vec::new(),
        }
    }

    /// Sends `method` with `params`, to the target attached as `session` when there is one, and
    /// returns the answer's `result`. Events read while waiting are kept for `events` and
    /// `wait_event`.
    pub fn call(&mut self, session: Option<&str>, method: &str, params: Value) -> Result<Value> {
        let answer = self.call_or_refusal(session, method, params)?;
        answer.map_err(|message| refused(method, &message))
    }

    /// As `call`, with the browser's refusal (its error answer) as the inner `Err`, holding the
    /// refusal's message: for a caller that waits through refusals, such as a script evaluated
    /// while its page navigates.
    pub fn call_or_refusal(
        &mut self,
        session: Option<&str>,
        method: &str,
        params: Value,
    ) -> Result<core::result::Result<Value, String>> {
        let id = self.next_id();
        self.trace_command(method, &params);
        let mut frame = message(id, session, method, params)?;
        frame.push(END);
        self.send(&frame)?;
        let start = self.clock.monotonic();
        let answer = self.answer(id, method).map(result);
        let took = self.clock.monotonic().saturating_sub(start);
        self.trace_answer(method, took, &answer);
        answer
    }

    /// Sends `method` with `params` and does not wait for its answer, which is dropped if it
    /// comes: for `Browser.close`, whose answer may never come.
    pub fn send_only(&mut self, session: Option<&str>, method: &str, params: Value) -> Result<()> {
        let id = self.next_id();
        self.trace_command(method, &params);
        let mut frame = message(id, session, method, params)?;
        frame.push(END);
        self.send(&frame)
    }

    /// As `call`, with `secret` as the string at the JSON pointer `at` in `params`. The secret is
    /// spliced into the frame's bytes, JSON-escaped, so it is never held in a `Value` or a
    /// `String`, and the frame is wiped once it is written.
    pub fn call_secret(
        &mut self,
        session: Option<&str>,
        method: &str,
        params: Value,
        at: &str,
        secret: &Secret,
    ) -> Result<Value> {
        let text = str::from_utf8(secret.expose()).map_err(|_| {
            Error::new(
                Stage::Input,
                format!("the secret for {method} is not UTF-8 text"),
            )
            .with_fix("store the secret again as text")
        })?;
        let mut params = params;
        let slot = params
            .pointer_mut(at)
            .ok_or_else(|| misplaced(method, at))?;
        *slot = Value::String(STAND_IN.to_owned());
        let id = self.next_id();
        let plain = message(id, session, method, params)?;
        let stand_in = serde_json::to_vec(STAND_IN).map_err(|e| unwritable(method, &e))?;
        let (before, after) = split_once(&plain, &stand_in).ok_or_else(|| misplaced(method, at))?;
        let mut frame = Zeroizing::new(Vec::with_capacity(
            before.len() + escaped_len(text) + after.len() + 3,
        ));
        frame.extend_from_slice(before);
        frame.push(b'"');
        escape_into(&mut frame, text);
        frame.push(b'"');
        frame.extend_from_slice(after);
        frame.push(END);
        self.trace_command_pointer(method, at);
        self.send(&frame)?;
        let start = self.clock.monotonic();
        let inner = result(self.answer(id, method)?);
        let took = self.clock.monotonic().saturating_sub(start);
        let wrapped = Ok(inner.clone());
        self.trace_answer(method, took, &wrapped);
        inner.map_err(|message| refused(method, &message))
    }

    /// The params of every kept event of `method`, oldest first; they are no longer kept.
    ///
    /// Events are kept by method only, whatever session sent them: this assumes one attached
    /// (flattened) page session, plus the browser's own events, as `Browser` and `BrowserPage` use it.
    pub fn events(&mut self, method: &str) -> Vec<Value> {
        self.drain(None);
        let (taken, kept) = std::mem::take(&mut self.kept)
            .into_iter()
            .partition(|(kept_method, _)| kept_method == method);
        self.kept = kept;
        taken.into_iter().map(|(_, params)| params).collect()
    }

    /// The params of the first event of `method`, kept or still to come, waiting up to `timeout`.
    pub fn wait_event(&mut self, method: &str, timeout: Duration) -> Result<Value> {
        let start = self.clock.monotonic();
        loop {
            let drained = self.drain(None);
            if let Some(index) = self.kept.iter().position(|(kept, _)| kept == method) {
                return Ok(self.kept.remove(index).1);
            }
            if matches!(drained, Drained::Closed) {
                return Err(closed());
            }
            if self.clock.monotonic().saturating_sub(start) >= timeout {
                return Err(Error::new(
                    Stage::ConsoleShape,
                    format!("the browser sent no {method} in {} s", timeout.as_secs()),
                )
                .with_fix("check the network connection, then run it again"));
            }
            self.sleeper.sleep(POLL);
        }
    }

    fn next_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }

    fn send(&mut self, frame: &[u8]) -> Result<()> {
        self.to_browser
            .write_all(frame)
            .and_then(|()| self.to_browser.flush())
            .map_err(|_| closed())
    }

    /// Waits up to `ANSWER_WAIT` for the whole answer to `id`.
    fn answer(&mut self, id: u64, method: &str) -> Result<Value> {
        let start = self.clock.monotonic();
        loop {
            match self.drain(Some(id)) {
                Drained::Answer(answer) => return Ok(answer),
                Drained::Closed => return Err(closed()),
                Drained::Open => {}
            }
            if self.clock.monotonic().saturating_sub(start) >= ANSWER_WAIT {
                return Err(Error::new(
                    Stage::ConsoleShape,
                    format!(
                        "the browser did not answer {method} in {} s",
                        ANSWER_WAIT.as_secs()
                    ),
                )
                .with_fix(
                    "the page may be stuck; run the command again, and droidless live-check --web if it keeps happening",
                ));
            }
            self.sleeper.sleep(POLL);
        }
    }

    /// Reads what the browser has sent so far: events are kept, the answer to `awaiting` is
    /// returned, and any other answer is dropped.
    fn drain(&mut self, awaiting: Option<u64>) -> Drained {
        loop {
            let message = match self.from_browser.try_recv() {
                Ok(message) => message,
                Err(TryRecvError::Empty) => return Drained::Open,
                Err(TryRecvError::Disconnected) => return Drained::Closed,
            };
            let id = message.get("id").and_then(Value::as_u64);
            if id.is_some() {
                if id == awaiting {
                    return Drained::Answer(message);
                }
                continue;
            }
            if let Value::Object(mut fields) = message
                && let Some(Value::String(method)) = fields.remove("method")
            {
                let params = fields.remove("params").unwrap_or(Value::Null);
                self.kept.push((method, params));
            }
        }
    }

    /// Writes the command line of the trace, with secret values hidden.
    fn trace_command(&self, method: &str, params: &Value) {
        if let Some(sink) = &self.sink {
            sink.line(&format!("> {method} {}", shown_params(params)));
        }
    }

    /// Writes the answer or failure line, with elapsed milliseconds.
    fn trace_answer(
        &self,
        method: &str,
        took: Duration,
        answer: &Result<core::result::Result<Value, String>>,
    ) {
        if let Some(sink) = &self.sink {
            match answer {
                Ok(Ok(_)) => sink.line(&format!("< {method} {} ms", took.as_millis())),
                Ok(Err(message)) => sink.line(&format!("< failed: {message}")),
                Err(error) => sink.line(&format!("< failed: {error}")),
            }
        }
    }

    /// Writes the command line of a `call_secret`, naming its pointer without the value.
    fn trace_command_pointer(&self, method: &str, at: &str) {
        if let Some(sink) = &self.sink {
            sink.line(&format!("> {method} secret at {at}"));
        }
    }
}

/// The params with every secret field's value replaced.
fn shown_params(params: &Value) -> String {
    let mut shown = params.clone();
    hide_secret_values(&mut shown);
    serde_json::to_string(&shown).unwrap_or_default()
}

/// Replaces every secret field's value under `hides_secret`.
fn hide_secret_values(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (key, child) in map.iter_mut() {
                if hides_secret(key) {
                    *child = Value::String("<redacted>".to_owned());
                } else {
                    hide_secret_values(child);
                }
            }
        }
        Value::Array(items) => {
            for item in items.iter_mut() {
                hide_secret_values(item);
            }
        }
        _ => {}
    }
}

/// Reads the browser's messages until it closes its end or `Cdp` is dropped. A frame that is not
/// JSON is skipped.
fn read_messages(from_browser: &mut dyn Read, messages: &Sender<Value>) {
    let mut pending = Vec::new();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        let read = match from_browser.read(&mut chunk) {
            Ok(0) => return,
            Ok(read) => read,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return,
        };
        pending.extend(chunk.iter().take(read));
        while let Some(end) = pending.iter().position(|byte| *byte == END) {
            let mut frame: Vec<u8> = pending.drain(..=end).collect();
            frame.pop();
            if let Ok(message) = serde_json::from_slice::<Value>(&frame)
                && messages.send(message).is_err()
            {
                return;
            }
        }
    }
}

/// The command as JSON, without its NUL.
fn message(id: u64, session: Option<&str>, method: &str, params: Value) -> Result<Vec<u8>> {
    let mut fields = Map::new();
    fields.insert("id".to_owned(), Value::from(id));
    if let Some(session) = session {
        fields.insert("sessionId".to_owned(), Value::from(session));
    }
    fields.insert("method".to_owned(), Value::from(method));
    fields.insert("params".to_owned(), params);
    serde_json::to_vec(&Value::Object(fields)).map_err(|e| unwritable(method, &e))
}

/// The answer's `result`, or the message of the browser's refusal.
fn result(answer: Value) -> core::result::Result<Value, String> {
    let Value::Object(mut fields) = answer else {
        return Ok(Value::Null);
    };
    if let Some(error) = fields.remove("error") {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("no message");
        return Err(message.to_owned());
    }
    Ok(fields.remove("result").unwrap_or(Value::Null))
}

fn refused(method: &str, message: &str) -> Error {
    Error::new(
        Stage::ConsoleShape,
        format!("the browser refused {method}: {message}"),
    )
    .with_fix("run it again; if the browser keeps refusing, report it as a droidless bug")
}

fn closed() -> Error {
    Error::new(Stage::WebSession, "the browser closed")
        .with_fix("close any browser still open on droidless's profile, then run it again")
}

fn misplaced(method: &str, at: &str) -> Error {
    Error::new(
        Stage::Run,
        format!("{method} has no {at} to put a secret in"),
    )
    .with_fix("report this as a droidless bug")
}

fn unwritable(method: &str, cause: &serde_json::Error) -> Error {
    Error::new(Stage::Run, format!("cannot write {method}: {cause}"))
        .with_fix("report this as a droidless bug")
}

/// The bytes before and after the only place `part` is in `whole`.
fn split_once<'a>(whole: &'a [u8], part: &[u8]) -> Option<(&'a [u8], &'a [u8])> {
    let mut found = whole
        .windows(part.len())
        .enumerate()
        .filter(|(_, window)| *window == part)
        .map(|(at, _)| at);
    let at = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let (before, rest) = whole.split_at_checked(at)?;
    Some((before, rest.get(part.len()..)?))
}

/// How many bytes `escape_into` writes for `text`.
fn escaped_len(text: &str) -> usize {
    text.bytes()
        .map(|byte| match byte {
            b'"' | b'\\' => 2,
            0x00..=0x1f => 6,
            _ => 1,
        })
        .sum()
}

/// Writes `text` as the inside of a JSON string.
fn escape_into(out: &mut Vec<u8>, text: &str) {
    for byte in text.bytes() {
        match byte {
            b'"' => out.extend_from_slice(b"\\\""),
            b'\\' => out.extend_from_slice(b"\\\\"),
            0x00..=0x1f => {
                out.extend_from_slice(b"\\u00");
                out.push(hex(byte >> 4));
                out.push(hex(byte & 0x0f));
            }
            _ => out.push(byte),
        }
    }
}

fn hex(nibble: u8) -> u8 {
    if nibble < 10 {
        b'0' + nibble
    } else {
        b'a' + nibble - 10
    }
}

#[cfg(test)]
#[path = "cdp_test.rs"]
mod tests;
