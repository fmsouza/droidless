//! `Secret`: the type every credential is held in. It never prints its bytes.

use std::fmt;

use serde::de::{self, Deserialize, Deserializer, Visitor};
use zeroize::Zeroizing;

/// Credential bytes that are wiped on drop and redacted in `Debug` and `Display`.
///
/// It implements neither `Serialize` nor `PartialEq`, on purpose. It does implement `Deserialize`,
/// from a string or bytes, so a key file parsed with `serde_json::from_slice(secret.expose())`
/// never holds the private key in a plain `String`.
#[derive(Clone)]
pub struct Secret(Zeroizing<Vec<u8>>);

impl Secret {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(Zeroizing::new(bytes))
    }

    /// The raw bytes. Call this only where the credential is actually used.
    /// Takes over a buffer that is already wiped on drop.
    pub(crate) fn from_zeroizing(bytes: Zeroizing<Vec<u8>>) -> Self {
        Self(bytes)
    }

    pub fn expose(&self) -> &[u8] {
        &self.0
    }
}

impl From<String> for Secret {
    fn from(value: String) -> Self {
        Self::new(value.into_bytes())
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

impl fmt::Display for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

struct SecretVisitor;

impl Visitor<'_> for SecretVisitor {
    type Value = Secret;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a string or bytes")
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Secret, E> {
        Ok(Secret::new(value.as_bytes().to_vec()))
    }

    fn visit_string<E: de::Error>(self, value: String) -> Result<Secret, E> {
        // The owned string's buffer becomes the secret's, so it is wiped on drop.
        Ok(Secret::from(value))
    }

    fn visit_bytes<E: de::Error>(self, value: &[u8]) -> Result<Secret, E> {
        Ok(Secret::new(value.to_vec()))
    }

    fn visit_byte_buf<E: de::Error>(self, value: Vec<u8>) -> Result<Secret, E> {
        Ok(Secret::new(value))
    }
}

impl<'de> Deserialize<'de> for Secret {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(SecretVisitor)
    }
}

#[cfg(test)]
#[path = "secret_test.rs"]
mod tests;
