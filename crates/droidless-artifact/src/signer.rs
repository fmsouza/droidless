//! The signer of a bundle: the first certificate of its jar signature block.

use droidless_core::{Result, quoted};
use sha2::{Digest, Sha256};

use crate::zip::{Archive, bad};

/// The most a signature block may take.
const BLOCK_MAX: u64 = 1024 * 1024;
/// The extensions of a signature block, after the `.SF` file's stem.
const BLOCK_EXTENSIONS: [&str; 3] = ["RSA", "EC", "DSA"];

/// DER tags: `SEQUENCE`, `SET`, `INTEGER`, `OBJECT IDENTIFIER` and the context-specific `[0]`.
const SEQUENCE: u8 = 0x30;
const SET: u8 = 0x31;
const INTEGER: u8 = 0x02;
const OID: u8 = 0x06;
const CONTEXT_0: u8 = 0xa0;

/// Who signed a bundle.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Signer {
    /// The SHA-256 of the first certificate, upper-case hex, colon-separated.
    pub certificate_sha256: String,
    /// The signature files: `META-INF/<stem>.SF` and its block.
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
    let certificate = first_certificate(&bytes)
        .map_err(|why| bad(archive.path(), format!("{} {why}", quoted(&block.name, 80))))?;
    let digest = Sha256::digest(certificate);
    let fingerprint: Vec<String> = digest.iter().map(|byte| format!("{byte:02X}")).collect();
    Ok(Some(Signer {
        certificate_sha256: fingerprint.join(":"),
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

/// DER elements read one after another from untrusted bytes.
struct Der<'a>(&'a [u8]);

impl<'a> Der<'a> {
    /// The next element, which must have `tag`: its whole bytes and its content. The length is
    /// definite, in at most four bytes, and within what is left.
    fn element(
        &mut self,
        tag: u8,
        what: &str,
    ) -> core::result::Result<(&'a [u8], &'a [u8]), String> {
        let bytes = self.0;
        let fail = |problem: &str| format!("is not a signature block: the {what} {problem}");
        let (Some(&found), Some(&first)) = (bytes.first(), bytes.get(1)) else {
            return Err(fail("is missing"));
        };
        if found != tag {
            return Err(fail("has the wrong tag"));
        }
        let (length, header) = match first {
            0x80 => return Err(fail("has an indefinite length")),
            short if short < 0x80 => (usize::from(short), 2),
            long => {
                let count = usize::from(long & 0x7f);
                if count > 4 {
                    return Err(fail("has a length of more than four bytes"));
                }
                let digits = bytes
                    .get(2..2 + count)
                    .ok_or_else(|| fail("is cut short"))?;
                let length = digits
                    .iter()
                    .fold(0usize, |length, digit| (length << 8) | usize::from(*digit));
                (length, 2 + count)
            }
        };
        let end = header.checked_add(length).filter(|end| *end <= bytes.len());
        let (Some(end), Some(content)) = (end, bytes.get(header..header.saturating_add(length)))
        else {
            return Err(fail("has a length that runs past the block"));
        };
        let whole = bytes.get(..end).ok_or_else(|| fail("is cut short"))?;
        self.0 = bytes.get(end..).unwrap_or_default();
        Ok((whole, content))
    }
}

#[cfg(test)]
#[path = "signer_test.rs"]
mod tests;
