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

    /// Takes over a buffer that is already wiped on drop.
    pub(crate) fn from_zeroizing(bytes: Zeroizing<Vec<u8>>) -> Self {
        Self(bytes)
    }

    /// The raw bytes. Call this only where the credential is actually used.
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

/// The words that make a variable name look like it holds a secret, upper-case.
const SECRET_NAME_WORDS: [&str; 12] = [
    "SECRET",
    "PASSWORD",
    "PASSWD",
    "PASSPHRASE",
    "TOKEN",
    "COOKIE",
    "KEY",
    "KEYSTORE",
    "CREDENTIAL",
    "CREDENTIALS",
    "PRIVATE",
    "AUTH",
];

/// Whether an environment variable's name looks like it holds a secret: split on `_` and `-`,
/// any word, compared without regard to case, is one of `SECRET_NAME_WORDS`. `MAPS_API_KEY` and
/// `db-password` do; `KEYBOARD_LAYOUT` and `MONKEY` do not, as only whole words count.
///
/// It is broader on purpose than `droidless-http`'s `SECRET_WORDS` and lanekeep's `secret-fields`
/// rule, and is kept apart from them: those two decide which JSON keys and Rust fields must be
/// redacted, by the word a name ends in, and must stay narrow enough that `token_uri` or
/// `private_key_id` are left readable. This one decides which names a user may hand a build in
/// `env:`, where a false alarm costs a rename and a miss leaks a secret into every tool: any whole
/// word counts wherever it stands, and `KEY` and `AUTH` alone are enough. Do not merge the three.
#[must_use]
pub fn looks_secret_name(name: &str) -> bool {
    name.split(['_', '-']).any(|word| {
        SECRET_NAME_WORDS
            .iter()
            .any(|secret| secret.eq_ignore_ascii_case(word))
    })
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
