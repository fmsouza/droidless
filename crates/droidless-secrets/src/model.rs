//! The secret model: entry names, kinds, metadata, adapters and a store's status.

use std::collections::BTreeMap;

use droidless_core::{Error, Result, Stage};
use serde::Deserialize;

const BASE_MAX: usize = 128;
const DEVELOPER_MAX: usize = 32;

/// The name an entry is kept under: `NAME`, or `NAME@<developerId>` for one developer account.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntryName(String);

impl EntryName {
    /// Parses `NAME` or `NAME@<developerId>`.
    pub fn parse(text: &str) -> Result<Self> {
        let (base, developer) = match text.split_once('@') {
            Some((base, developer)) => (base, Some(developer)),
            None => (text, None),
        };
        Self::of(base, developer).map_err(|_| not_a_name(text))
    }

    /// Builds a name from its parts, under the same rules as `parse`.
    pub fn of(base: &str, developer: Option<&str>) -> Result<Self> {
        let base_ok = base.len() <= BASE_MAX
            && base.chars().next().is_some_and(is_leading)
            && base.chars().all(is_name_char);
        let developer_ok = developer.is_none_or(|d| {
            !d.is_empty() && d.len() <= DEVELOPER_MAX && d.chars().all(|c| c.is_ascii_digit())
        });
        if !base_ok || !developer_ok {
            let shown = developer.map_or_else(|| base.to_string(), |d| format!("{base}@{d}"));
            return Err(not_a_name(&shown));
        }
        Ok(Self(match developer {
            Some(d) => format!("{base}@{d}"),
            None => base.to_string(),
        }))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn base(&self) -> &str {
        self.0.split_once('@').map_or(&self.0, |(base, _)| base)
    }

    #[must_use]
    pub fn developer(&self) -> Option<&str> {
        self.0.split_once('@').map(|(_, developer)| developer)
    }
}

fn is_leading(c: char) -> bool {
    c.is_ascii_uppercase() || c.is_ascii_digit()
}

fn is_name_char(c: char) -> bool {
    is_leading(c) || matches!(c, '.' | '_' | '-')
}

fn not_a_name(text: &str) -> Error {
    Error::new(Stage::Usage, format!("\"{text}\" is not an entry name"))
        .with_fix("use upper-case letters, digits, . _ - and an optional @<developer id>")
}

/// What an entry holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    ServiceAccount,
    UploadKey,
    GoogleSession,
    Password,
    Generic,
}

impl Kind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ServiceAccount => "service-account",
            Self::UploadKey => "upload-key",
            Self::GoogleSession => "google-session",
            Self::Password => "password",
            Self::Generic => "generic",
        }
    }

    #[must_use]
    pub fn from_label(label: &str) -> Option<Self> {
        [
            Self::ServiceAccount,
            Self::UploadKey,
            Self::GoogleSession,
            Self::Password,
            Self::Generic,
        ]
        .into_iter()
        .find(|kind| kind.label() == label)
    }

    /// The kind a base name implies.
    #[must_use]
    pub fn for_name(base: &str) -> Self {
        match base {
            "DROIDLESS_SERVICE_ACCOUNT" => Self::ServiceAccount,
            "DROIDLESS_UPLOAD_KEYSTORE" => Self::UploadKey,
            _ if base.contains("PASSWORD") => Self::Password,
            _ => Self::Generic,
        }
    }
}

/// What is known about an entry without opening its secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Metadata {
    pub kind: Kind,
    pub developer: Option<String>,
    /// Seconds since the Unix epoch.
    pub created: u64,
    pub expires: Option<u64>,
    pub fields: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Description {
    created: u64,
    developer: Option<String>,
    expires: Option<u64>,
    fields: BTreeMap<String, String>,
    kind: String,
}

impl Metadata {
    /// The string every adapter keeps beside the value: compact JSON, keys sorted, nothing omitted.
    #[must_use]
    pub fn describe(&self) -> String {
        serde_json::json!({
            "created": self.created,
            "developer": self.developer,
            "expires": self.expires,
            "fields": self.fields,
            "kind": self.kind.label(),
        })
        .to_string()
    }

    /// Reads what `describe` wrote; an unknown key or kind is refused.
    pub fn from_description(text: &str) -> Result<Self> {
        let bad = |why: String| {
            Error::new(
                Stage::Config,
                format!("an entry's description is not valid: {why}"),
            )
            .with_fix("remove the entry and store it again")
        };
        let parsed: Description = serde_json::from_str(text).map_err(|e| bad(e.to_string()))?;
        let kind = Kind::from_label(&parsed.kind)
            .ok_or_else(|| bad(format!("unknown kind \"{}\"", parsed.kind)))?;
        Ok(Self {
            kind,
            developer: parsed.developer,
            created: parsed.created,
            expires: parsed.expires,
            fields: parsed.fields,
        })
    }
}

/// A named entry and its metadata; the secret is kept apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: EntryName,
    pub metadata: Metadata,
}

/// The kinds of secret store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Adapter {
    Keychain,
    CredentialManager,
    SecretService,
    Vault,
    Helper,
}

impl Adapter {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Keychain => "keychain",
            Self::CredentialManager => "credential-manager",
            Self::SecretService => "secret-service",
            Self::Vault => "vault",
            Self::Helper => "helper",
        }
    }

    #[must_use]
    pub fn from_label(label: &str) -> Option<Self> {
        [
            Self::Keychain,
            Self::CredentialManager,
            Self::SecretService,
            Self::Vault,
            Self::Helper,
        ]
        .into_iter()
        .find(|adapter| adapter.label() == label)
    }

    /// Whether the operating system provides the store.
    #[must_use]
    pub const fn is_system(self) -> bool {
        matches!(
            self,
            Self::Keychain | Self::CredentialManager | Self::SecretService
        )
    }
}

/// What `status` reports about a store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreStatus {
    pub adapter: Adapter,
    pub location: String,
    pub available: bool,
    pub locked: Option<bool>,
    pub entries: usize,
    pub detail: String,
}

#[cfg(test)]
#[path = "model_test.rs"]
mod tests;
