//! Making, importing and reading the upload key with `keytool` (D19, D22). Every password goes to
//! `keytool` in its environment, named by `-…pass:env NAME` (D17).

use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use droidless_artifact::Certificate;
use droidless_core::{Error, ProcessRunner, Random, Result, Secret, Stage, fs, quoted};
use droidless_secrets::VALUE_MAX;
use zeroize::Zeroizing;

use crate::keystore::{TempKeystore, reserve_keystore};
use crate::{UploadKey, run_tool, tool, upload_key_variables};

const KEYTOOL: &str = "keytool";
/// The variables `keytool` reads its passwords from.
const STOREPASS: &str = "DROIDLESS_KEYTOOL_STOREPASS";
const SRCSTOREPASS: &str = "DROIDLESS_KEYTOOL_SRCSTOREPASS";
const SRCKEYPASS: &str = "DROIDLESS_KEYTOOL_SRCKEYPASS";
/// A new keystore's password: this many random bytes, in base64url.
const PASSWORD_BYTES: usize = 32;
const PEM_BEGIN: &str = "-----BEGIN CERTIFICATE-----";
const PEM_END: &str = "-----END CERTIFICATE-----";
/// What `keytool -list` prints before each entry's alias, in English (`-J-Duser.language=en`).
const ALIAS_LINE: &str = "Alias name: ";
/// The longest an alias is shown in an error.
const ALIAS_SHOWN: usize = 80;

/// A key `keytool` made or imported: the PKCS #12 keystore holding only it, under one new
/// password, and its certificate. `Debug` shows no secret.
#[derive(Debug)]
pub struct Made {
    pub keystore: Secret,
    pub password: Secret,
    pub certificate: Certificate,
    pub alias: String,
}

/// Makes an RSA 4096 upload key valid for 10000 days, with a self-signed certificate for `dname`,
/// in a new PKCS #12 keystore under a random password (D19). The keystore file is made by
/// `keytool` in `dir` and removed before this returns. `keytool` is kept from the variables of
/// the upload key `entry` (see [`upload_key_variables`]).
///
/// # Errors
///
/// `[sign]` when `keytool` fails or its certificate cannot be read.
pub fn create_key(
    runner: &dyn ProcessRunner,
    java_home: &Path,
    dir: &Path,
    entry: &str,
    alias: &str,
    dname: &str,
    random: &dyn Random,
) -> Result<Made> {
    let scrub = upload_key_variables(entry);
    let password = new_password(random)?;
    let keystore = reserve_keystore(dir, random)?;
    let command = tool(java_home, KEYTOOL, &scrub)
        .arg("-genkeypair")
        .arg("-keystore")
        .arg(path_arg(keystore.path()))
        .arg("-storetype")
        .arg("PKCS12")
        .arg("-storepass:env")
        .arg(STOREPASS)
        .arg("-alias")
        .arg(alias)
        .arg("-keyalg")
        .arg("RSA")
        .arg("-keysize")
        .arg("4096")
        .arg("-validity")
        .arg("10000")
        .arg("-dname")
        .arg(dname)
        .secret_env(STOREPASS, &password);
    run_tool(
        runner,
        &command,
        KEYTOOL,
        &[&password],
        "check the alias and the distinguished name, then run it again",
    )?;
    made(runner, java_home, &scrub, &keystore, password, alias)
}

/// Converts the key `alias` of the keystore at `source` (JKS or PKCS #12) into a new PKCS #12
/// keystore holding only that key, under one new random password (D22). Without `alias` the file
/// must hold exactly one key. `key_password` is the key's own password when it is not the store's.
/// `keytool` is kept from the variables of the upload key `entry` (see [`upload_key_variables`]).
///
/// # Errors
///
/// `[sign]` when `alias` is needed and missing, `keytool` fails, or its certificate cannot be read.
#[expect(
    clippy::too_many_arguments,
    reason = "the plan's signature: the tool, the two places, the entry, the source's two passwords, its alias and the random source"
)]
pub fn import_key(
    runner: &dyn ProcessRunner,
    java_home: &Path,
    dir: &Path,
    entry: &str,
    source: &Path,
    store_password: &Secret,
    key_password: Option<&Secret>,
    alias: Option<&str>,
    random: &dyn Random,
) -> Result<Made> {
    let scrub = upload_key_variables(entry);
    let alias = match alias {
        Some(alias) => alias.to_owned(),
        None => only_alias(runner, java_home, &scrub, source, store_password)?,
    };
    let password = new_password(random)?;
    let keystore = reserve_keystore(dir, random)?;
    let mut command = tool(java_home, KEYTOOL, &scrub)
        .arg("-importkeystore")
        .arg("-srckeystore")
        .arg(path_arg(source))
        .arg("-srcstorepass:env")
        .arg(SRCSTOREPASS);
    if key_password.is_some() {
        command = command.arg("-srckeypass:env").arg(SRCKEYPASS);
    }
    command = command
        .arg("-srcalias")
        .arg(&alias)
        .arg("-destkeystore")
        .arg(path_arg(keystore.path()))
        .arg("-deststoretype")
        .arg("PKCS12")
        .arg("-deststorepass:env")
        .arg(STOREPASS)
        .secret_env(SRCSTOREPASS, store_password);
    let mut passwords = vec![store_password, &password];
    if let Some(key_password) = key_password {
        command = command.secret_env(SRCKEYPASS, key_password);
        passwords.push(key_password);
    }
    command = command.secret_env(STOREPASS, &password);
    run_tool(
        runner,
        &command,
        KEYTOOL,
        &passwords,
        "check the file, its passwords and the alias, then run it again",
    )?;
    made(runner, java_home, &scrub, &keystore, password, &alias)
}

/// The certificate of the upload key, parsed and as the PEM text `keytool -exportcert -rfc`
/// printed.
/// `keytool` is kept from the variables of the key's entry (see [`upload_key_variables`]).
///
/// # Errors
///
/// `[sign]` when `keytool` fails or prints no certificate.
pub fn certificate(
    runner: &dyn ProcessRunner,
    java_home: &Path,
    keystore: &TempKeystore,
    key: &UploadKey,
) -> Result<(Certificate, String)> {
    export(
        runner,
        java_home,
        &upload_key_variables(&key.entry),
        keystore.path(),
        &key.password,
        &key.alias,
    )
}

/// Reads back the keystore `keytool` wrote, and its certificate.
fn made(
    runner: &dyn ProcessRunner,
    java_home: &Path,
    scrub: &[String],
    keystore: &TempKeystore,
    password: Secret,
    alias: &str,
) -> Result<Made> {
    let bytes = fs::read_secret(keystore.path(), VALUE_MAX)
        .map_err(|e| e.restaged(Stage::Config, Stage::Sign))?;
    let (certificate, _) = export(runner, java_home, scrub, keystore.path(), &password, alias)?;
    Ok(Made {
        keystore: bytes,
        password,
        certificate,
        alias: alias.to_owned(),
    })
}

/// `keytool -exportcert -rfc` of `alias`: the certificate and its PEM block.
fn export(
    runner: &dyn ProcessRunner,
    java_home: &Path,
    scrub: &[String],
    keystore: &Path,
    password: &Secret,
    alias: &str,
) -> Result<(Certificate, String)> {
    let command = tool(java_home, KEYTOOL, scrub)
        .arg("-exportcert")
        .arg("-rfc")
        .arg("-keystore")
        .arg(path_arg(keystore))
        .arg("-storepass:env")
        .arg(STOREPASS)
        .arg("-alias")
        .arg(alias)
        .secret_env(STOREPASS, password);
    let output = run_tool(
        runner,
        &command,
        KEYTOOL,
        &[password],
        "check signing.alias and the upload key's password",
    )?;
    let text = String::from_utf8_lossy(&output.stdout);
    let pem = text
        .split_once(PEM_BEGIN)
        .and_then(|(_, rest)| rest.split_once(PEM_END))
        .map(|(body, _)| format!("{PEM_BEGIN}{body}{PEM_END}\n"))
        .ok_or_else(|| {
            Error::new(
                Stage::Sign,
                format!(
                    "keytool printed no certificate for {}",
                    quoted(alias, ALIAS_SHOWN)
                ),
            )
            .with_fix("check signing.alias names a key of the upload keystore")
        })?;
    let certificate = Certificate::from_pem(&pem)?;
    Ok((certificate, pem))
}

/// The one key's alias in the keystore at `source`, read from `keytool -list -rfc`.
fn only_alias(
    runner: &dyn ProcessRunner,
    java_home: &Path,
    scrub: &[String],
    source: &Path,
    store_password: &Secret,
) -> Result<String> {
    let command = tool(java_home, KEYTOOL, scrub)
        .arg("-J-Duser.language=en")
        .arg("-list")
        .arg("-rfc")
        .arg("-keystore")
        .arg(path_arg(source))
        .arg("-storepass:env")
        .arg(SRCSTOREPASS)
        .secret_env(SRCSTOREPASS, store_password);
    let output = run_tool(
        runner,
        &command,
        KEYTOOL,
        &[store_password],
        "check the file and its password, then run it again",
    )?;
    let text = String::from_utf8_lossy(&output.stdout);
    let mut aliases: Vec<&str> = text
        .lines()
        .filter_map(|line| line.trim_end_matches('\r').strip_prefix(ALIAS_LINE))
        .collect();
    match aliases.len() {
        1 => Ok(aliases.remove(0).to_owned()),
        0 => Err(
            Error::new(Stage::Sign, format!("{} holds no key", source.display()))
                .with_fix("check that the file is the upload keystore"),
        ),
        n => {
            let shown: Vec<String> = aliases
                .iter()
                .map(|alias| quoted(alias, ALIAS_SHOWN))
                .collect();
            Err(Error::new(
                Stage::Sign,
                format!("{} holds {n} keys ({})", source.display(), shown.join(", ")),
            )
            .with_fix("pass --alias with the one to import"))
        }
    }
}

/// A new keystore password: random bytes in base64url, never shown.
fn new_password(random: &dyn Random) -> Result<Secret> {
    let mut bytes = Zeroizing::new([0u8; PASSWORD_BYTES]);
    random.fill(&mut *bytes)?;
    Ok(Secret::new(
        URL_SAFE_NO_PAD.encode(bytes.as_slice()).into_bytes(),
    ))
}

/// A path as an argument.
fn path_arg(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
#[path = "keytool_test.rs"]
mod tests;
