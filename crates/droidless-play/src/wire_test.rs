use droidless_core::Secret;
use serde::Serialize;

use super::*;

// The enum is reachable only from this test module.
#[allow(unreachable_pub)]
mod listed {
    crate::wire_enum!(Status {
        Draft = "draft",
        InProgress = "inProgress",
    });
}
use listed::Status;

#[derive(Serialize)]
struct Body {
    #[serde(serialize_with = "reveal")]
    token: Option<Secret>,
    #[serde(serialize_with = "reveal_all")]
    tokens: Option<Vec<Secret>>,
}

#[test]
fn wire_enum_round_trips_an_unlisted_value_when_google_sends_a_new_one() {
    // Arrange
    let json = "\"paused\"";
    // Act
    let parsed: Status = serde_json::from_str(json).unwrap();
    let written = serde_json::to_string(&parsed).unwrap();
    // Assert
    assert_eq!(parsed, Status::Unlisted("paused".to_string()));
    assert_eq!(written, json);
    assert_eq!(parsed.as_str(), "paused");
    assert_eq!(parsed.to_string(), "paused");
}

#[test]
fn wire_enum_lists_its_wire_values_when_asked() {
    // Arrange / Act
    let listed = Status::VALUES;
    let parsed = Status::parse("inProgress");
    // Assert
    assert_eq!(listed, &["draft", "inProgress"]);
    assert_eq!(parsed, Status::InProgress);
    assert_eq!(Status::Draft.as_str(), "draft");
    assert_eq!(
        serde_json::to_string(&Status::InProgress).unwrap(),
        "\"inProgress\""
    );
}

#[test]
fn reveal_writes_the_secret_when_a_body_is_serialized() {
    // Arrange
    let body = Body {
        token: Some(Secret::from("s3cret".to_string())),
        tokens: None,
    };
    // Act
    let json = serde_json::to_value(&body).unwrap();
    // Assert
    assert_eq!(json["token"], "s3cret");
    assert!(json["tokens"].is_null());
}

#[test]
fn reveal_all_writes_every_secret_when_a_body_is_serialized() {
    // Arrange
    let body = Body {
        token: None,
        tokens: Some(vec![
            Secret::from("a".to_string()),
            Secret::from("b".to_string()),
        ]),
    };
    // Act
    let json = serde_json::to_value(&body).unwrap();
    // Assert
    assert_eq!(json["tokens"], serde_json::json!(["a", "b"]));
    assert!(json["token"].is_null());
}
