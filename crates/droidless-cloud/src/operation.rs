//! Google's long-running operations, waited for through the `Sleeper`.

use droidless_core::{Error, Result, Stage};
use droidless_http::{Method, Response};

use crate::{Cloud, POLL_EVERY, account_error};

/// How many times an operation is looked at before droidless stops waiting: five minutes.
const MAX_POLLS: u32 = 150;
/// The longest part of an operation's message that an error quotes.
const MAX_MESSAGE: usize = 300;

/// The fields of an operation that droidless reads.
struct Operation {
    name: Option<String>,
    done: bool,
    failure: Option<String>,
    /// What the finished operation made, `null` when it says nothing.
    response: serde_json::Value,
}

fn parse(response: &Response) -> Result<Operation> {
    let body = response.json()?;
    let failure = body
        .get("error")
        .filter(|error| error.is_object())
        .map(|error| {
            error
                .get("message")
                .and_then(serde_json::Value::as_str)
                .filter(|message| !message.is_empty())
                .unwrap_or("Google gave no reason")
                .chars()
                .take(MAX_MESSAGE)
                .collect()
        });
    Ok(Operation {
        name: body
            .get("name")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string),
        done: body
            .get("done")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        failure,
        response: body
            .get("response")
            .cloned()
            .unwrap_or(serde_json::Value::Null),
    })
}

/// Whether `name` stays on the operations path of the API that sent it.
fn followable(name: &str) -> bool {
    let on_the_path = name.starts_with("operations/")
        || (name.starts_with("projects/") && name.contains("/operations/"));
    on_the_path && !name.contains(['?', '#', '%']) && !name.contains("..") && !name.contains("//")
}

impl Cloud {
    /// Waits for the operation that `response` is, or starts, until it is done. `base` is the
    /// API's address that an operation's name is appended to. It returns what the operation made.
    pub(crate) fn finish(
        &self,
        base: &str,
        response: &Response,
        subject: &str,
    ) -> Result<serde_json::Value> {
        let mut operation = parse(response)?;
        let mut polls = 0;
        loop {
            if operation.done {
                return match operation.failure {
                    Some(message) => Err(account_error(
                        format!("{subject}: {message}"),
                        "check it in the Google Cloud console, then run the command again",
                    )),
                    None => Ok(operation.response),
                };
            }
            let Some(name) = &operation.name else {
                return Err(Error::new(
                    Stage::Account,
                    format!("Google's answer for {subject} names no operation to wait for"),
                )
                .with_fix("check it in the Google Cloud console, then run the command again"));
            };
            if !followable(name) {
                return Err(account_error(
                    "Google answered an operation droidless cannot follow",
                    "run the command again",
                ));
            }
            if polls == MAX_POLLS {
                return Err(account_error(
                    format!("Google is still working on {subject}"),
                    "run the command again",
                ));
            }
            polls += 1;
            self.sleeper.sleep(POLL_EVERY);
            let answer = self.call(Method::Get, &format!("{base}/{name}"), None)?;
            operation = parse(&answer)?;
        }
    }
}
