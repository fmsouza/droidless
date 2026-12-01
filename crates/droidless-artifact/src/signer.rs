//! The v1 signer of a bundle or an APK: the first certificate of its jar signature block.

use droidless_core::{Result, quoted};

use crate::certificate::{CONTEXT_0, Der, INTEGER, OID, SEQUENCE, SET, fingerprint};
use crate::zip::Archive;

/// The most a signature block may take.
const BLOCK_MAX: u64 = 1024 * 1024;
/// The extensions of a signature block, after the `.SF` file's stem.
const BLOCK_EXTENSIONS: [&str; 3] = ["RSA", "EC", "DSA"];

/// Who signed a bundle or an APK.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Signer {
    /// The SHA-256 of the first certificate, upper-case hex, colon-separated.
    pub certificate_sha256: String,
    /// The signature files: `META-INF/<stem>.SF` and its block; none for an APK Signing Block.
    pub files: Vec<String>,
}

/// The signer of the archive, or `None` when `META-INF` holds no signature block.
///
/// The signature itself is not verified: this walks the block's DER to its first certificate.
pub(crate) fn read_signer(archive: &mut Archive) -> Result<Option<Signer>> {
    let found = archive.entries().iter().find_map(|entry| {
        let stem = entry.name.strip_prefix("META-INF/")?.strip_suffix(".SF")?;
        if stem.is_empty() || stem.contains('/') {
            return None;
        }
        BLOCK_EXTENSIONS.iter().find_map(|extension| {
            let block = archive.find(&format!("META-INF/{stem}.{extension}"))?;
            Some((entry.name.clone(), block.clone()))
        })
    });
    let Some((signature, block)) = found else {
        return Ok(None);
    };
    let bytes = archive.read(&block, BLOCK_MAX)?;
    let certificate = first_certificate(&bytes).map_err(|why| {
        archive.refusal().error(
            archive.path(),
            format!(
                "{} is not a signature block: {why}",
                quoted(&block.name, 80)
            ),
        )
    })?;
    Ok(Some(Signer {
        certificate_sha256: fingerprint(certificate),
        files: vec![signature, block.name],
    }))
}

/// The whole DER element of the first certificate of a PKCS #7 `ContentInfo`:
/// `ContentInfo { OID, [0] { SignedData { version, digestAlgorithms, contentInfo,
/// [0] certificates, … } } }`.
fn first_certificate(block: &[u8]) -> core::result::Result<&[u8], String> {
    let mut top = Der(block);
    let mut info = Der(top.element(SEQUENCE, "ContentInfo")?.1);
    info.element(OID, "content type")?;
    let mut explicit = Der(info.element(CONTEXT_0, "signed data wrapper")?.1);
    let mut signed = Der(explicit.element(SEQUENCE, "SignedData")?.1);
    signed.element(INTEGER, "version")?;
    signed.element(SET, "digest algorithms")?;
    signed.element(SEQUENCE, "content info")?;
    let mut certificates = Der(signed.element(CONTEXT_0, "certificate set")?.1);
    Ok(certificates.element(SEQUENCE, "certificate")?.0)
}

#[cfg(test)]
#[path = "signer_test.rs"]
mod tests;
