use droidless_core::{Error, Stage};
use serde_json::json;

use super::*;
use crate::testing::ScriptedTransport;
use crate::{Method, Transport, Url};

fn first() -> Request {
    Request::new(
        Method::Get,
        Url::parse("https://androidpublisher.googleapis.com/androidpublisher/v3/applications/a/reviews?x=1")
            .unwrap(),
    )
}

#[test]
fn pages_follows_the_token_and_keeps_the_order_when_there_are_three_pages() {
    // Arrange
    let transport = ScriptedTransport::new();
    transport.then_json(200, json!({"n": 1, "nextPageToken": "t2"}));
    transport.then_json(200, json!({"n": 2, "nextPageToken": "t3"}));
    transport.then_json(200, json!({"n": 3, "nextPageToken": ""}));
    // Act
    let pages = pages(
        &mut |request| transport.send(request).map_err(Error::from),
        &first(),
        1000,
    )
    .unwrap();
    // Assert
    let numbers: Vec<_> = pages.iter().map(|page| page["n"].clone()).collect();
    assert_eq!(numbers, vec![json!(1), json!(2), json!(3)]);
    let sent = transport.sent();
    assert_eq!(sent.len(), 3);
    assert_eq!(sent[0].url.query(), Some("x=1"));
    assert_eq!(sent[1].url.query(), Some("x=1&pageToken=t2"));
    assert_eq!(sent[2].url.query(), Some("x=1&pageToken=t3"));
}

#[test]
fn pages_is_an_account_error_when_the_token_repeats() {
    // Arrange
    let transport = ScriptedTransport::new();
    transport.then_json(200, json!({"nextPageToken": "t2"}));
    transport.then_json(200, json!({"nextPageToken": "t2"}));
    // Act
    let error = pages(
        &mut |request| transport.send(request).map_err(Error::from),
        &first(),
        1000,
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Account);
    assert_eq!(
        error.to_string(),
        "[account] /androidpublisher/v3/applications/a/reviews did not stop paging after 2 pages — run it again, and report it if it happens again"
    );
}

#[test]
fn pages_is_an_account_error_when_there_are_more_pages_than_the_limit() {
    // Arrange
    let transport = ScriptedTransport::new();
    transport.then_json(200, json!({"nextPageToken": "a"}));
    transport.then_json(200, json!({"nextPageToken": "b"}));
    transport.then_json(200, json!({"nextPageToken": "c"}));
    // Act
    let error = pages(
        &mut |request| transport.send(request).map_err(Error::from),
        &first(),
        2,
    )
    .unwrap_err();
    // Assert
    assert!(
        error
            .to_string()
            .contains("did not stop paging after 2 pages"),
        "{error}"
    );
    assert_eq!(transport.sent().len(), 2);
}

#[test]
fn pages_is_the_api_error_when_a_page_is_refused() {
    // Arrange
    let transport = ScriptedTransport::new();
    transport.then_json(200, json!({"nextPageToken": "t2"}));
    transport.then_json(
        404,
        json!({"error": {"code": 404, "message": "gone", "status": "NOT_FOUND"}}),
    );
    // Act
    let error = pages(
        &mut |request| transport.send(request).map_err(Error::from),
        &first(),
        1000,
    )
    .unwrap_err();
    // Assert
    assert!(
        error.to_string().contains("answered 404 NOT_FOUND: gone"),
        "{error}"
    );
}

#[test]
fn pages_by_follows_the_nested_token_when_the_answer_uses_token_pagination() {
    // Arrange
    let transport = ScriptedTransport::new();
    transport.then_json(
        200,
        json!({"n": 1, "tokenPagination": {"nextPageToken": "t2"}}),
    );
    transport.then_json(200, json!({"n": 2, "tokenPagination": {}}));
    // Act
    let pages = pages_by(
        &mut |request| transport.send(request).map_err(Error::from),
        &first(),
        1000,
        Paging::TokenPagination,
    )
    .unwrap();
    // Assert
    let numbers: Vec<_> = pages.iter().map(|page| page["n"].clone()).collect();
    assert_eq!(numbers, vec![json!(1), json!(2)]);
    let sent = transport.sent();
    assert_eq!(sent[1].url.query(), Some("x=1&token=t2"));
}
