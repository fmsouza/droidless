use std::time::Duration;

use droidless_core::{Error, Stage};
use droidless_testkit::RecordingSleeper;

use super::*;
use crate::testing::ScriptedTransport;
use crate::{Method, Url};

fn request(method: Method) -> Request {
    Request::new(
        method,
        Url::parse("https://androidpublisher.googleapis.com/androidpublisher/v3/x").unwrap(),
    )
}

fn answer(status: u16, headers: &[(&str, &str)]) -> Response {
    Response {
        status,
        headers: headers
            .iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect(),
        body: Vec::new(),
    }
}

fn failure(network: bool) -> Failure {
    let error = Error::new(Stage::Run, "the call failed").with_fix("try again");
    if network {
        Failure::Network(error)
    } else {
        Failure::Refused(error)
    }
}

fn retrying() -> (
    Retrying<Arc<ScriptedTransport>>,
    Arc<ScriptedTransport>,
    Arc<RecordingSleeper>,
) {
    let scripted = Arc::new(ScriptedTransport::new());
    let sleeper = Arc::new(RecordingSleeper::new());
    let retrying = Retrying::new(Arc::clone(&scripted), sleeper.clone());
    (retrying, scripted, sleeper)
}

fn seconds(values: &[u64]) -> Vec<Duration> {
    values.iter().map(|s| Duration::from_secs(*s)).collect()
}

#[test]
fn send_waits_1_2_4_8_seconds_then_gives_the_last_answer_when_google_keeps_failing() {
    // Arrange
    let (retrying, scripted, sleeper) = retrying();
    for _ in 0..5 {
        scripted.then(answer(503, &[]));
    }
    // Act
    let response = retrying.send(&request(Method::Get)).unwrap();
    // Assert
    assert_eq!(sleeper.slept(), seconds(&[1, 2, 4, 8]));
    assert_eq!(response.status, 503);
    assert_eq!(scripted.sent().len(), 5);
}

#[test]
fn send_returns_at_once_when_the_first_answer_is_fine() {
    // Arrange
    let (retrying, scripted, sleeper) = retrying();
    scripted.then(answer(200, &[]));
    // Act
    let response = retrying.send(&request(Method::Get)).unwrap();
    // Assert
    assert_eq!(response.status, 200);
    assert!(sleeper.slept().is_empty());
    assert_eq!(scripted.sent().len(), 1);
}

#[test]
fn send_waits_at_most_a_minute_when_retry_after_asks_for_more() {
    // Arrange
    let (retrying, scripted, sleeper) = retrying();
    scripted.then(answer(429, &[("Retry-After", "3")]));
    scripted.then(answer(429, &[("Retry-After", "3600")]));
    scripted.then(answer(200, &[]));
    // Act
    let response = retrying.send(&request(Method::Post)).unwrap();
    // Assert
    assert_eq!(response.status, 200);
    assert_eq!(sleeper.slept(), seconds(&[3, 60]));
}

#[test]
fn send_uses_the_schedule_when_retry_after_is_a_date_or_nonsense() {
    // Arrange
    let (retrying, scripted, sleeper) = retrying();
    scripted.then(answer(
        503,
        &[("Retry-After", "Wed, 21 Oct 2026 07:28:00 GMT")],
    ));
    scripted.then(answer(503, &[("Retry-After", "-5")]));
    scripted.then(answer(503, &[("Retry-After", "soon")]));
    scripted.then(answer(200, &[]));
    // Act
    let response = retrying.send(&request(Method::Get)).unwrap();
    // Assert
    assert_eq!(response.status, 200);
    assert_eq!(sleeper.slept(), seconds(&[1, 2, 4]));
}

#[test]
fn send_resends_the_request_unchanged_when_it_retries() {
    // Arrange
    let (retrying, scripted, _sleeper) = retrying();
    scripted.then(answer(503, &[]));
    scripted.then(answer(200, &[]));
    let original = request(Method::Put).header("x-test", "1");
    // Act
    retrying.send(&original).unwrap();
    // Assert
    let sent = scripted.sent();
    assert_eq!(format!("{:?}", sent[0]), format!("{:?}", sent[1]));
    assert_eq!(sent[1].headers, original.headers);
}

#[test]
fn send_retries_a_get_when_the_network_failed() {
    // Arrange
    let (retrying, scripted, sleeper) = retrying();
    scripted.then_failure(failure(true));
    scripted.then(answer(200, &[]));
    // Act
    let response = retrying.send(&request(Method::Get)).unwrap();
    // Assert
    assert_eq!(response.status, 200);
    assert_eq!(scripted.sent().len(), 2);
    assert_eq!(sleeper.slept(), seconds(&[1]));
}

#[test]
fn send_does_not_repeat_a_post_when_the_network_failed() {
    // Arrange
    let (retrying, scripted, sleeper) = retrying();
    scripted.then_failure(failure(true));
    scripted.then(answer(200, &[]));
    // Act
    let result = retrying.send(&request(Method::Post));
    // Assert
    assert!(matches!(result, Err(Failure::Network(_))));
    assert_eq!(scripted.sent().len(), 1);
    assert!(sleeper.slept().is_empty());
}

#[test]
fn send_does_not_repeat_when_the_failure_is_a_refusal() {
    // Arrange
    let (retrying, scripted, _sleeper) = retrying();
    scripted.then_failure(failure(false));
    scripted.then(answer(200, &[]));
    // Act
    let result = retrying.send(&request(Method::Get));
    // Assert
    assert!(matches!(result, Err(Failure::Refused(_))));
    assert_eq!(scripted.sent().len(), 1);
}

#[test]
fn send_does_not_repeat_a_post_when_the_server_failed_with_500() {
    // Arrange
    let (retrying, scripted, _sleeper) = retrying();
    scripted.then(answer(500, &[]));
    scripted.then(answer(200, &[]));
    // Act
    let response = retrying.send(&request(Method::Post)).unwrap();
    // Assert
    assert_eq!(response.status, 500);
    assert_eq!(scripted.sent().len(), 1);
}

#[test]
fn send_repeats_a_post_when_it_was_told_to_slow_down() {
    // Arrange
    let (retrying, scripted, _sleeper) = retrying();
    scripted.then(answer(429, &[]));
    scripted.then(answer(200, &[]));
    // Act
    let response = retrying.send(&request(Method::Post)).unwrap();
    // Assert
    assert_eq!(response.status, 200);
    assert_eq!(scripted.sent().len(), 2);
}

#[test]
fn send_repeats_a_patch_when_the_service_was_unavailable() {
    // Arrange
    let (retrying, scripted, _sleeper) = retrying();
    scripted.then(answer(503, &[]));
    scripted.then(answer(200, &[]));
    // Act
    let response = retrying.send(&request(Method::Patch)).unwrap();
    // Assert
    assert_eq!(response.status, 200);
    assert_eq!(scripted.sent().len(), 2);
}

#[test]
fn send_repeats_a_delete_when_the_server_failed_with_502() {
    // Arrange
    let (retrying, scripted, _sleeper) = retrying();
    scripted.then(answer(502, &[]));
    scripted.then(answer(200, &[]));
    // Act
    let response = retrying.send(&request(Method::Delete)).unwrap();
    // Assert
    assert_eq!(response.status, 200);
    assert_eq!(scripted.sent().len(), 2);
}

#[test]
fn send_does_not_retry_when_the_answer_is_a_client_error() {
    // Arrange
    let (retrying, scripted, _sleeper) = retrying();
    scripted.then(answer(404, &[]));
    scripted.then(answer(200, &[]));
    // Act
    let response = retrying.send(&request(Method::Get)).unwrap();
    // Assert
    assert_eq!(response.status, 404);
    assert_eq!(scripted.sent().len(), 1);
}

#[test]
fn stream_retries_a_failure_when_nothing_reached_the_sink() {
    // Arrange
    let (retrying, scripted, sleeper) = retrying();
    scripted.then(answer(503, &[]));
    scripted.then(Response {
        status: 200,
        headers: Vec::new(),
        body: b"apk".to_vec(),
    });
    let mut sink = Vec::new();
    // Act
    let response = retrying.stream(&request(Method::Get), &mut sink).unwrap();
    // Assert
    assert_eq!(response.status, 200);
    assert_eq!(sink, b"apk");
    assert_eq!(sleeper.slept(), seconds(&[1]));
}

/// A transport that writes part of the body and then loses the network.
#[derive(Debug)]
struct DropsMidway;

impl Transport for DropsMidway {
    fn send(&self, _request: &Request) -> core::result::Result<Response, Failure> {
        Err(failure(true))
    }

    fn stream(
        &self,
        _request: &Request,
        sink: &mut dyn Write,
    ) -> core::result::Result<Response, Failure> {
        sink.write_all(b"half").unwrap();
        Err(failure(true))
    }
}

#[test]
fn stream_gives_up_when_the_network_failed_after_bytes_reached_the_sink() {
    // Arrange
    let sleeper = Arc::new(RecordingSleeper::new());
    let retrying = Retrying::new(DropsMidway, sleeper.clone());
    let mut sink = Vec::new();
    // Act
    let result = retrying.stream(&request(Method::Get), &mut sink);
    // Assert
    assert!(matches!(result, Err(Failure::Network(_))));
    assert_eq!(sink, b"half");
    assert!(sleeper.slept().is_empty());
}

#[cfg(feature = "test-endpoint")]
#[test]
fn send_does_not_repeat_a_redirect_when_wrapped_in_retrying() {
    // Arrange
    use droidless_core::{Env, Secret};
    use droidless_testkit::LoopbackServer;

    use crate::{Hosts, UreqTransport};
    let server = LoopbackServer::start().unwrap();
    server.then(302, &[("Location", "https://evil.example/x")], b"");
    server.then(200, &[], b"ok");
    let env = Env::from_pairs([("DROIDLESS_TEST_ENDPOINT", server.endpoint())]);
    let transport = UreqTransport::new(Hosts::from_env(&env).unwrap(), "droidless/0.0.0");
    let sleeper = Arc::new(RecordingSleeper::new());
    let retrying = Retrying::new(transport, sleeper.clone());
    // Act
    let result = retrying.send(&request(Method::Get).bearer(Secret::new(b"t0p".to_vec())));
    // Assert
    assert!(matches!(result, Err(Failure::Refused(_))));
    assert_eq!(server.received().len(), 1);
    assert!(sleeper.slept().is_empty());
}
