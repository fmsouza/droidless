#![cfg(feature = "test-endpoint")]

use super::*;
use crate::{Body, Failure, Method, Request, Transport, Url};
use droidless_core::{Command, Env, EnvPolicy, ProcessRunner, Secret, SystemProcessRunner};
use droidless_testkit::{ClosedPort, LoopbackServer};
use std::time::Duration;

const PUBLISHER: &str = "https://androidpublisher.googleapis.com/androidpublisher/v3/x?a=1";

fn transport(server: &LoopbackServer) -> UreqTransport {
    transport_to(server.endpoint())
}

fn transport_to(endpoint: String) -> UreqTransport {
    let env = Env::from_pairs([("DROIDLESS_TEST_ENDPOINT", endpoint)]);
    UreqTransport::new(Hosts::from_env(&env).unwrap(), "droidless/0.0.0")
}

fn request(method: Method, url: &str) -> Request {
    Request::new(method, Url::parse(url).unwrap()).bearer(Secret::new(b"t0p".to_vec()))
}

fn refused(failure: Failure) -> String {
    match failure {
        Failure::Refused(error) => error.to_string(),
        Failure::Network(error) => panic!("expected a refusal, got a network failure: {error}"),
    }
}

#[test]
fn send_is_refused_and_asks_nothing_more_when_the_answer_is_a_redirect() {
    // Arrange
    let server = LoopbackServer::start().unwrap();
    server.then(302, &[("Location", "https://evil.example/steal?x=1")], b"");
    server.then(200, &[], b"stolen");
    let transport = transport(&server);
    // Act
    let failure = transport
        .send(&request(Method::Get, PUBLISHER))
        .unwrap_err();
    // Assert
    let text = refused(failure);
    assert!(text.contains("redirect to evil.example"), "{text}");
    assert!(text.contains("answered 302"), "{text}");
    assert!(!text.contains("t0p") && !text.contains("steal"), "{text}");
    assert_eq!(server.received().len(), 1);
}

#[test]
fn send_puts_the_bearer_and_the_json_body_on_the_wire_when_given_them() {
    // Arrange
    let server = LoopbackServer::start().unwrap();
    server.then(
        200,
        &[("Content-Type", "application/json")],
        b"{\"ok\":true}",
    );
    let transport = transport(&server);
    let post = request(Method::Post, PUBLISHER).body(Body::Json(serde_json::json!({"k": 1})));
    // Act
    let response = transport.send(&post).unwrap();
    // Assert
    assert_eq!(response.status, 200);
    assert_eq!(response.json().unwrap()["ok"], true);
    let received = server.received();
    assert_eq!(received.len(), 1);
    let seen = &received[0];
    assert_eq!(seen.method, "POST");
    assert_eq!(
        seen.target,
        "/androidpublisher.googleapis.com/androidpublisher/v3/x?a=1"
    );
    assert_eq!(seen.header("authorization"), Some("Bearer t0p"));
    assert_eq!(seen.header("content-type"), Some("application/json"));
    assert_eq!(seen.header("user-agent"), Some("droidless/0.0.0"));
    assert_eq!(seen.body, b"{\"k\":1}");
}

#[test]
fn send_encodes_a_secret_form_when_given_one() {
    // Arrange
    let server = LoopbackServer::start().unwrap();
    server.then(200, &[], b"");
    let transport = transport(&server);
    let form = Body::SecretForm(vec![
        (
            "grant_type".to_string(),
            Secret::new(b"refresh_token".to_vec()),
        ),
        ("refresh_token".to_string(), Secret::new(b"a/b".to_vec())),
    ]);
    let post = Request::new(
        Method::Post,
        Url::parse("https://oauth2.googleapis.com/token").unwrap(),
    )
    .body(form);
    // Act
    transport.send(&post).unwrap();
    // Assert
    let received = server.received();
    assert_eq!(
        received[0].header("content-type"),
        Some("application/x-www-form-urlencoded")
    );
    assert_eq!(
        received[0].body,
        b"grant_type=refresh_token&refresh_token=a%2Fb"
    );
    assert_eq!(received[0].header("authorization"), None);
}

#[test]
fn send_returns_a_4xx_as_a_response_when_google_refuses() {
    // Arrange
    let server = LoopbackServer::start().unwrap();
    server.then(403, &[], b"{\"error\":\"no\"}");
    let transport = transport(&server);
    // Act
    let response = transport.send(&request(Method::Get, PUBLISHER)).unwrap();
    // Assert
    assert_eq!(response.status, 403);
    assert_eq!(response.body, b"{\"error\":\"no\"}");
}

#[test]
fn send_is_refused_before_connecting_when_the_host_is_not_listed() {
    // Arrange
    let server = LoopbackServer::start().unwrap();
    let transport = transport(&server);
    // Act
    let failure = transport
        .send(&request(Method::Get, "https://evil.example/x"))
        .unwrap_err();
    // Assert
    let text = refused(failure);
    assert!(text.contains("evil.example"), "{text}");
    assert!(server.received().is_empty());
}

#[test]
fn send_is_refused_when_the_caller_sets_authorization_itself() {
    // Arrange
    let server = LoopbackServer::start().unwrap();
    let transport = transport(&server);
    let sneaky = request(Method::Get, PUBLISHER).header("authorization", "Bearer other");
    // Act
    let failure = transport.send(&sneaky).unwrap_err();
    // Assert
    let text = refused(failure);
    assert!(!text.contains("other") && !text.contains("t0p"), "{text}");
    assert!(server.received().is_empty());
}

#[test]
fn send_is_a_network_failure_naming_the_host_when_nothing_listens() {
    // Arrange
    let closed = ClosedPort::new().unwrap();
    let transport = transport_to(closed.endpoint());
    // Act
    let failure = transport
        .send(&request(Method::Get, PUBLISHER))
        .unwrap_err();
    // Assert
    let Failure::Network(error) = failure else {
        panic!("expected a network failure");
    };
    let text = error.to_string();
    assert!(
        text.starts_with("[account] GET androidpublisher.googleapis.com: "),
        "{text}"
    );
    assert!(
        text.ends_with("— check the network and run it again"),
        "{text}"
    );
    assert!(!text.contains("t0p") && !text.contains("a=1"), "{text}");
}

#[test]
fn stream_writes_the_body_to_the_sink_when_the_answer_is_2xx() {
    // Arrange
    let server = LoopbackServer::start().unwrap();
    let payload = vec![7_u8; 1024 * 1024];
    server.then(200, &[], &payload);
    let transport = transport(&server);
    let mut sink = Vec::new();
    // Act
    let response = transport
        .stream(&request(Method::Get, PUBLISHER), &mut sink)
        .unwrap();
    // Assert
    assert_eq!(response.status, 200);
    assert!(response.body.is_empty());
    assert_eq!(sink, payload);
}

#[test]
fn stream_returns_the_body_when_the_answer_is_an_error() {
    // Arrange
    let server = LoopbackServer::start().unwrap();
    server.then(404, &[], b"gone");
    let transport = transport(&server);
    let mut sink = Vec::new();
    // Act
    let response = transport
        .stream(&request(Method::Get, PUBLISHER), &mut sink)
        .unwrap();
    // Assert
    assert_eq!(response.status, 404);
    assert_eq!(response.body, b"gone");
    assert!(sink.is_empty());
}

const TARGET_MARKER: &str = "DROIDLESS_PROXY_TEST_TARGET";

/// The child's part: one request through the transport, with proxy variables in its environment.
fn send_one_request(target: &str) {
    let env = Env::from_pairs([("DROIDLESS_TEST_ENDPOINT", target)]);
    let transport = UreqTransport::new(Hosts::from_env(&env).unwrap(), "droidless/0.0.0");
    let response = transport.send(&request(Method::Get, PUBLISHER)).unwrap();
    assert_eq!(response.status, 200);
}

#[test]
fn send_ignores_proxy_variables_when_they_are_set() {
    // Arrange
    if let Some(target) = Env::from_process().get(TARGET_MARKER) {
        send_one_request(target);
        return;
    }
    let target = LoopbackServer::start().unwrap();
    target.then(200, &[], b"");
    let proxy = LoopbackServer::start().unwrap();
    let module = module_path!().split_once("::").map_or("", |(_, rest)| rest);
    let mut command = Command::new(Env::current_program().unwrap().display().to_string())
        .arg(format!(
            "{module}::send_ignores_proxy_variables_when_they_are_set"
        ))
        .arg("--exact")
        .env_policy(EnvPolicy::Trusted)
        .env(TARGET_MARKER, target.endpoint())
        .timeout(Duration::from_secs(60));
    for name in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
    ] {
        command = command.env(name, proxy.endpoint());
    }
    // Act
    let output = SystemProcessRunner::new(Env::from_process())
        .run(&command)
        .unwrap();
    // Assert
    assert_eq!(
        output.status,
        0,
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert_eq!(target.received().len(), 1);
    assert!(proxy.received().is_empty());
}

const TOKEN_URL: &str = "https://androidpublisher.googleapis.com/androidpublisher/v3/applications/a/purchases/products/p/tokens/SECRET";

#[test]
fn send_carries_the_status_when_the_answer_is_a_redirect() {
    // Arrange
    let server = LoopbackServer::start().unwrap();
    server.then(302, &[("Location", "https://evil.example/x")], b"");
    let transport = transport(&server);
    // Act
    let failure = transport
        .send(&request(Method::Get, PUBLISHER))
        .unwrap_err();
    // Assert
    match failure {
        Failure::Refused(error) => assert_eq!(error.status(), Some(302)),
        Failure::Network(error) => panic!("expected a refusal: {error}"),
    }
    assert_eq!(server.received().len(), 1);
}

#[test]
fn send_hides_the_purchase_token_when_the_answer_is_a_redirect() {
    // Arrange
    let server = LoopbackServer::start().unwrap();
    server.then(302, &[("Location", "https://evil.example/x")], b"");
    let transport = transport(&server);
    // Act
    let failure = transport
        .send(&request(Method::Get, TOKEN_URL))
        .unwrap_err();
    // Assert
    let text = refused(failure);
    assert!(text.contains("/tokens/"), "{text}");
    assert!(!text.contains("SECRET"), "{text}");
}

#[test]
fn send_hides_the_purchase_token_when_the_request_is_refused() {
    // Arrange
    let server = LoopbackServer::start().unwrap();
    let transport = transport(&server);
    let sneaky = request(Method::Get, TOKEN_URL).header("authorization", "Bearer other");
    // Act
    let failure = transport.send(&sneaky).unwrap_err();
    // Assert
    let text = refused(failure);
    assert!(text.contains("/tokens/"), "{text}");
    assert!(!text.contains("SECRET"), "{text}");
}

#[test]
fn send_returns_a_resume_incomplete_answer_when_google_sends_308_without_a_location() {
    // Arrange
    let server = LoopbackServer::start().unwrap();
    server.then(308, &[("Range", "bytes=0-99")], b"");
    let transport = transport(&server);
    let put = request(
        Method::Put,
        "https://androidpublisher.googleapis.com/upload/androidpublisher/v3/x?uploadType=resumable&upload_id=u1",
    );
    // Act
    let response = transport.send(&put).unwrap();
    // Assert
    assert_eq!(response.status, 308);
    assert_eq!(response.header("range"), Some("bytes=0-99"));
}

#[test]
fn send_is_refused_when_a_308_names_a_location() {
    // Arrange
    let server = LoopbackServer::start().unwrap();
    server.then(308, &[("Location", "https://evil.example/steal")], b"");
    let transport = transport(&server);
    // Act
    let failure = transport
        .send(&request(Method::Put, PUBLISHER))
        .unwrap_err();
    // Assert
    let text = refused(failure);
    assert!(text.contains("redirect to evil.example"), "{text}");
    assert!(text.contains("answered 308"), "{text}");
}

const IMAGE: &str = "https://lh3.googleusercontent.com/SECRETPATH/abc=s0";

#[test]
fn send_refuses_a_bearer_and_sends_nothing_when_the_host_is_an_image_host() {
    // Arrange
    let server = LoopbackServer::start().unwrap();
    let transport = transport(&server);
    // Act
    let failure = transport.send(&request(Method::Get, IMAGE)).unwrap_err();
    // Assert
    let text = refused(failure);
    assert!(
        text.contains("droidless sends no token to lh3.googleusercontent.com"),
        "{text}"
    );
    assert!(server.received().is_empty());
}

#[test]
fn send_names_only_the_host_when_an_image_host_answers_with_a_redirect() {
    // Arrange
    let server = LoopbackServer::start().unwrap();
    server.then(302, &[("Location", "https://evil.example/x")], b"");
    let transport = transport(&server);
    let bare = Request::new(Method::Get, Url::parse(IMAGE).unwrap());
    // Act
    let failure = transport.send(&bare).unwrap_err();
    // Assert
    let text = refused(failure);
    assert!(
        text.contains("GET lh3.googleusercontent.com answered 302"),
        "{text}"
    );
    assert!(!text.contains("SECRETPATH"), "{text}");
    assert_eq!(server.received().len(), 1);
}

#[test]
fn too_large_names_only_the_host_when_the_request_is_for_an_image_host() {
    // Arrange
    let image = Request::new(Method::Get, Url::parse(IMAGE).unwrap());
    let api = Request::new(Method::Get, Url::parse(PUBLISHER).unwrap());
    // Act
    let image_text = refused(too_large(&image));
    let api_text = refused(too_large(&api));
    // Assert
    assert!(
        image_text.starts_with("[account] GET lh3.googleusercontent.com answered more than 64 MiB"),
        "{image_text}"
    );
    assert!(!image_text.contains("SECRETPATH"), "{image_text}");
    assert!(api_text.contains("/androidpublisher/v3/x"), "{api_text}");
}
