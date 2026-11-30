//! The vault file: one JSON document whose entries are sealed and whose unknown keys are kept.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use droidless_core::{Error, Result, Stage, render_json};
use droidless_secrets::{Entry, EntryName, Metadata};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::crypto::{KdfParams, kdf_out_of_range};

const ID_DIGITS: usize = 32;
const SALT_RANGE: std::ops::RangeInclusive<usize> = 16..=64;

/// A parsed vault file. Its header has been checked: the format, the id and the key derivation
/// parameters; nothing has been decrypted.
#[derive(Debug, Clone, PartialEq)]
pub struct VaultFile {
    pub(crate) doc: Document,
}

/// The JSON document. `unknown` holds the keys a newer droidless wrote, so they are written back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Document {
    pub(crate) entries: Vec<StoredEntry>,
    pub(crate) format: String,
    pub(crate) id: String,
    pub(crate) kdf: StoredKdf,
    pub(crate) key_check: String,
    pub(crate) minimum_reader_version: u32,
    pub(crate) version: u32,
    pub(crate) wrapped_key: String,
    #[serde(flatten)]
    pub(crate) unknown: Map<String, Value>,
}

/// The key derivation parameters as written. The numbers are wide so that any out-of-range value
/// is reported as one, not as a malformed file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct StoredKdf {
    pub(crate) algorithm: String,
    #[serde(rename = "logN")]
    pub(crate) log_n: u64,
    pub(crate) p: u64,
    pub(crate) r: u64,
    pub(crate) salt: String,
    #[serde(flatten)]
    pub(crate) unknown: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct StoredEntry {
    pub(crate) format: u32,
    pub(crate) metadata: String,
    pub(crate) name: String,
    pub(crate) sealed: String,
    #[serde(flatten)]
    pub(crate) unknown: Map<String, Value>,
}

impl VaultFile {
    pub const FORMAT: &'static str = "droidless-vault";
    pub const VERSION: u32 = 1;

    /// Reads a vault file and checks its header, the key derivation parameters included, so that
    /// nothing is derived from parameters out of range.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let doc: Document = serde_json::from_slice(bytes).map_err(|e| {
            not_a_vault(&format!(
                "the secret store is not a droidless vault file (line {}, column {})",
                e.line(),
                e.column()
            ))
        })?;
        if doc.format != Self::FORMAT || !is_id(&doc.id) {
            return Err(not_a_vault(
                "the secret store is not a droidless vault file",
            ));
        }
        doc.kdf.params()?;
        Ok(Self { doc })
    }

    /// The file's text: keys sorted, two-space indent, a final newline.
    pub fn render(&self) -> Result<String> {
        render_json(&self.doc)
    }

    #[must_use]
    pub fn id(&self) -> &str {
        &self.doc.id
    }

    /// Whether this droidless may write the file: no newer reader is required.
    #[must_use]
    pub fn writable(&self) -> bool {
        self.doc.minimum_reader_version <= Self::VERSION
    }

    /// Every entry, from the clear metadata; opens no secret. An entry of a newer format is listed.
    pub fn entries(&self) -> Result<Vec<Entry>> {
        self.each_entry()
            .into_iter()
            .map(|(_, read)| read)
            .collect()
    }

    /// Every entry's stored name beside its reading, so that one unreadable entry hides no other.
    #[must_use]
    pub fn each_entry(&self) -> Vec<(&str, Result<Entry>)> {
        self.doc
            .entries
            .iter()
            .map(|stored| (stored.name.as_str(), read_entry(stored)))
            .collect()
    }

    /// The entry stored under `name`, from its clear metadata; `None` when there is none.
    #[must_use]
    pub fn entry(&self, name: &EntryName) -> Option<Result<Entry>> {
        self.doc
            .entries
            .iter()
            .find(|stored| stored.name == name.as_str())
            .map(read_entry)
    }
}

fn read_entry(stored: &StoredEntry) -> Result<Entry> {
    let name = EntryName::parse(&stored.name).map_err(|_| {
        Error::new(
            Stage::Config,
            "the secret store holds an entry whose name is not valid",
        )
        .with_fix("restore the secret store from a backup")
    })?;
    let metadata = Metadata::from_description(&stored.metadata)?;
    Ok(Entry { name, metadata })
}

impl StoredKdf {
    pub(crate) fn new(kdf: KdfParams, salt: &[u8]) -> Self {
        Self {
            algorithm: "scrypt".to_string(),
            log_n: u64::from(kdf.log_n),
            p: u64::from(kdf.p),
            r: u64::from(kdf.r),
            salt: STANDARD.encode(salt),
            unknown: Map::new(),
        }
    }

    /// The parameters and the salt, once every one is in range.
    pub(crate) fn params(&self) -> Result<(KdfParams, Vec<u8>)> {
        if self.algorithm != "scrypt" {
            return Err(kdf_out_of_range());
        }
        let kdf = KdfParams {
            log_n: u8::try_from(self.log_n).map_err(|_| kdf_out_of_range())?,
            r: u32::try_from(self.r).map_err(|_| kdf_out_of_range())?,
            p: u32::try_from(self.p).map_err(|_| kdf_out_of_range())?,
        }
        .checked()?;
        let salt = STANDARD
            .decode(&self.salt)
            .map_err(|_| kdf_out_of_range())?;
        if !SALT_RANGE.contains(&salt.len()) {
            return Err(kdf_out_of_range());
        }
        Ok((kdf, salt))
    }
}

/// Removes the entry; whether there was one. The caller checks `writable` before saving.
pub fn remove_entry(file: &mut VaultFile, name: &EntryName) -> bool {
    let before = file.doc.entries.len();
    file.doc
        .entries
        .retain(|stored| stored.name != name.as_str());
    file.doc.entries.len() != before
}

/// 32 lower-case hex digits, so the id can never blur the associated data it is part of.
fn is_id(id: &str) -> bool {
    id.len() == ID_DIGITS && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn not_a_vault(cause: &str) -> Error {
    Error::new(Stage::Config, cause)
        .with_fix("restore it from a backup, or move it away and run droidless secrets init")
}

#[cfg(test)]
#[path = "file_test.rs"]
mod tests;
