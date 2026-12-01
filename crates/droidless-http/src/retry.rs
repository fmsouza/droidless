//! Retries what is safe to repeat.

use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use droidless_core::Sleeper;

use crate::message::{Method, Request, Response};
use crate::transport::{Failure, Transport};

/// A transport that repeats a request when repeating it is safe.
#[derive(Debug)]
pub struct Retrying<T> {
    inner: T,
    sleeper: Arc<dyn Sleeper>,
}

impl<T: Transport> Retrying<T> {
    #[must_use]
    pub fn new(inner: T, sleeper: Arc<dyn Sleeper>) -> Self {
        Self { inner, sleeper }
    }
}

/// The most attempts one request gets, the first included.
const MAX_ATTEMPTS: usize = 5;
/// The waits between attempts when the answer names none.
const BACKOFF_SECONDS: [u64; 4] = [1, 2, 4, 8];
/// The longest wait `Retry-After` may ask for.
const MAX_WAIT: Duration = Duration::from_secs(60);

impl<T: Transport> Retrying<T> {
    /// Calls `attempt` until it gives an answer to keep: one that is fine, one that is unsafe to
    /// repeat, or the last one the attempts allow.
    fn retried(
        &self,
        request: &Request,
        mut attempt: impl FnMut() -> Attempt,
    ) -> core::result::Result<Response, Failure> {
        let mut number = 0;
        loop {
            let (Attempt::Done(outcome) | Attempt::Written(outcome)) = match attempt() {
                Attempt::Done(outcome) if number + 1 < MAX_ATTEMPTS => {
                    if let Some(wait) = wait_before_retry(request.method, &outcome, number) {
                        self.sleeper.sleep(wait);
                        number += 1;
                        continue;
                    }
                    Attempt::Done(outcome)
                }
                other => other,
            };
            return outcome;
        }
    }
}

impl<T: Transport> Transport for Retrying<T> {
    fn send(&self, request: &Request) -> core::result::Result<Response, Failure> {
        self.retried(request, || Attempt::Done(self.inner.send(request)))
    }

    fn stream(
        &self,
        request: &Request,
        sink: &mut dyn Write,
    ) -> core::result::Result<Response, Failure> {
        self.retried(request, || {
            let mut counted = Counting {
                sink: &mut *sink,
                written: 0,
            };
            let outcome = self.inner.stream(request, &mut counted);
            if counted.written == 0 {
                Attempt::Done(outcome)
            } else {
                Attempt::Written(outcome)
            }
        })
    }
}

/// What one attempt came to.
enum Attempt {
    /// Nothing reached the sink: the outcome may be retried.
    Done(core::result::Result<Response, Failure>),
    /// Bytes reached the sink: the outcome stands, whatever it is.
    Written(core::result::Result<Response, Failure>),
}

/// A sink that counts what passes through it.
struct Counting<'a> {
    sink: &'a mut dyn Write,
    written: usize,
}

impl Write for Counting<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let count = self.sink.write(bytes)?;
        self.written += count;
        Ok(count)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.sink.flush()
    }
}

/// How long to wait before attempt `number + 2`, or `None` when this outcome is not to be retried.
fn wait_before_retry(
    method: Method,
    outcome: &core::result::Result<Response, Failure>,
    number: usize,
) -> Option<Duration> {
    let repeatable = !matches!(method, Method::Post | Method::Patch);
    let retry = match outcome {
        Err(Failure::Refused(_)) => false,
        Err(Failure::Network(_)) => repeatable,
        Ok(response) => match response.status {
            429 | 503 => true,
            500 | 502 | 504 => repeatable,
            _ => false,
        },
    };
    if !retry {
        return None;
    }
    let asked = outcome.as_ref().ok().and_then(retry_after);
    let scheduled = BACKOFF_SECONDS
        .get(number)
        .copied()
        .unwrap_or(MAX_WAIT.as_secs());
    Some(asked.unwrap_or(Duration::from_secs(scheduled)))
}

/// `Retry-After` as whole seconds, capped; a date or anything else is not understood.
fn retry_after(response: &Response) -> Option<Duration> {
    let text = response.header("retry-after")?.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    // A number too big for u64 is far past the cap.
    let seconds = text.parse::<u64>().unwrap_or(u64::MAX);
    Some(Duration::from_secs(seconds).min(MAX_WAIT))
}

#[cfg(test)]
#[path = "retry_test.rs"]
mod tests;
