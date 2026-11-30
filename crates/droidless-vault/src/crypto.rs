//! The vault's cryptography: a random data key wrapped under scrypt of the passphrase, and each
//! entry sealed under the data key with AES-256-GCM. Every sealed value is
//! `nonce (12 random bytes) ‖ ciphertext ‖ tag (16 bytes)`, in standard base64; its associated
//! data binds it to the clear fields beside it.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::aes::cipher::consts::U12;
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use droidless_core::{Error, Random, Result, Secret, Stage};
use droidless_secrets::{Entry, EntryName};
use serde_json::Map;
use zeroize::Zeroizing;

use crate::file::{Document, StoredEntry, StoredKdf, VaultFile};

const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 12;
const SALT_LEN: usize = 16;
const ID_LEN: usize = 16;
/// The format of the entries this droidless writes and opens.
const ENTRY_FORMAT: u32 = 1;
/// The most memory scrypt may ask for: `128 · 2^logN · r · p` bytes.
const KDF_MEMORY_MAX: u64 = 1 << 30;

/// The scrypt cost of wrapping the data key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KdfParams {
    pub log_n: u8,
    pub r: u32,
    pub p: u32,
}

impl KdfParams {
    pub const STANDARD: Self = Self {
        log_n: 17,
        r: 8,
        p: 1,
    };

    /// The parameters, if each is in range and together they ask for at most 1 GiB.
    pub(crate) fn checked(self) -> Result<Self> {
        let in_range = (10..=22).contains(&self.log_n)
            && (1..=32).contains(&self.r)
            && (1..=16).contains(&self.p);
        // Computed only once in range: at most 2^7 · 2^22 · 2^5 · 2^4, far inside a u64.
        if in_range
            && 128 * (1_u64 << self.log_n) * u64::from(self.r) * u64::from(self.p) <= KDF_MEMORY_MAX
        {
            Ok(self)
        } else {
            Err(kdf_out_of_range())
        }
    }
}

/// A new, empty vault under `passphrase`, and its data key.
pub fn new_vault(
    passphrase: &Secret,
    kdf: KdfParams,
    random: &dyn Random,
) -> Result<(VaultFile, Secret)> {
    let kdf = kdf.checked()?;
    let mut id = [0_u8; ID_LEN];
    random.fill(&mut id)?;
    let mut salt = [0_u8; SALT_LEN];
    random.fill(&mut salt)?;
    let mut key = Zeroizing::new(vec![0_u8; KEY_LEN]);
    random.fill(&mut key)?;
    // The allocation moves into the secret, which wipes it on drop.
    let data_key = Secret::new(std::mem::take(&mut *key));
    let mut doc = Document {
        entries: Vec::new(),
        format: VaultFile::FORMAT.to_string(),
        id: id.iter().map(|b| format!("{b:02x}")).collect(),
        kdf: StoredKdf::new(kdf, &salt),
        key_check: String::new(),
        minimum_reader_version: VaultFile::VERSION,
        version: VaultFile::VERSION,
        wrapped_key: String::new(),
        unknown: Map::new(),
    };
    doc.wrapped_key = wrap(&doc, &data_key, passphrase, random)?;
    doc.key_check = seal(
        data_key.expose(),
        &[],
        key_check_aad(&doc.id).as_bytes(),
        random,
    )?;
    Ok((VaultFile { doc }, data_key))
}

/// The data key, from the passphrase. A wrong passphrase and an altered header are one error.
pub fn unwrap_key(file: &VaultFile, passphrase: &Secret) -> Result<Secret> {
    let doc = &file.doc;
    let (kdf, salt) = doc.kdf.params()?;
    let wrapping = derive(passphrase, &salt, kdf)?;
    let data_key = open(&*wrapping, &doc.wrapped_key, key_aad(doc).as_bytes())
        .filter(|key| key.expose().len() == KEY_LEN)
        .ok_or_else(wrong_passphrase)?;
    verify_key(file, &data_key)?;
    Ok(data_key)
}

/// Whether `data_key` is this vault's, by its key check.
pub fn verify_key(file: &VaultFile, data_key: &Secret) -> Result<()> {
    let opened = open(
        data_key.expose(),
        &file.doc.key_check,
        key_check_aad(&file.doc.id).as_bytes(),
    );
    match opened {
        Some(_) => Ok(()),
        None => Err(wrong_passphrase()),
    }
}

/// The vault with its data key wrapped under a new passphrase and a new salt; entries unchanged.
pub fn rewrap(
    file: &VaultFile,
    data_key: &Secret,
    passphrase: &Secret,
    kdf: KdfParams,
    random: &dyn Random,
) -> Result<VaultFile> {
    ensure_writable(file)?;
    verify_key(file, data_key)?;
    let kdf = kdf.checked()?;
    let mut salt = [0_u8; SALT_LEN];
    random.fill(&mut salt)?;
    let mut doc = file.doc.clone();
    doc.kdf = StoredKdf::new(kdf, &salt);
    doc.wrapped_key = wrap(&doc, data_key, passphrase, random)?;
    Ok(VaultFile { doc })
}

/// Seals `secret` as `entry`, replacing an entry of the same name.
pub fn seal_entry(
    file: &mut VaultFile,
    entry: &Entry,
    secret: &Secret,
    data_key: &Secret,
    random: &dyn Random,
) -> Result<()> {
    ensure_writable(file)?;
    verify_key(file, data_key)?;
    let name = entry.name.as_str();
    let metadata = entry.metadata.describe();
    let aad = entry_aad(&file.doc.id, ENTRY_FORMAT, name, &metadata);
    let stored = StoredEntry {
        format: ENTRY_FORMAT,
        metadata,
        name: name.to_string(),
        sealed: seal(data_key.expose(), secret.expose(), aad.as_bytes(), random)?,
        unknown: Map::new(),
    };
    match file.doc.entries.iter_mut().find(|e| e.name == name) {
        Some(slot) => *slot = stored,
        None => file.doc.entries.push(stored),
    }
    Ok(())
}

/// The entry's secret, or `None` when there is no such entry.
pub fn open_entry(file: &VaultFile, name: &EntryName, data_key: &Secret) -> Result<Option<Secret>> {
    let Some(stored) = file.doc.entries.iter().find(|e| e.name == name.as_str()) else {
        return Ok(None);
    };
    let name = name.as_str();
    if stored.format > ENTRY_FORMAT {
        return Err(Error::new(
            Stage::Config,
            format!("the entry {name} was written by a newer droidless"),
        )
        .with_fix("upgrade droidless"));
    }
    let aad = entry_aad(&file.doc.id, stored.format, &stored.name, &stored.metadata);
    // An entry format below this one was never written: it can only be an alteration.
    let opened = (stored.format == ENTRY_FORMAT)
        .then(|| open(data_key.expose(), &stored.sealed, aad.as_bytes()))
        .flatten();
    opened.map(Some).ok_or_else(|| {
        Error::new(
            Stage::Config,
            format!("the entry {name} was altered and is not used"),
        )
        .with_fix(format!("remove it with droidless secrets rm {name}"))
    })
}

pub(crate) fn kdf_out_of_range() -> Error {
    Error::new(
        Stage::Config,
        "the secret store's key derivation parameters are out of range",
    )
    .with_fix("the file is damaged or was not written by droidless; restore it from a backup")
}

fn wrong_passphrase() -> Error {
    Error::new(
        Stage::Config,
        "the passphrase is wrong, or the secret store was altered",
    )
    .with_fix("try again")
}

pub(crate) fn ensure_writable(file: &VaultFile) -> Result<()> {
    if file.writable() {
        return Ok(());
    }
    Err(Error::new(
        Stage::Config,
        format!(
            "the secret store is format version {}; this droidless writes version {}",
            file.doc.minimum_reader_version,
            VaultFile::VERSION
        ),
    )
    .with_fix("upgrade droidless"))
}

/// The data key sealed under scrypt of the passphrase, with the header as associated data.
fn wrap(
    doc: &Document,
    data_key: &Secret,
    passphrase: &Secret,
    random: &dyn Random,
) -> Result<String> {
    let (kdf, salt) = doc.kdf.params()?;
    let wrapping = derive(passphrase, &salt, kdf)?;
    seal(
        &*wrapping,
        data_key.expose(),
        key_aad(doc).as_bytes(),
        random,
    )
}

/// `scrypt(passphrase, salt, 2^logN, r, p)`, 32 bytes. `kdf` has been checked.
fn derive(passphrase: &Secret, salt: &[u8], kdf: KdfParams) -> Result<Zeroizing<[u8; KEY_LEN]>> {
    let params = scrypt::Params::new(kdf.log_n, kdf.r, kdf.p).map_err(|_| kdf_out_of_range())?;
    let mut key = Zeroizing::new([0_u8; KEY_LEN]);
    scrypt::scrypt(passphrase.expose(), salt, &params, &mut *key)
        .map_err(|_| kdf_out_of_range())?;
    Ok(key)
}

fn key_aad(doc: &Document) -> String {
    let kdf = &doc.kdf;
    [
        "droidless-vault key",
        "1",
        &doc.id,
        &kdf.algorithm,
        &kdf.salt,
        &kdf.log_n.to_string(),
        &kdf.r.to_string(),
        &kdf.p.to_string(),
    ]
    .join("\n")
}

fn key_check_aad(id: &str) -> String {
    ["droidless-vault key check", id].join("\n")
}

fn entry_aad(id: &str, format: u32, name: &str, metadata: &str) -> String {
    [
        "droidless-vault entry",
        id,
        &format.to_string(),
        name,
        metadata,
    ]
    .join("\n")
}

/// `nonce ‖ ciphertext ‖ tag`, base64, with a fresh random nonce.
fn seal(key: &[u8], plaintext: &[u8], aad: &[u8], random: &dyn Random) -> Result<String> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| wrong_passphrase())?;
    let mut nonce = Nonce::<U12>::default();
    random.fill(&mut nonce)?;
    let sealed = cipher
        .encrypt(
            &nonce,
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| {
            Error::new(Stage::Run, "a secret could not be encrypted")
                .with_fix("a value of at most 1 MiB always can; report this as a bug")
        })?;
    let mut out = Vec::with_capacity(NONCE_LEN + sealed.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&sealed);
    Ok(STANDARD.encode(out))
}

/// The plaintext, or `None` when anything about the sealed value is wrong; which part is not said.
fn open(key: &[u8], sealed: &str, aad: &[u8]) -> Option<Secret> {
    let bytes = STANDARD.decode(sealed).ok()?;
    let (nonce, body) = bytes.split_at_checked(NONCE_LEN)?;
    let nonce = Nonce::<U12>::try_from(nonce).ok()?;
    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    // The plaintext goes straight into a `Secret`, which wipes it on drop.
    cipher
        .decrypt(&nonce, Payload { msg: body, aad })
        .ok()
        .map(Secret::new)
}

#[cfg(test)]
#[path = "crypto_test.rs"]
mod tests;
