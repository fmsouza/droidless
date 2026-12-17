//! A schema-less reader of binary protobuf: the page data of the Console's `:startupData` reads,
//! which answer a `google.protobuf.Any` whose payload is binary, not protobuf-JSON.
//!
//! Without the schema a length-delimited field cannot be told apart: text such as a URL may also
//! parse as a message. So a field stays raw bytes until the read names the type it expects there,
//! and a field that is not of that type is exit 25, as is a payload that is not protobuf at all.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use droidless_core::{Error, Result, Stage};
use serde_json::Value;

use crate::rpc::CONSOLE_FIX;

/// What a type URL starts with.
const TYPE_PREFIX: &str = "type.googleapis.com/";

/// The highest field number protobuf allows.
const MAX_FIELD: u64 = (1 << 29) - 1;

/// A `google.protobuf.Any` in the Console's protobuf-JSON: `{"1": {"1": type URL, "2": base64}}`.
#[derive(Debug)]
pub struct Any;

impl Any {
    /// The payload of the `Any` in `answer`, parsed as a message of `expected_type` (the full
    /// name, without `type.googleapis.com/`).
    ///
    /// # Errors
    ///
    /// Fails in the `web` stage (exit 25) when the answer holds another type, has no payload or
    /// one that is not base64, or one that is not a protobuf message.
    pub fn from_answer(answer: &Value, expected_type: &str) -> Result<Message> {
        let any = answer.get("1");
        let type_url = any.and_then(|any| any.get("1")).and_then(Value::as_str);
        let payload = any.and_then(|any| any.get("2")).and_then(Value::as_str);
        let expected =
            type_url.and_then(|url| url.strip_prefix(TYPE_PREFIX)) == Some(expected_type);
        let bytes = payload.and_then(|payload| STANDARD.decode(payload).ok());
        let (true, Some(bytes)) = (expected, bytes) else {
            return Err(shape(format!(
                "the Console's answer is not the {expected_type} droidless expects"
            )));
        };
        let name = expected_type
            .rsplit('.')
            .next()
            .unwrap_or(expected_type)
            .to_owned();
        Message::parse_at(&bytes, Some(name), Vec::new())
    }
}

/// One field's value as it came on the wire.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Field {
    Varint(u64),
    /// A fixed 32- or 64-bit value, which no read asks for yet.
    Fixed,
    Bytes(Vec<u8>),
}

/// A protobuf message read without its schema: its fields by number, in order, a repeated field
/// kept once per occurrence. A length-delimited field is read as text, a message or packed
/// numbers only when asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// The message type's short name, when the read named it.
    name: Option<String>,
    /// The field numbers from the top message down to this one.
    at: Vec<u32>,
    fields: Vec<(u32, Field)>,
}

impl Message {
    /// Parses `bytes` as a message: wire types 0, 1, 2 and 5.
    ///
    /// # Errors
    ///
    /// Fails in the `web` stage (exit 25) when the input is cut short, holds a group (wire
    /// types 3 and 4) or an unknown wire type, or a field numbered 0 or above 2^29 - 1.
    pub fn parse(bytes: &[u8]) -> Result<Message> {
        Self::parse_at(bytes, None, Vec::new())
    }

    fn parse_at(bytes: &[u8], name: Option<String>, at: Vec<u32>) -> Result<Message> {
        let mut message = Message {
            name,
            at,
            fields: Vec::new(),
        };
        match parse_fields(bytes) {
            Some(fields) => {
                message.fields = fields;
                Ok(message)
            }
            None if message.at.is_empty() => Err(shape(format!(
                "{} is not a protobuf message droidless can read",
                message.subject()
            ))),
            None => Err(shape(format!(
                "{} is not a message droidless can read",
                message.own_reference()
            ))),
        }
    }

    /// The last value of varint field `n`, if it has one.
    #[must_use]
    pub fn varint(&self, n: u32) -> Option<u64> {
        self.occurrences(n).rev().find_map(|field| match field {
            Field::Varint(value) => Some(*value),
            _ => None,
        })
    }

    /// The last occurrence of field `n` as text.
    ///
    /// # Errors
    ///
    /// Fails in the `web` stage (exit 25) when it is not length-delimited or not UTF-8.
    pub fn string(&self, n: u32) -> Result<Option<String>> {
        self.last(n).map(|field| self.text(n, field)).transpose()
    }

    /// Every occurrence of field `n` as text.
    ///
    /// # Errors
    ///
    /// As [`string`](Self::string), for any occurrence.
    pub fn strings(&self, n: u32) -> Result<Vec<String>> {
        self.occurrences(n)
            .map(|field| self.text(n, field))
            .collect()
    }

    /// The last occurrence of field `n` as a message.
    ///
    /// # Errors
    ///
    /// Fails in the `web` stage (exit 25) when it is not length-delimited or not a message.
    pub fn message(&self, n: u32) -> Result<Option<Message>> {
        self.last(n).map(|field| self.nested(n, field)).transpose()
    }

    /// Every occurrence of field `n` as a message.
    ///
    /// # Errors
    ///
    /// As [`message`](Self::message), for any occurrence.
    pub fn messages(&self, n: u32) -> Result<Vec<Message>> {
        self.occurrences(n)
            .map(|field| self.nested(n, field))
            .collect()
    }

    /// The numbers of field `n`, packed or one per occurrence, in order.
    ///
    /// # Errors
    ///
    /// Fails in the `web` stage (exit 25) when an occurrence is fixed-width or a packed run is
    /// not whole varints.
    pub fn packed_varints(&self, n: u32) -> Result<Vec<u64>> {
        let mut values = Vec::new();
        for field in self.occurrences(n) {
            match field {
                Field::Varint(value) => values.push(*value),
                Field::Bytes(bytes) => {
                    let mut rest = bytes.as_slice();
                    while !rest.is_empty() {
                        let value =
                            varint(&mut rest).ok_or_else(|| self.not(n, "a list of numbers"))?;
                        values.push(value);
                    }
                }
                Field::Fixed => return Err(self.not(n, "a list of numbers")),
            }
        }
        Ok(values)
    }

    /// The numbers of the fields the message holds, each once, in the order they first come:
    /// what a read checks against the fields it knows, without reading any field's value.
    #[must_use]
    pub fn numbers(&self) -> Vec<u32> {
        let mut numbers: Vec<u32> = Vec::new();
        for (number, _) in &self.fields {
            if !numbers.contains(number) {
                numbers.push(*number);
            }
        }
        numbers
    }

    fn occurrences(&self, n: u32) -> impl DoubleEndedIterator<Item = &Field> {
        self.fields
            .iter()
            .filter(move |(number, _)| *number == n)
            .map(|(_, field)| field)
    }

    fn last(&self, n: u32) -> Option<&Field> {
        self.occurrences(n).next_back()
    }

    fn text(&self, n: u32, field: &Field) -> Result<String> {
        match field {
            Field::Bytes(bytes) => {
                String::from_utf8(bytes.clone()).map_err(|_| self.not(n, "text"))
            }
            _ => Err(self.not(n, "text")),
        }
    }

    fn nested(&self, n: u32, field: &Field) -> Result<Message> {
        let mut at = self.at.clone();
        at.push(n);
        match field {
            Field::Bytes(bytes) => Self::parse_at(bytes, self.name.clone(), at),
            _ => Err(self.not(n, "a message droidless can read")),
        }
    }

    /// The top message's name, or "the message".
    fn subject(&self) -> String {
        self.name
            .clone()
            .unwrap_or_else(|| String::from("the message"))
    }

    /// "field 1.2 of X" for field `n` of this message.
    fn reference(&self, n: u32) -> String {
        let path: Vec<String> = self
            .at
            .iter()
            .chain(std::iter::once(&n))
            .map(u32::to_string)
            .collect();
        format!("field {} of {}", path.join("."), self.subject())
    }

    /// "field 1.2 of X" for this message, as a field of its parent.
    fn own_reference(&self) -> String {
        let path: Vec<String> = self.at.iter().map(u32::to_string).collect();
        format!("field {} of {}", path.join("."), self.subject())
    }

    fn not(&self, n: u32, what: &str) -> Error {
        shape(format!("{} is not {what}", self.reference(n)))
    }
}

/// The fields of `bytes`, or `None` when it is not a message droidless reads.
fn parse_fields(mut bytes: &[u8]) -> Option<Vec<(u32, Field)>> {
    let mut fields = Vec::new();
    while !bytes.is_empty() {
        let key = varint(&mut bytes)?;
        let number = key >> 3;
        if number == 0 || number > MAX_FIELD {
            return None;
        }
        let number = u32::try_from(number).ok()?;
        let field = match key & 7 {
            0 => Field::Varint(varint(&mut bytes)?),
            1 => {
                take(&mut bytes, 8)?;
                Field::Fixed
            }
            2 => {
                let len = usize::try_from(varint(&mut bytes)?).ok()?;
                Field::Bytes(take(&mut bytes, len)?.to_vec())
            }
            5 => {
                take(&mut bytes, 4)?;
                Field::Fixed
            }
            // Groups (3, 4) are not read; 6 and 7 are not wire types.
            _ => return None,
        };
        fields.push((number, field));
    }
    Some(fields)
}

/// Reads a varint off the front of `bytes`; `None` when it is cut short or longer than 64 bits.
fn varint(bytes: &mut &[u8]) -> Option<u64> {
    let mut value: u64 = 0;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = bytes.split_first()?;
        *bytes = rest;
        let low = u64::from(byte & 0x7F);
        if shift == 63 && low > 1 {
            return None;
        }
        value |= low << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

/// Takes `len` bytes off the front of `bytes`; `None` when fewer are left.
fn take<'a>(bytes: &mut &'a [u8], len: usize) -> Option<&'a [u8]> {
    let (taken, rest) = bytes.split_at_checked(len)?;
    *bytes = rest;
    Some(taken)
}

fn shape(cause: String) -> Error {
    Error::new(Stage::ConsoleShape, cause).with_fix(CONSOLE_FIX)
}

#[cfg(test)]
#[path = "wire_test.rs"]
mod tests;
