//! What the generated types are written with: secrets that serialize, and enums that keep a value
//! Google adds later.

use droidless_core::Secret;
use serde::Serializer;

/// Writes a secret-named string field in a request body.
pub fn reveal<S: Serializer>(
    secret: &Option<Secret>,
    serializer: S,
) -> core::result::Result<S::Ok, S::Error> {
    match secret {
        Some(secret) => serializer.serialize_str(&String::from_utf8_lossy(secret.expose())),
        None => serializer.serialize_none(),
    }
}

/// Writes a secret-named array of strings in a request body.
pub fn reveal_all<S: Serializer>(
    secrets: &Option<Vec<Secret>>,
    serializer: S,
) -> core::result::Result<S::Ok, S::Error> {
    match secrets {
        Some(secrets) => serializer.collect_seq(
            secrets
                .iter()
                .map(|secret| String::from_utf8_lossy(secret.expose())),
        ),
        None => serializer.serialize_none(),
    }
}

/// An enum of wire values plus `Unlisted(String)` for one the pin does not list, with `as_str`,
/// `parse` (never fails), `VALUES`, `Display`, `Serialize` and `Deserialize`.
#[macro_export]
#[doc(hidden)]
macro_rules! wire_enum {
    ($name:ident { $($variant:ident = $value:literal),* $(,)? }) => {
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub enum $name {
            $($variant,)*
            /// A value Google sent that the pin does not list.
            Unlisted(String),
        }

        impl $name {
            /// Every value the pin lists, in order.
            pub const VALUES: &'static [&'static str] = &[$($value),*];

            #[must_use]
            pub fn as_str(&self) -> &str {
                match self {
                    $(Self::$variant => $value,)*
                    Self::Unlisted(value) => value,
                }
            }

            #[must_use]
            pub fn parse(value: &str) -> Self {
                match value {
                    $($value => Self::$variant,)*
                    other => Self::Unlisted(other.to_string()),
                }
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl ::serde::Serialize for $name {
            fn serialize<S: ::serde::Serializer>(
                &self,
                serializer: S,
            ) -> ::core::result::Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        impl<'de> ::serde::Deserialize<'de> for $name {
            fn deserialize<D: ::serde::Deserializer<'de>>(
                deserializer: D,
            ) -> ::core::result::Result<Self, D::Error> {
                let value = <String as ::serde::Deserialize>::deserialize(deserializer)?;
                Ok(Self::parse(&value))
            }
        }
    };
}

#[cfg(test)]
#[path = "wire_test.rs"]
mod tests;
