//! Signing a bundle with `jarsigner`, never `apksigner`, and checking who signed it (D21).

use std::path::Path;

use droidless_artifact::{Certificate, KeyAlgorithm, read_bundle};
use droidless_core::{Error, ProcessRunner, Result, Stage, fs};

use crate::keystore::TempKeystore;
use crate::{UploadKey, run_tool, tool, upload_key_variables};

const JARSIGNER: &str = "jarsigner";
/// The variables `jarsigner` reads its passwords from.
const STOREPASS: &str = "DROIDLESS_JARSIGNER_STOREPASS";
const KEYPASS: &str = "DROIDLESS_JARSIGNER_KEYPASS";

/// A signed bundle: its SHA-256 and its signer's certificate's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signed {
    pub sha256: String,
    /// Upper-case hex pairs joined by `:`, as [`Certificate::sha256`].
    pub signer_sha256: String,
}

/// The `-sigalg` for a key of `algorithm`: SHA-256 with RSA or with ECDSA.
///
/// # Errors
///
/// `[sign]` for any other algorithm: Play takes an RSA or EC upload key.
pub fn sigalg(algorithm: &KeyAlgorithm) -> Result<&'static str> {
    match algorithm {
        KeyAlgorithm::Rsa => Ok("SHA256withRSA"),
        KeyAlgorithm::Ec => Ok("SHA256withECDSA"),
        KeyAlgorithm::Other(oid) => Err(Error::new(
            Stage::Sign,
            format!("the upload key is a {oid} key"),
        )
        .with_fix(
            "Play needs an RSA or EC upload key; make one with droidless signing upload-key create",
        )),
    }
}

/// Signs the unsigned bundle `input` into `output` with the upload key, then checks that
/// `jarsigner -verify` accepts it and that its signer is `certificate`. A signed `input` is
/// refused before anything runs; on any failure after `jarsigner` starts, `output` is deleted.
/// `jarsigner` is kept from the variables of the key's entry (see [`upload_key_variables`]).
///
/// # Errors
///
/// `[sign]` when `input` is not a readable bundle or is signed already, the key's algorithm is not
/// RSA or EC, a tool fails, or the signer is not `certificate`.
pub fn sign_bundle(
    runner: &dyn ProcessRunner,
    java_home: &Path,
    key: &UploadKey,
    keystore: &TempKeystore,
    certificate: &Certificate,
    input: &Path,
    output: &Path,
) -> Result<Signed> {
    let unsigned = read_bundle(input).map_err(|e| e.restaged(Stage::Check, Stage::Sign))?;
    if unsigned.signer.is_some() {
        return Err(Error::new(
            Stage::Sign,
            format!("{} is signed already", input.display()),
        )
        .with_fix(
            "sign the unsigned bundle droidless check kept, with droidless run --from check",
        ));
    }
    let sigalg = sigalg(&certificate.key_algorithm)?;
    let signed = sign_and_check(
        runner,
        java_home,
        key,
        keystore,
        certificate,
        sigalg,
        input,
        output,
    );
    if signed.is_err() {
        // The error says what went wrong; a file that will not go is the lesser problem.
        let _ = fs::remove(output);
    }
    signed
}

#[expect(
    clippy::too_many_arguments,
    reason = "sign_bundle's arguments and the algorithm it chose"
)]
fn sign_and_check(
    runner: &dyn ProcessRunner,
    java_home: &Path,
    key: &UploadKey,
    keystore: &TempKeystore,
    certificate: &Certificate,
    sigalg: &str,
    input: &Path,
    output: &Path,
) -> Result<Signed> {
    let scrub = upload_key_variables(&key.entry);
    let mut command = tool(java_home, JARSIGNER, &scrub)
        .arg("-keystore")
        .arg(keystore.path().to_string_lossy())
        .arg("-storepass:env")
        .arg(STOREPASS);
    if key.key_password.is_some() {
        command = command.arg("-keypass:env").arg(KEYPASS);
    }
    command = command
        .arg("-digestalg")
        .arg("SHA-256")
        .arg("-sigalg")
        .arg(sigalg)
        .arg("-signedjar")
        .arg(output.to_string_lossy())
        .arg(input.to_string_lossy())
        .arg(&key.alias)
        .secret_env(STOREPASS, &key.password);
    let mut passwords = vec![&key.password];
    if let Some(key_password) = &key.key_password {
        command = command.secret_env(KEYPASS, key_password);
        passwords.push(key_password);
    }
    run_tool(
        runner,
        &command,
        JARSIGNER,
        &passwords,
        "check signing.alias and the upload key's passwords (a JKS whose key has its own \
         password needs DROIDLESS_UPLOAD_KEY_PASSWORD), or store the key with droidless signing \
         upload-key import",
    )?;
    let verify = tool(java_home, JARSIGNER, &scrub)
        .arg("-verify")
        .arg(output.to_string_lossy());
    run_tool(
        runner,
        &verify,
        JARSIGNER,
        &passwords,
        "report this as a bug, with jarsigner's message",
    )?;
    check_signed(output, certificate)
}

/// Reads the signed bundle `output` back and checks that its signer is `certificate` (D21): the
/// half of signing that needs no JDK, so a bundle signed elsewhere, in the sign container, is
/// checked as one `jarsigner` signed here. `output` is deleted when the check fails.
///
/// # Errors
///
/// `[sign]` when `output` is not a readable bundle or its signer is not `certificate`.
pub fn check_signed(output: &Path, certificate: &Certificate) -> Result<Signed> {
    let checked = read_signer(output, certificate);
    if checked.is_err() {
        // The error says what went wrong; a file that will not go is the lesser problem.
        let _ = fs::remove(output);
    }
    checked
}

fn read_signer(output: &Path, certificate: &Certificate) -> Result<Signed> {
    let signed = read_bundle(output).map_err(|e| e.restaged(Stage::Check, Stage::Sign))?;
    let signer = signed
        .signer
        .map_or_else(|| "none".to_owned(), |s| s.certificate_sha256);
    if signer != certificate.sha256 {
        return Err(Error::new(
            Stage::Sign,
            format!(
                "the signed bundle's certificate {signer} is not the upload key's {}",
                certificate.sha256
            ),
        )
        .with_fix("check signing.alias"));
    }
    Ok(Signed {
        sha256: signed.sha256,
        signer_sha256: signer,
    })
}

#[cfg(test)]
#[path = "jarsigner_test.rs"]
mod tests;
