//! How an entry is laid out in the Windows Credential Manager, apart from the Credential Manager
//! itself so it is tested on every system.
//!
//! A credential holds at most 2560 bytes. An entry is a head credential `droidless:<NAME>` and, for
//! a value over 1 KiB, chunk credentials `droidless:<NAME>#<generation>.<i>`. A value is 64 KiB at
//! most: all of one user's credentials, every program's, share a room Windows does not document
//! (programs have found it full near 450 KB), and a 1 MiB value does not fit in it. A put writes a new
//! generation's chunks before the head that points to them, so a reader sees the old value or the
//! new one, never a mix; the head's length and hash prove it.

use std::collections::BTreeMap;
use std::fmt::{self, Write as _};
use std::path::PathBuf;
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use droidless_core::{Error, Random, Result, Secret, Stage, fs};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::model::{Adapter, Entry, EntryName, Metadata, StoreStatus};
use crate::store::{SecretStore, VALUE_MAX, check_value_size};

/// Value bytes per chunk credential.
pub(crate) const CHUNK: usize = 2048;
/// The most a credential's blob holds.
pub(crate) const LIMIT: usize = 2560;
/// The most bytes a value may hold here: 32 chunks.
pub(crate) const HELD_MAX: usize = 64 * 1024;
/// A value this size or smaller rides in the head, base64-encoded.
const INLINE_MAX: usize = 1024;
/// Every droidless target starts with this; nothing else is touched.
pub(crate) const PREFIX: &str = "droidless:";
const HEAD_VERSION: u32 = 1;

/// One blob per target, at most `LIMIT` bytes: the Credential Manager, or a fake of it.
pub(crate) trait Credentials: Send + Sync + fmt::Debug {
    fn write(&self, target: &str, blob: &[u8]) -> Result<()>;
    fn read(&self, target: &str) -> Result<Option<Secret>>;
    /// Whether there was such a target.
    fn delete(&self, target: &str) -> Result<bool>;
    /// Every target that starts with `prefix`.
    fn enumerate(&self, prefix: &str) -> Result<Vec<String>>;
}

/// A secret store over `Credentials`, chunked; writers take the lock at `lock`.
#[derive(Debug)]
pub(crate) struct ChunkedStore<C: Credentials> {
    api: C,
    random: Arc<dyn Random>,
    lock: PathBuf,
}

/// The head credential, as read. `inline` holds the base64 of a small value.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Head {
    chunks: usize,
    generation: String,
    inline: Option<Secret>,
    length: usize,
    metadata: String,
    sha256: String,
    v: u32,
}

/// What the heads hold: the entries, sorted, and per name the generation and chunk count its head
/// points to; `skipped` counts heads that do not read.
#[derive(Default)]
struct Scan {
    entries: BTreeMap<EntryName, Entry>,
    pointed: BTreeMap<String, (String, usize)>,
    skipped: usize,
    /// Chunks no head points to: they hold clear bytes until the next put or remove of the name.
    leftovers: usize,
}

impl Scan {
    fn detail(&self) -> String {
        let mut parts = Vec::new();
        match self.skipped {
            0 => {}
            1 => parts.push("1 skipped: its details do not parse".to_string()),
            n => parts.push(format!("{n} skipped: their details do not parse")),
        }
        match self.leftovers {
            0 => {}
            1 => parts.push("1 leftover piece".to_string()),
            n => parts.push(format!("{n} leftover pieces")),
        }
        parts.join("; ")
    }
}

/// What one read of an entry found.
enum Found {
    Missing,
    Whole(Entry, Secret),
    /// The head and its chunks disagree: a write is under way, or one stopped part way.
    Torn,
}

impl<C: Credentials> ChunkedStore<C> {
    pub(crate) fn new(api: C, random: Arc<dyn Random>, lock: PathBuf) -> Self {
        Self { api, random, lock }
    }

    fn new_generation(&self) -> Result<String> {
        let mut bytes = [0_u8; 8];
        self.random.fill(&mut bytes)?;
        Ok(hex(&bytes))
    }

    /// The chunks a head points to, joined; `None` when one is missing or has the wrong size.
    fn read_chunks(&self, name: &EntryName, head: &Head) -> Result<Option<Secret>> {
        if head.length > VALUE_MAX || head.chunks != head.length.div_ceil(CHUNK) {
            return Ok(None);
        }
        let mut pieces = Vec::with_capacity(head.chunks);
        for index in 0..head.chunks {
            let Some(piece) = self
                .api
                .read(&chunk_target(name, &head.generation, index))?
            else {
                return Ok(None);
            };
            let size = CHUNK.min(head.length.saturating_sub(index * CHUNK));
            if piece.expose().len() != size {
                return Ok(None);
            }
            pieces.push(piece);
        }
        let mut value = Vec::with_capacity(head.length);
        for piece in &pieces {
            value.extend_from_slice(piece.expose());
        }
        Ok(Some(Secret::new(value)))
    }

    /// Writes the value's chunks under `generation`; nothing for a value that rides in the head.
    fn write_chunks(&self, name: &EntryName, generation: &str, value: &[u8]) -> Result<()> {
        if value.len() <= INLINE_MAX {
            return Ok(());
        }
        for (index, piece) in value.chunks(CHUNK).enumerate() {
            self.api
                .write(&chunk_target(name, generation, index), piece)?;
        }
        Ok(())
    }

    /// Deletes, as far as it can, every chunk of `name` that `keep` does not want kept. A piece
    /// that will not go stays an orphan until the next put or remove of the name.
    fn discard_chunks(&self, name: &EntryName, keep: impl Fn(&str) -> bool) {
        let Ok(targets) = self.api.enumerate(&chunk_prefix(name)) else {
            return;
        };
        for target in targets {
            let generation = parse_chunk(&target).map(|(_, generation, _)| generation);
            if !generation.is_some_and(&keep) {
                let _ = self.api.delete(&target);
            }
        }
    }

    /// Every entry whose head reads, and what the heads point to.
    fn scan(&self) -> Result<Scan> {
        let mut scan = Scan::default();
        let targets = self.api.enumerate(PREFIX)?;
        for target in &targets {
            let Some(text) = target.strip_prefix(PREFIX).filter(|t| !t.contains('#')) else {
                continue;
            };
            // A head removed since the enumeration is no entry.
            let Some(blob) = self.api.read(target)? else {
                continue;
            };
            let read = parse_head(&blob).and_then(|head| {
                let entry = Entry {
                    name: EntryName::parse(text).ok()?,
                    metadata: Metadata::from_description(&head.metadata).ok()?,
                };
                Some((entry, head))
            });
            match read {
                Some((entry, head)) => {
                    scan.pointed
                        .insert(text.to_string(), (head.generation, head.chunks));
                    scan.entries.insert(entry.name.clone(), entry);
                }
                None => scan.skipped += 1,
            }
        }
        scan.leftovers = targets
            .iter()
            .filter(|target| target.contains('#'))
            .filter(|target| {
                parse_chunk(target).is_none_or(|(name, generation, index)| {
                    scan.pointed
                        .get(name)
                        .is_none_or(|(live, count)| live != generation || index >= *count)
                })
            })
            .count();
        Ok(scan)
    }

    fn read_once(&self, name: &EntryName) -> Result<Found> {
        let Some(blob) = self.api.read(&head_target(name))? else {
            return Ok(Found::Missing);
        };
        let Some(head) = parse_head(&blob) else {
            return Ok(Found::Torn);
        };
        let metadata = Metadata::from_description(&head.metadata)?;
        let value = match &head.inline {
            Some(text) if head.chunks == 0 => STANDARD.decode(text.expose()).ok().map(Secret::new),
            Some(_) => None,
            None => self.read_chunks(name, &head)?,
        };
        Ok(match value {
            Some(value) if is_whole(&value, &head) => Found::Whole(
                Entry {
                    name: name.clone(),
                    metadata,
                },
                value,
            ),
            _ => Found::Torn,
        })
    }
}

impl<C: Credentials> SecretStore for ChunkedStore<C> {
    fn adapter(&self) -> Adapter {
        Adapter::CredentialManager
    }

    fn get(&self, name: &EntryName) -> Result<Option<(Entry, Secret)>> {
        let found = match self.read_once(name)? {
            Found::Torn => {
                // A writer may be part way: once it is done, the entry is whole or gone.
                let _lock = fs::lock_shared(&self.lock)?;
                self.read_once(name)?
            }
            found => found,
        };
        match found {
            Found::Missing => Ok(None),
            Found::Whole(entry, value) => Ok(Some((entry, value))),
            Found::Torn => Err(incomplete(name)),
        }
    }

    fn put(&self, entry: &Entry, secret: &Secret) -> Result<()> {
        check_value_size(secret)?;
        check_held_size(secret)?;
        let generation = self.new_generation()?;
        let head = head_blob(&generation, secret.expose(), &entry.metadata.describe())?;
        let name = &entry.name;
        let _lock = fs::lock_exclusive(&self.lock)?;
        let written = self
            .write_chunks(name, &generation, secret.expose())
            .and_then(|()| self.api.write(&head_target(name), head.expose()));
        if let Err(error) = written {
            // The old head still points to the old chunks; the new ones are of no use.
            self.discard_chunks(name, |found| found != generation);
            return Err(error);
        }
        self.discard_chunks(name, |found| found == generation);
        Ok(())
    }

    fn remove(&self, name: &EntryName) -> Result<bool> {
        let _lock = fs::lock_exclusive(&self.lock)?;
        // The head first: without it the chunks are no entry, whatever happens next.
        let removed = self.api.delete(&head_target(name))?;
        self.discard_chunks(name, |_| false);
        Ok(removed)
    }

    fn list(&self) -> Result<Vec<Entry>> {
        Ok(self.scan()?.entries.into_values().collect())
    }

    fn value_max(&self) -> usize {
        HELD_MAX
    }

    fn status(&self) -> Result<StoreStatus> {
        let status = |available, entries, detail| StoreStatus {
            adapter: Adapter::CredentialManager,
            location: "the Credential Manager".to_string(),
            available,
            locked: None,
            entries,
            detail,
        };
        Ok(match self.scan() {
            Ok(scan) => status(true, scan.entries.len(), scan.detail()),
            Err(error) => status(false, 0, error.to_string()),
        })
    }
}

/// Refuses a value over `HELD_MAX`, before anything is written.
fn check_held_size(secret: &Secret) -> Result<()> {
    let len = secret.expose().len();
    if len > HELD_MAX {
        return Err(Error::new(
            Stage::Config,
            format!(
                "the Credential Manager holds a secret of at most {HELD_MAX} bytes, this one is \
                 {len} bytes"
            ),
        )
        .with_fix("set secrets.backend in config.yml to vault, which holds up to 1 MiB"));
    }
    Ok(())
}

fn head_target(name: &EntryName) -> String {
    format!("{PREFIX}{name}", name = name.as_str())
}

/// Every chunk target of `name` starts with this.
fn chunk_prefix(name: &EntryName) -> String {
    format!("{PREFIX}{name}#", name = name.as_str())
}

fn chunk_target(name: &EntryName, generation: &str, index: usize) -> String {
    format!("{prefix}{generation}.{index}", prefix = chunk_prefix(name))
}

/// A chunk target's name, generation and index; `None` for anything else.
fn parse_chunk(target: &str) -> Option<(&str, &str, usize)> {
    let (name, piece) = target.strip_prefix(PREFIX)?.split_once('#')?;
    let (generation, index) = piece.split_once('.')?;
    Some((name, generation, index.parse().ok()?))
}

/// The head's blob: compact JSON, keys sorted. A small value is spliced in as `inline` by hand,
/// so its base64 is only ever in this `Secret`.
fn head_blob(generation: &str, value: &[u8], metadata: &str) -> Result<Secret> {
    let inline = value.len() <= INLINE_MAX;
    let chunks = if inline {
        0
    } else {
        value.len().div_ceil(CHUNK)
    };
    let json = serde_json::json!({
        "chunks": chunks,
        "generation": generation,
        "length": value.len(),
        "metadata": metadata,
        "sha256": hex(&Sha256::digest(value)),
        "v": HEAD_VERSION,
    })
    .to_string();
    let blob = if inline {
        splice_inline(&json, value)?
    } else {
        Secret::new(json.into_bytes())
    };
    if blob.expose().len() > LIMIT {
        return Err(Error::new(
            Stage::Config,
            "the entry's details are too large for the Credential Manager",
        )
        .with_fix("store fewer or shorter fields with the entry"));
    }
    Ok(blob)
}

/// `json` with `"inline":"<base64 of value>"` in its sorted place, just before `"length"`.
fn splice_inline(json: &str, value: &[u8]) -> Result<Secret> {
    let failed = || {
        Error::new(Stage::Config, "the entry's head could not be written")
            .with_fix("report this as a droidless bug")
    };
    let (before, after) = json
        .find(",\"length\":")
        .and_then(|at| json.split_at_checked(at))
        .ok_or_else(failed)?;
    let encoded = base64::encoded_len(value.len(), true).ok_or_else(failed)?;
    let open = b",\"inline\":\"";
    let mut blob = Vec::with_capacity(before.len() + open.len() + encoded + 1 + after.len());
    blob.extend_from_slice(before.as_bytes());
    blob.extend_from_slice(open);
    let start = blob.len();
    blob.resize(start + encoded, 0);
    let written = blob
        .get_mut(start..)
        .map(|out| STANDARD.encode_slice(value, out));
    if !matches!(written, Some(Ok(n)) if n == encoded) {
        drop(Secret::new(blob));
        return Err(failed());
    }
    blob.push(b'"');
    blob.extend_from_slice(after.as_bytes());
    Ok(Secret::new(blob))
}

/// A head blob of this version; `None` for anything else.
fn parse_head(blob: &Secret) -> Option<Head> {
    serde_json::from_slice::<Head>(blob.expose())
        .ok()
        .filter(|head| head.v == HEAD_VERSION)
}

/// Whether `value` is the one the head describes, by length and hash.
fn is_whole(value: &Secret, head: &Head) -> bool {
    value.expose().len() == head.length && hex(&Sha256::digest(value.expose())) == head.sha256
}

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

fn incomplete(name: &EntryName) -> Error {
    Error::new(
        Stage::Config,
        format!(
            "the entry {name} is incomplete in the Credential Manager",
            name = name.as_str()
        ),
    )
    .with_fix("import it again")
}

#[cfg(test)]
#[path = "chunks_test.rs"]
mod tests;
