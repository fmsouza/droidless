//! Where the upload key comes from: the environment, a file it names, or the secret store (D20).

use base64::Engine;
use base64::engine::general_purpose::STANDARD_PAD_INDIFFERENT;
use droidless_core::{Error, Result, Secret, Stage};
use droidless_secrets::{Resolved, Resolver, Source};
use zeroize::Zeroizing;

/// The key's own password, when it differs from the store's (a JKS from CI, or one stored raw
/// with `secrets import`). Only ever in the environment or a file it names: droidless never
/// stores it, as a key it made or imported has one password.
const KEY_PASSWORD: &str = "DROIDLESS_UPLOAD_KEY_PASSWORD";
/// The field `signing upload-key create` and `import` write on the entry they store.
const MADE_MARK: &str = "certificateSha256";
/// The alias when neither `droidless.yml` nor the store entry names one.
const DEFAULT_ALIAS: &str = "upload";

/// The upload key, ready to be written to a keystore file. `Debug` shows no secret.
#[derive(Debug)]
pub struct UploadKey {
    /// The keystore file's bytes: PKCS #12, or a JKS given in the environment.
    pub keystore: Secret,
    pub password: Secret,
    /// The key's own password, when it is not the keystore's.
    pub key_password: Option<Secret>,
    pub alias: String,
    /// Where the keystore was found: `the store entry <name>`, `<name>` or `<name>_FILE`.
    pub origin: String,
    /// The entry it is held under (`signing.uploadKey`), whose variables [`sign_bundle`]
    /// keeps `jarsigner` from.
    ///
    /// [`sign_bundle`]: crate::sign_bundle
    pub entry: String,
}

/// The variables that can hold the upload key under `entry` and its password: `<entry>` and
/// `<entry>_PASSWORD`, each with its `_FILE` twin, which a child's environment drops as well. A
/// name the user chose has no `DROIDLESS_` prefix to keep it from a child.
#[must_use]
pub fn upload_key_variables(entry: &str) -> Vec<String> {
    vec![entry.to_owned(), format!("{entry}_PASSWORD")]
}

/// Finds the upload key held under `entry` (`signing.uploadKey`) and its password under
/// `<entry>_PASSWORD`, each in the variable, the file its `_FILE` twin names, then the store
/// (`@developer` when one is set). In a variable the keystore is base64. The key's own password
/// (`DROIDLESS_UPLOAD_KEY_PASSWORD`) is ignored for a key `signing upload-key create` or `import`
/// stored, which carries the field `certificateSha256`.
/// The alias is `alias` (`droidless.yml`'s `signing.alias`), else the store entry's `alias`
/// field, else `upload`.
///
/// # Errors
///
/// `[sign]` when no keystore or no password is found, the variable is not base64, or what
/// holds the keystore holds neither a PKCS #12 nor a JKS; the
/// resolver's errors as they are.
pub fn resolve_upload_key(
    resolver: &Resolver<'_>,
    entry: &str,
    developer: Option<&str>,
    alias: Option<&str>,
) -> Result<UploadKey> {
    let Resolved {
        secret,
        source,
        entry: stored,
    } = resolver
        .resolve(entry, developer)?
        .ok_or_else(|| no_upload_key(entry))?;
    let password_name = format!("{entry}_PASSWORD");
    let password = resolver
        .resolve(&password_name, developer)?
        .ok_or_else(|| no_password(&password_name))?
        .as_password();
    // `signing upload-key create` and `import` mark what they store with the certificate's
    // hash: a PKCS #12 with one password. A raw keystore put in with `secrets import` has none.
    let made_by_droidless = matches!(source, Source::Store(_))
        && stored
            .as_ref()
            .is_some_and(|e| e.metadata.fields.contains_key(MADE_MARK));
    let (keystore, origin) = match source {
        Source::Env(name) => (from_base64(&name, secret.expose())?, name),
        Source::File(_) => (secret, format!("{entry}_FILE")),
        Source::Store(name) => (secret, format!("the store entry {}", name.as_str())),
    };
    if !is_keystore(keystore.expose()) {
        return Err(not_a_keystore(&origin, entry));
    }
    // A key droidless made or imported has one password: a key password variable left from a
    // JKS set up elsewhere would only make jarsigner refuse it.
    let key_password = if made_by_droidless {
        None
    } else {
        resolver
            .resolve_outside_store(KEY_PASSWORD)?
            .map(|resolved| resolved.as_password())
    };
    let alias = alias
        .map(str::to_owned)
        .or_else(|| stored.and_then(|e| e.metadata.fields.get("alias").cloned()))
        .unwrap_or_else(|| DEFAULT_ALIAS.to_owned());
    Ok(UploadKey {
        keystore,
        password,
        key_password,
        alias,
        origin,
        entry: entry.to_owned(),
    })
}

/// The keystore given in the variable `name`: standard base64, padding optional, whitespace
/// ignored. The error never quotes the value.
fn from_base64(name: &str, text: &[u8]) -> Result<Secret> {
    let compact: Zeroizing<Vec<u8>> = Zeroizing::new(
        text.iter()
            .copied()
            .filter(|b| !b.is_ascii_whitespace())
            .collect(),
    );
    // Reserved whole first, so the buffer never grows and leaves no unwiped copy behind.
    let mut bytes = Zeroizing::new(Vec::with_capacity(compact.len() / 4 * 3 + 3));
    STANDARD_PAD_INDIFFERENT
        .decode_vec(&*compact, &mut bytes)
        .map_err(|_| {
            Error::new(Stage::Sign, format!("{name} is not a keystore in base64")).with_fix(
                format!("set {name} to the keystore file in base64, or {name}_FILE to its path"),
            )
        })?;
    Ok(Secret::new(std::mem::take(&mut *bytes)))
}

/// Whether `bytes` start as a keystore does: a PKCS #12 file is a DER (or BER) `SEQUENCE` with a
/// long or indefinite length, a JKS starts with its magic number. Anything else, such as a keystore
/// a store of text replaced bytes of with U+FFFD, would only make keytool say "Unrecognized
/// keystore format" after the container is up (#22).
fn is_keystore(bytes: &[u8]) -> bool {
    matches!(
        bytes,
        [0x30, 0x80..=0x84, ..] | [0xfe, 0xed, 0xfe, 0xed, ..]
    )
}

fn not_a_keystore(origin: &str, entry: &str) -> Error {
    Error::new(
        Stage::Sign,
        format!("{origin} holds no keystore: its bytes are neither PKCS #12 nor JKS"),
    )
    .with_fix(format!(
        "a keystore kept as text loses its bytes; set it again from the keystore file, in base64 \
         in {entry} or as the path in {entry}_FILE"
    ))
}

fn no_upload_key(entry: &str) -> Error {
    Error::new(
        Stage::Sign,
        format!("no upload key: droidless found no {entry} in the environment or the store"),
    )
    .with_fix(format!(
        "run droidless signing upload-key create or import, or set {entry}"
    ))
}

fn no_password(name: &str) -> Error {
    Error::new(
        Stage::Sign,
        format!(
            "no password for the upload key: droidless found no {name} in the environment or the \
             store"
        ),
    )
    .with_fix(format!(
        "set {name}, or import the key again with droidless signing upload-key import"
    ))
}

#[cfg(test)]
#[path = "key_test.rs"]
mod tests;
