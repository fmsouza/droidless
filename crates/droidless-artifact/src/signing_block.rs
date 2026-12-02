//! The APK Signing Block: the id-value pairs right before the central directory, and the first
//! certificate of the first v2 and v3 signer. Nothing is verified.
//!
//! Source: <https://source.android.com/docs/security/features/apksigning/v2> and `/v3`.

use droidless_core::Result;

use crate::certificate::{Der, SEQUENCE, fingerprint};
use crate::signer::Signer;
use crate::zip::{Archive, Bytes};

/// The block's magic, after its second size.
const MAGIC: &[u8; 16] = b"APK Sig Block 42";
/// The ids of the v2 and v3 signature schemes.
const V2_ID: u32 = 0x7109_871a;
const V3_ID: u32 = 0xf053_68c0;
/// The block's footer: its size again (8 bytes) and the magic (16).
const FOOTER: u64 = 24;
/// The most the block may take.
const MAX_BLOCK: u64 = 16 * 1024 * 1024;

/// The signers the APK Signing Block holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SigningBlock {
    pub(crate) v2: Option<Signer>,
    pub(crate) v3: Option<Signer>,
}

/// The APK Signing Block before the central directory: empty when there is none.
pub(crate) fn read_signing_block(archive: &mut Archive) -> Result<SigningBlock> {
    let directory = archive.directory_offset();
    let Some(footer_at) = directory.checked_sub(FOOTER) else {
        return Ok(SigningBlock::default());
    };
    let footer = archive.read_at(footer_at, 24)?;
    if footer.get(8..24) != Some(MAGIC.as_slice()) {
        return Ok(SigningBlock::default());
    }
    let refuse = |archive: &Archive, what: &str| {
        archive
            .refusal()
            .error(archive.path(), format!("its APK Signing Block {what}"))
    };
    let size = Bytes(&footer).u64(0).unwrap_or(0);
    let start = directory
        .checked_sub(size)
        .and_then(|start| start.checked_sub(8));
    let Some(start) = start.filter(|_| (FOOTER..=MAX_BLOCK).contains(&size)) else {
        return Err(refuse(
            archive,
            &format!(
                "claims {size} bytes, more than lie before the central directory or the {MAX_BLOCK} byte limit"
            ),
        ));
    };
    let whole = usize::try_from(size + 8).unwrap_or(0);
    let bytes = archive.read_at(start, whole)?;
    if bytes.len() != whole {
        return Err(refuse(archive, "is cut short"));
    }
    if Bytes(&bytes).u64(0) != Some(size) {
        return Err(refuse(archive, "has two sizes that differ"));
    }
    let pairs = bytes
        .get(8..whole - usize::try_from(FOOTER).unwrap_or(24))
        .unwrap_or_default();
    let mut block = SigningBlock::default();
    let mut at = 0usize;
    while at < pairs.len() {
        let pair = Bytes(pairs);
        let length = pair
            .u64(at)
            .and_then(|length| usize::try_from(length).ok())
            .filter(|length| *length >= 4);
        let value = length.and_then(|length| {
            let id = pair.u32(at + 8)?;
            let value = pair.slice(at + 12, length - 4)?;
            Some((id, value, length))
        });
        let Some((id, value, length)) = value else {
            return Err(refuse(archive, "has a pair that runs past the block"));
        };
        let scheme = match id {
            V2_ID => Some((2, &mut block.v2)),
            V3_ID => Some((3, &mut block.v3)),
            _ => None,
        };
        if let Some((version, slot)) = scheme
            && slot.is_none()
        {
            let certificate = first_certificate(value)
                .map_err(|why| refuse(archive, &format!("has a v{version} signer that {why}")))?;
            *slot = Some(Signer {
                certificate_sha256: fingerprint(certificate),
                files: Vec::new(),
            });
        }
        at += 8 + length;
    }
    Ok(block)
}

/// The first certificate of the first signer of a v2 or v3 value: `signers[0].signed_data
/// .certificates[0]`, each a sequence of `u32`-length-prefixed items. In both schemes the signed
/// data starts with the digests and then the certificates. The certificate must be one whole DER
/// `SEQUENCE`.
fn first_certificate(value: &[u8]) -> core::result::Result<&[u8], String> {
    let signers = prefixed(value, 0).ok_or("is cut short (signers)")?.0;
    let signer = prefixed(signers, 0).ok_or("is missing or cut short")?.0;
    let signed_data = prefixed(signer, 0).ok_or("is cut short (signed data)")?.0;
    let (_, after_digests) = prefixed(signed_data, 0).ok_or("is cut short (digests)")?;
    let certificates = prefixed(signed_data, after_digests)
        .ok_or("is cut short (certificates)")?
        .0;
    let certificate = prefixed(certificates, 0).ok_or("has no certificate")?.0;
    let mut der = Der(certificate);
    let (whole, _) = der
        .element(SEQUENCE, "certificate")
        .map_err(|why| format!("has an unreadable certificate: {why}"))?;
    if !der.0.is_empty() {
        return Err("has bytes after its certificate".to_owned());
    }
    Ok(whole)
}

/// The item at `at`, after its `u32` length, and where the next starts.
fn prefixed(bytes: &[u8], at: usize) -> Option<(&[u8], usize)> {
    let length = usize::try_from(Bytes(bytes).u32(at)?).ok()?;
    let start = at.checked_add(4)?;
    let end = start.checked_add(length)?;
    Some((bytes.get(start..end)?, end))
}

#[cfg(test)]
#[path = "signing_block_test.rs"]
mod tests;
