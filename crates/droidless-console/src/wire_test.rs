use droidless_core::Stage;
use serde_json::{Value, json};

use super::*;

const PRIVACY: &str = "play.console.apps.api.appcontent.PrivacyPolicyPageStartupData";

/// A field's key: its number and wire type.
fn key(number: u8, wire: u8) -> u8 {
    (number << 3) | wire
}

/// A length-delimited field `number` holding `bytes` (shorter than 128).
fn delimited(number: u8, bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![key(number, 2), u8::try_from(bytes.len()).unwrap()];
    out.extend_from_slice(bytes);
    out
}

/// An answer holding an `Any` of `type_url` and `payload`, already in base64.
fn any(type_url: &str, payload: &str) -> Value {
    json!({"1": {"1": type_url, "2": payload}})
}

#[test]
fn varint_gives_the_last_value_of_the_field_when_it_is_repeated() {
    // Arrange: field 1 = 1, then 300 (two bytes); field 2 = 7.
    let bytes = [key(1, 0), 1, key(1, 0), 0xAC, 0x02, key(2, 0), 7];
    // Act
    let message = Message::parse(&bytes).unwrap();
    // Assert
    assert_eq!(message.varint(1), Some(300));
    assert_eq!(message.varint(2), Some(7));
    assert_eq!(message.varint(3), None);
}

#[test]
fn string_gives_the_text_when_the_field_is_utf8() {
    // Arrange
    let bytes = delimited(2, b"https://example.com/privacy");
    // Act
    let message = Message::parse(&bytes).unwrap();
    // Assert
    assert_eq!(
        message.string(2).unwrap().as_deref(),
        Some("https://example.com/privacy")
    );
    assert_eq!(message.string(1).unwrap(), None);
}

#[test]
fn string_is_a_console_shape_error_when_the_field_is_not_utf8() {
    // Arrange
    let bytes = delimited(2, &[0xFF, 0xFE]);
    let message = Message::parse(&bytes).unwrap();
    // Act
    let error = message.string(2).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(error.exit_code(), 25);
    assert_eq!(error.cause(), "field 2 of the message is not text");
}

#[test]
fn string_is_a_console_shape_error_when_the_field_is_a_varint() {
    // Arrange
    let bytes = [key(2, 0), 1];
    let message = Message::parse(&bytes).unwrap();
    // Act
    let error = message.string(2).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(error.cause(), "field 2 of the message is not text");
}

#[test]
fn message_parses_the_field_when_asked_for_a_message() {
    // Arrange: field 1 holds a message whose field 1 is 9.
    let bytes = delimited(1, &[key(1, 0), 9]);
    // Act
    let message = Message::parse(&bytes).unwrap();
    // Assert
    let inner = message.message(1).unwrap().unwrap();
    assert_eq!(inner.varint(1), Some(9));
    assert_eq!(message.message(2).unwrap(), None);
}

#[test]
fn messages_parses_every_occurrence_when_the_field_is_repeated() {
    // Arrange
    let mut bytes = delimited(4, &[key(1, 0), 1]);
    bytes.extend(delimited(4, &[key(1, 0), 2]));
    // Act
    let message = Message::parse(&bytes).unwrap();
    // Assert
    let values: Vec<Option<u64>> = message
        .messages(4)
        .unwrap()
        .iter()
        .map(|inner| inner.varint(1))
        .collect();
    assert_eq!(values, [Some(1), Some(2)]);
    assert!(message.messages(5).unwrap().is_empty());
}

#[test]
fn messages_is_a_console_shape_error_when_an_occurrence_is_not_a_message() {
    // Arrange: 0x0F is field 1 with wire type 7, which does not exist.
    let bytes = delimited(4, &[0x0F]);
    let message = Message::parse(&bytes).unwrap();
    // Act
    let error = message.messages(4).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(
        error.cause(),
        "field 4 of the message is not a message droidless can read"
    );
}

#[test]
fn strings_gives_every_occurrence_when_the_field_is_repeated() {
    // Arrange
    let mut bytes = delimited(7, b"AE");
    bytes.extend(delimited(7, b"US"));
    // Act
    let message = Message::parse(&bytes).unwrap();
    // Assert
    assert_eq!(message.strings(7).unwrap(), ["AE", "US"]);
}

#[test]
fn packed_varints_reads_the_packed_and_the_single_values_when_both_appear() {
    // Arrange: packed 1, 2, 300; then one more value, 4, on its own.
    let mut bytes = delimited(1, &[1, 2, 0xAC, 0x02]);
    bytes.extend([key(1, 0), 4]);
    // Act
    let message = Message::parse(&bytes).unwrap();
    // Assert
    assert_eq!(message.packed_varints(1).unwrap(), [1, 2, 300, 4]);
}

#[test]
fn packed_varints_is_a_console_shape_error_when_a_value_is_cut_short() {
    // Arrange: the packed run ends inside a two-byte value.
    let bytes = delimited(1, &[1, 0xAC]);
    let message = Message::parse(&bytes).unwrap();
    // Act
    let error = message.packed_varints(1).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(
        error.cause(),
        "field 1 of the message is not a list of numbers"
    );
}

#[test]
fn fixed_fields_are_skipped_when_the_message_has_them() {
    // Arrange: a fixed64 field 1 and a fixed32 field 2 before the varint field 3.
    let mut bytes = vec![key(1, 1), 1, 2, 3, 4, 5, 6, 7, 8, key(2, 5), 1, 2, 3, 4];
    bytes.extend([key(3, 0), 5]);
    // Act
    let message = Message::parse(&bytes).unwrap();
    // Assert
    assert_eq!(message.varint(3), Some(5));
    assert_eq!(message.varint(1), None);
}

#[test]
fn string_and_message_read_the_same_bytes_only_when_asked_for_each() {
    // Arrange: field 2 holds a message whose field 1 is "All ages"; its bytes are also UTF-8.
    let inner = delimited(1, b"All ages");
    let bytes = delimited(2, &inner);
    // Act
    let message = Message::parse(&bytes).unwrap();
    // Assert
    assert_eq!(
        message.string(2).unwrap().as_deref(),
        Some("\n\u{8}All ages")
    );
    let as_message = message.message(2).unwrap().unwrap();
    assert_eq!(as_message.string(1).unwrap().as_deref(), Some("All ages"));
}

#[test]
fn parse_is_a_console_shape_error_when_the_input_is_truncated() {
    // Arrange: a field of 10 bytes with 3 left.
    let bytes = [key(1, 2), 10, b'a', b'b', b'c'];
    // Act
    let error = Message::parse(&bytes).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(error.exit_code(), 25);
    assert_eq!(
        error.cause(),
        "the message is not a protobuf message droidless can read"
    );
}

#[test]
fn parse_is_a_console_shape_error_when_a_varint_is_cut_short() {
    // Arrange
    let bytes = [key(1, 0), 0x80];
    // Act
    let error = Message::parse(&bytes).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
}

#[test]
fn parse_is_a_console_shape_error_when_the_message_holds_a_group() {
    // Arrange: a start-group key (wire type 3), then its end (wire type 4).
    let bytes = [key(1, 3), key(1, 4)];
    // Act
    let error = Message::parse(&bytes).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
}

#[test]
fn parse_is_a_console_shape_error_when_the_field_number_is_zero() {
    // Arrange
    let bytes = [key(0, 0), 1];
    // Act
    let error = Message::parse(&bytes).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
}

#[test]
fn from_answer_reads_the_privacy_policy_url_when_the_answer_is_the_recorded_shape() {
    // Arrange
    let answer: Value =
        serde_json::from_str(include_str!("../fixtures/privacy-policy-startup-data.json")).unwrap();
    // Act
    let data = Any::from_answer(&answer, PRIVACY).unwrap();
    // Assert
    let url = data.message(1).unwrap().unwrap().string(1).unwrap();
    assert_eq!(url.as_deref(), Some("https://example.com/privacy"));
}

#[test]
fn from_answer_names_the_type_in_a_field_error_when_the_payload_is_read() {
    // Arrange: field 1 of the payload is a varint, not the message the privacy page holds.
    let answer = any(&format!("type.googleapis.com/{PRIVACY}"), "CAE=");
    let data = Any::from_answer(&answer, PRIVACY).unwrap();
    // Act
    let error = data.message(1).unwrap_err();
    // Assert
    assert_eq!(
        error.cause(),
        "field 1 of PrivacyPolicyPageStartupData is not a message droidless can read"
    );
}

#[test]
fn from_answer_is_a_console_shape_error_when_the_type_url_is_another() {
    // Arrange
    let answer = any(
        "type.googleapis.com/play.console.apps.api.appcontent.AdsDeclarationPageStartupData",
        "CAE=",
    );
    // Act
    let error = Any::from_answer(&answer, PRIVACY).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(error.exit_code(), 25);
    assert_eq!(
        error.cause(),
        format!("the Console's answer is not the {PRIVACY} droidless expects")
    );
    assert_eq!(
        error.fix(),
        Some(
            "the Console may have changed; run droidless live-check --web, and report it if it fails"
        )
    );
}

#[test]
fn from_answer_is_a_console_shape_error_when_the_payload_is_missing() {
    // Arrange
    let answer = json!({"1": {"1": format!("type.googleapis.com/{PRIVACY}")}});
    // Act
    let error = Any::from_answer(&answer, PRIVACY).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(
        error.cause(),
        format!("the Console's answer is not the {PRIVACY} droidless expects")
    );
}

#[test]
fn from_answer_is_a_console_shape_error_when_the_payload_is_not_base64() {
    // Arrange
    let answer = any(&format!("type.googleapis.com/{PRIVACY}"), "not base64!");
    // Act
    let error = Any::from_answer(&answer, PRIVACY).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(
        error.cause(),
        format!("the Console's answer is not the {PRIVACY} droidless expects")
    );
}

#[test]
fn from_answer_is_a_console_shape_error_when_the_payload_is_truncated() {
    // Arrange: a field of 10 bytes with 1 left, in base64.
    let answer = any(&format!("type.googleapis.com/{PRIVACY}"), "Cgph");
    // Act
    let error = Any::from_answer(&answer, PRIVACY).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(
        error.cause(),
        "PrivacyPolicyPageStartupData is not a protobuf message droidless can read"
    );
}

#[test]
fn numbers_lists_each_field_once_in_order_when_fields_repeat() {
    // Arrange: field 1, field 18 (bytes), field 1 again, then field 21.
    use crate::answers::{bytes as field, number, text};
    let bytes = [
        number(1, 1),
        text(18, "opaque"),
        number(1, 2),
        field(21, &number(1, 5)),
    ]
    .concat();
    let message = Message::parse(&bytes).unwrap();
    // Act
    let numbers = message.numbers();
    // Assert
    assert_eq!(numbers, [1, 18, 21]);
}
