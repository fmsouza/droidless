//! Writes the binary protobuf of a `:startupData` answer, for the operations' tests.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

/// `value` as a varint.
pub(crate) fn varint(mut value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let low = u8::try_from(value & 0x7F).unwrap();
        value >>= 7;
        if value == 0 {
            out.push(low);
            return out;
        }
        out.push(low | 0x80);
    }
}

/// Varint field `field` holding `value`.
pub(crate) fn number(field: u64, value: u64) -> Vec<u8> {
    let mut out = varint(field << 3);
    out.extend(varint(value));
    out
}

/// Length-delimited field `field` holding `inner`: a message, text or packed numbers.
pub(crate) fn bytes(field: u64, inner: &[u8]) -> Vec<u8> {
    let mut out = varint((field << 3) | 2);
    out.extend(varint(u64::try_from(inner.len()).unwrap()));
    out.extend_from_slice(inner);
    out
}

/// Field `field` holding `text`.
pub(crate) fn text(field: u64, text: &str) -> Vec<u8> {
    bytes(field, text.as_bytes())
}

/// Field `field` holding `values`, packed.
pub(crate) fn packed(field: u64, values: &[u64]) -> Vec<u8> {
    let inner: Vec<u8> = values.iter().flat_map(|value| varint(*value)).collect();
    bytes(field, &inner)
}

/// The read's answer: an `Any` of `type_name` holding `payload`.
pub(crate) fn answer(type_name: &str, payload: &[u8]) -> Value {
    json!({"1": {"1": format!("type.googleapis.com/{type_name}"), "2": STANDARD.encode(payload)}})
}
