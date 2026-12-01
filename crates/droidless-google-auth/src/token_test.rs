use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{Clock, Result, Secret};
use droidless_http::Response;
use droidless_testkit::FakeClock;

use super::*;

#[derive(Debug)]
struct Counting {
    asked: Arc<AtomicUsize>,
    clock: Arc<FakeClock>,
}

impl TokenSource for Counting {
    fn token(&self, _scopes: &[&str]) -> Result<AccessToken> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        Ok(AccessToken {
            token: Secret::from(String::from("t")),
            expires_at: self.clock.now() + Duration::from_secs(3600),
        })
    }

    fn identity(&self) -> Identity {
        Identity {
            kind: "access-token",
            identity: String::from("x"),
            key_id: None,
        }
    }
}

fn cached() -> (Cached, Arc<AtomicUsize>, Arc<FakeClock>) {
    let clock = Arc::new(FakeClock::at(
        UNIX_EPOCH + Duration::from_secs(1_796_040_000),
    ));
    let asked = Arc::new(AtomicUsize::new(0));
    let inner = Counting {
        asked: asked.clone(),
        clock: clock.clone(),
    };
    (Cached::new(Box::new(inner), clock.clone()), asked, clock)
}

fn answer(body: &str) -> Response {
    Response {
        status: 400,
        headers: Vec::new(),
        body: body.as_bytes().to_vec(),
    }
}

#[test]
fn cached_asks_once_when_the_same_scopes_are_wanted_twice() {
    // Arrange
    let (cached, asked, _clock) = cached();
    // Act
    cached.token(&["b", "a"]).unwrap();
    cached.token(&["a", "b"]).unwrap();
    // Assert
    assert_eq!(asked.load(Ordering::SeqCst), 1);
}

#[test]
fn cached_asks_again_when_other_scopes_are_wanted() {
    // Arrange
    let (cached, asked, _clock) = cached();
    // Act
    cached.token(&["a"]).unwrap();
    cached.token(&["b"]).unwrap();
    // Assert
    assert_eq!(asked.load(Ordering::SeqCst), 2);
}

#[test]
fn cached_asks_again_when_the_token_is_within_a_minute_of_its_end() {
    // Arrange
    let (cached, asked, clock) = cached();
    cached.token(&["a"]).unwrap();
    clock.advance(Duration::from_secs(3539));
    cached.token(&["a"]).unwrap();
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    // Act
    clock.advance(Duration::from_secs(2));
    cached.token(&["a"]).unwrap();
    // Assert
    assert_eq!(asked.load(Ordering::SeqCst), 2);
}

#[test]
fn cached_asks_again_when_it_was_told_to_forget() {
    // Arrange
    let (cached, asked, _clock) = cached();
    cached.token(&["a"]).unwrap();
    // Act
    cached.forget();
    cached.token(&["a"]).unwrap();
    // Assert
    assert_eq!(asked.load(Ordering::SeqCst), 2);
}

#[test]
fn cached_names_the_same_identity_as_the_source_when_asked() {
    // Arrange
    let (cached, _asked, _clock) = cached();
    // Act / Assert
    assert_eq!(cached.identity().identity, "x");
    assert_eq!(cached.quota_project(), None);
}

#[test]
fn oauth_refusal_shows_the_error_and_its_description_when_both_are_there() {
    // Arrange
    let response = answer(r#"{"error":"invalid_grant","error_description":"Bad.","x":"LEAK"}"#);
    // Act / Assert
    assert_eq!(oauth_refusal(&response), "invalid_grant: Bad.");
}

#[test]
fn oauth_refusal_shows_the_error_alone_when_there_is_no_description() {
    // Arrange / Act / Assert
    assert_eq!(
        oauth_refusal(&answer(r#"{"error":"invalid_client"}"#)),
        "invalid_client"
    );
}

#[test]
fn oauth_refusal_is_empty_when_the_answer_has_no_oauth_shape() {
    // Arrange / Act / Assert
    assert_eq!(oauth_refusal(&answer("<html>LEAK</html>")), "");
    assert_eq!(
        oauth_refusal(&answer(r#"{"error":{"message":"LEAK"}}"#)),
        ""
    );
    assert_eq!(oauth_refusal(&answer(r#"{"other":1}"#)), "");
}

#[test]
fn oauth_refusal_is_cut_at_two_hundred_characters_when_the_description_is_long() {
    // Arrange
    let long = "é".repeat(500);
    let response = answer(&format!(r#"{{"error":"e","error_description":"{long}"}}"#));
    // Act
    let text = oauth_refusal(&response);
    // Assert
    assert_eq!(text.chars().count(), 200);
}

#[test]
fn oauth_refusal_is_one_line_without_a_dash_when_the_description_has_both() {
    // Arrange
    let response =
        answer(r#"{"error":"invalid_grant","error_description":"Token expired.\n — Log in."}"#);
    // Act
    let shown = oauth_refusal(&response);
    // Assert
    assert_eq!(shown, "invalid_grant: Token expired.; Log in.");
}
