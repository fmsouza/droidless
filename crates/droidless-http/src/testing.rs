//! A transport that answers from a script, for tests.

use std::collections::VecDeque;
use std::io::Write;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use droidless_core::{Error, Stage};

use crate::message::{Request, Response};
use crate::transport::{Failure, Transport};

type Scripted = core::result::Result<Response, Failure>;

/// Answers each request with the next scripted answer and records every request it is given.
#[derive(Debug, Default)]
pub struct ScriptedTransport {
    queue: Mutex<VecDeque<Scripted>>,
    sent: Mutex<Vec<Request>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ScriptedTransport {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn then(&self, response: Response) {
        lock(&self.queue).push_back(Ok(response));
    }

    pub fn then_json(&self, status: u16, body: serde_json::Value) {
        self.then(Response {
            status,
            headers: vec![("content-type".to_string(), "application/json".to_string())],
            body: body.to_string().into_bytes(),
        });
    }

    pub fn then_failure(&self, failure: Failure) {
        lock(&self.queue).push_back(Err(failure));
    }

    /// Every request received so far, in order.
    #[must_use]
    pub fn sent(&self) -> Vec<Request> {
        lock(&self.sent).clone()
    }

    fn next(&self, request: &Request) -> Scripted {
        lock(&self.sent).push(request.clone());
        lock(&self.queue).pop_front().unwrap_or_else(|| {
            Err(Failure::Refused(
                Error::new(
                    Stage::Run,
                    format!(
                        "no scripted response left for {} {}",
                        request.method.as_str(),
                        request.url.as_str()
                    ),
                )
                .with_fix("script one more answer with then, then_json or then_failure"),
            ))
        })
    }
}

impl Transport for ScriptedTransport {
    fn send(&self, request: &Request) -> core::result::Result<Response, Failure> {
        self.next(request)
    }

    fn stream(
        &self,
        request: &Request,
        sink: &mut dyn Write,
    ) -> core::result::Result<Response, Failure> {
        let mut response = self.next(request)?;
        if response.ok() {
            sink.write_all(&response.body).map_err(|error| {
                Failure::Refused(
                    Error::new(
                        Stage::Run,
                        format!("the download could not be written: {error}"),
                    )
                    .with_fix("check that the destination can be written"),
                )
            })?;
            response.body = Vec::new();
        }
        Ok(response)
    }
}

/// A shared script, so a test can keep a handle on it while a wrapper owns the other.
impl Transport for Arc<ScriptedTransport> {
    fn send(&self, request: &Request) -> core::result::Result<Response, Failure> {
        (**self).send(request)
    }

    fn stream(
        &self,
        request: &Request,
        sink: &mut dyn Write,
    ) -> core::result::Result<Response, Failure> {
        (**self).stream(request, sink)
    }
}

#[cfg(test)]
#[path = "testing_test.rs"]
mod tests;
