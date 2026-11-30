use super::*;
use crate::{Method, Url};

fn request(method: Method, url: &str) -> Request {
    Request::new(method, Url::parse(url).unwrap())
}

#[test]
fn send_returns_the_scripted_responses_and_records_requests_when_called_twice() {
    // Arrange
    let transport = ScriptedTransport::new();
    transport.then_json(200, serde_json::json!({"a": 1}));
    transport.then(Response {
        status: 404,
        headers: Vec::new(),
        body: Vec::new(),
    });
    // Act
    let first = transport
        .send(&request(Method::Get, "https://iam.googleapis.com/one"))
        .unwrap();
    let second = transport
        .send(&request(Method::Post, "https://iam.googleapis.com/two"))
        .unwrap();
    // Assert
    assert_eq!(first.json().unwrap()["a"], 1);
    assert_eq!(second.status, 404);
    let sent = transport.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1].method, Method::Post);
    assert_eq!(sent[1].url.as_str(), "https://iam.googleapis.com/two");
}

#[test]
fn send_is_refused_when_nothing_is_left_in_the_script() {
    // Arrange
    let transport = ScriptedTransport::new();
    // Act
    let failure = transport
        .send(&request(Method::Get, "https://iam.googleapis.com/x"))
        .unwrap_err();
    // Assert
    let Failure::Refused(error) = failure else {
        panic!("not refused: {failure:?}");
    };
    assert_eq!(error.exit_code(), 2);
    assert_eq!(
        error.cause(),
        "no scripted response left for GET https://iam.googleapis.com/x"
    );
}

#[test]
fn send_returns_the_scripted_failure_when_one_is_queued() {
    // Arrange
    let transport = ScriptedTransport::new();
    transport.then_failure(Failure::Network(droidless_core::Error::new(
        droidless_core::Stage::Account,
        "down",
    )));
    // Act
    let failure = transport
        .send(&request(Method::Get, "https://iam.googleapis.com/x"))
        .unwrap_err();
    // Assert
    assert!(matches!(failure, Failure::Network(_)));
    assert_eq!(droidless_core::Error::from(failure).cause(), "down");
}

#[test]
fn stream_writes_a_2xx_body_to_the_sink_and_returns_it_empty_when_the_status_is_ok() {
    // Arrange
    let transport = ScriptedTransport::new();
    transport.then(Response {
        status: 200,
        headers: Vec::new(),
        body: b"abc".to_vec(),
    });
    transport.then(Response {
        status: 500,
        headers: Vec::new(),
        body: b"oops".to_vec(),
    });
    let mut sink = Vec::new();
    // Act
    let ok = transport
        .stream(
            &request(Method::Get, "https://storage.googleapis.com/a"),
            &mut sink,
        )
        .unwrap();
    let bad = transport
        .stream(
            &request(Method::Get, "https://storage.googleapis.com/b"),
            &mut sink,
        )
        .unwrap();
    // Assert
    assert_eq!(sink, b"abc");
    assert!(ok.body.is_empty());
    assert_eq!(bad.body, b"oops");
}

#[test]
fn send_works_through_a_shared_trait_object_when_it_is_held_in_an_arc() {
    // Arrange
    let scripted = std::sync::Arc::new(ScriptedTransport::new());
    scripted.then_json(200, serde_json::json!({}));
    let shared: std::sync::Arc<dyn Transport> = scripted.clone();
    // Act
    let response = shared
        .send(&request(Method::Get, "https://iam.googleapis.com/x"))
        .unwrap();
    // Assert
    assert!(response.ok());
    assert_eq!(scripted.sent().len(), 1);
}

struct FailingSink;

impl std::io::Write for FailingSink {
    fn write(&mut self, _bytes: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("disk full"))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn stream_is_refused_when_the_sink_cannot_be_written() {
    // Arrange
    let transport = ScriptedTransport::new();
    transport.then(Response {
        status: 200,
        headers: Vec::new(),
        body: b"abc".to_vec(),
    });
    let mut sink = FailingSink;
    // Act
    let failure = transport
        .stream(
            &request(Method::Get, "https://storage.googleapis.com/a"),
            &mut sink,
        )
        .unwrap_err();
    // Assert
    let Failure::Refused(error) = failure else {
        panic!("not refused: {failure:?}");
    };
    assert!(error.cause().contains("disk full"), "{error}");
}
