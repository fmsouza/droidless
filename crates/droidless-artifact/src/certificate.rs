//! An X.509 certificate read without a crypto library: its SHA-256, its key's algorithm and the
//! end of its validity. Nothing is verified.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use droidless_core::{Error, Result, Stage};
use sha2::{Digest, Sha256};

/// DER tags.
pub(crate) const SEQUENCE: u8 = 0x30;
pub(crate) const SET: u8 = 0x31;
pub(crate) const INTEGER: u8 = 0x02;
pub(crate) const OID: u8 = 0x06;
pub(crate) const CONTEXT_0: u8 = 0xa0;
const UTC_TIME: u8 = 0x17;
const GENERALIZED_TIME: u8 = 0x18;

/// `rsaEncryption` (1.2.840.113549.1.1.1) and `id-ecPublicKey` (1.2.840.10045.2.1).
const RSA_ENCRYPTION: [u8; 9] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
const EC_PUBLIC_KEY: [u8; 7] = [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];

/// The most a certificate may take, in DER.
const MAX_CERTIFICATE: usize = 64 * 1024;
const PEM_BEGIN: &str = "-----BEGIN CERTIFICATE-----";
const PEM_END: &str = "-----END CERTIFICATE-----";

/// What a release compares of a certificate.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Certificate {
    /// The SHA-256 of the whole DER certificate, upper-case hex pairs joined by `:`, exactly as
    /// [`crate::Signer::certificate_sha256`].
    pub sha256: String,
    pub key_algorithm: KeyAlgorithm,
    /// The end of the validity, RFC 3339 in UTC (`2052-04-17T12:00:00Z`).
    pub not_after: String,
}

/// The algorithm of a certificate's public key.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum KeyAlgorithm {
    Rsa,
    Ec,
    /// Another algorithm: its object identifier, dotted.
    Other(String),
}

impl Certificate {
    /// Reads one DER certificate, and nothing after it.
    ///
    /// # Errors
    ///
    /// Fails in the `sign` stage when the bytes are not an X.509 certificate.
    pub fn parse(der: &[u8]) -> Result<Self> {
        read(der).map_err(unreadable)
    }

    /// Reads the first `-----BEGIN CERTIFICATE-----` block of `text`, as `keytool -exportcert
    /// -rfc` writes it.
    ///
    /// # Errors
    ///
    /// Fails in the `sign` stage when there is no such block, its base64 is broken, or it does
    /// not hold a certificate.
    pub fn from_pem(text: &str) -> Result<Self> {
        let body = text
            .split_once(PEM_BEGIN)
            .and_then(|(_, rest)| rest.split_once(PEM_END))
            .map(|(body, _)| body)
            .ok_or_else(|| unreadable(format!("the text has no {PEM_BEGIN} block")))?;
        let base64: String = body.chars().filter(|c| !c.is_ascii_whitespace()).collect();
        if base64.len() > MAX_CERTIFICATE * 2 {
            return Err(unreadable(format!(
                "the block is over {MAX_CERTIFICATE} bytes"
            )));
        }
        let der = STANDARD
            .decode(base64.as_bytes())
            .map_err(|e| unreadable(format!("the block's base64 is broken ({e})")))?;
        Self::parse(&der)
    }
}

fn unreadable(why: impl AsRef<str>) -> Error {
    Error::new(
        Stage::Sign,
        format!(
            "the certificate is not an X.509 certificate: {}",
            why.as_ref()
        ),
    )
    .with_fix("export it again with keytool -exportcert -rfc, or pass the upload key's certificate")
}

/// The certificate in `der`: `Certificate { TBSCertificate { [0] version, serial, signature,
/// issuer, validity { notBefore, notAfter }, subject, subjectPublicKeyInfo { algorithm { OID,
/// … }, key }, … }, … }`.
fn read(der: &[u8]) -> core::result::Result<Certificate, String> {
    if der.len() > MAX_CERTIFICATE {
        return Err(format!("it is over {MAX_CERTIFICATE} bytes"));
    }
    let mut top = Der(der);
    let (whole, content) = top.element(SEQUENCE, "certificate")?;
    if !top.0.is_empty() {
        return Err("bytes follow the certificate".to_owned());
    }
    let mut certificate = Der(content);
    let mut tbs = Der(certificate.element(SEQUENCE, "to-be-signed part")?.1);
    if tbs.0.first() == Some(&CONTEXT_0) {
        tbs.element(CONTEXT_0, "version")?;
    }
    tbs.element(INTEGER, "serial number")?;
    tbs.element(SEQUENCE, "signature algorithm")?;
    tbs.element(SEQUENCE, "issuer")?;
    let mut validity = Der(tbs.element(SEQUENCE, "validity")?.1);
    validity.any("notBefore")?;
    let (tag, time) = validity.any("notAfter")?;
    let not_after = rfc3339(tag, time).map_err(|why| format!("its notAfter {why}"))?;
    tbs.element(SEQUENCE, "subject")?;
    let mut key_info = Der(tbs.element(SEQUENCE, "public key info")?.1);
    let mut algorithm = Der(key_info.element(SEQUENCE, "key algorithm")?.1);
    let oid = algorithm.element(OID, "key algorithm identifier")?.1;
    let key_algorithm = if oid == RSA_ENCRYPTION {
        KeyAlgorithm::Rsa
    } else if oid == EC_PUBLIC_KEY {
        KeyAlgorithm::Ec
    } else {
        KeyAlgorithm::Other(dotted(oid)?)
    };
    Ok(Certificate {
        sha256: fingerprint(whole),
        key_algorithm,
        not_after,
    })
}

/// The SHA-256 of `bytes`, upper-case hex pairs joined by `:`.
pub(crate) fn fingerprint(bytes: &[u8]) -> String {
    let pairs: Vec<String> = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect();
    pairs.join(":")
}

/// An object identifier's content as `1.2.840…`; each arc at most a `u64`.
fn dotted(oid: &[u8]) -> core::result::Result<String, String> {
    let bad = || "its key algorithm identifier is not an object identifier".to_owned();
    let mut arcs: Vec<u64> = Vec::new();
    let mut value: u64 = 0;
    let mut open = false;
    for byte in oid {
        if !open && *byte == 0x80 {
            return Err(bad());
        }
        value = value
            .checked_mul(128)
            .and_then(|v| v.checked_add(u64::from(byte & 0x7f)))
            .ok_or_else(bad)?;
        open = byte & 0x80 != 0;
        if !open {
            if arcs.is_empty() {
                let first = (value / 40).min(2);
                arcs.push(first);
                arcs.push(value - first * 40);
            } else {
                arcs.push(value);
            }
            value = 0;
        }
    }
    if open || arcs.is_empty() {
        return Err(bad());
    }
    let arcs: Vec<String> = arcs.iter().map(u64::to_string).collect();
    Ok(arcs.join("."))
}

/// A `UTCTime` (`YYMMDDHHMMSSZ`, 1950 to 2049) or `GeneralizedTime` (`YYYYMMDDHHMMSSZ`) as
/// RFC 3339, the forms RFC 5280 allows.
fn rfc3339(tag: u8, time: &[u8]) -> core::result::Result<String, String> {
    let text = std::str::from_utf8(time).map_err(|_| "is not text".to_owned())?;
    let digits = text
        .strip_suffix('Z')
        .filter(|digits| digits.bytes().all(|b| b.is_ascii_digit()))
        .ok_or_else(|| format!("`{}` is not a UTC time", text.escape_debug()))?;
    let full = match (tag, digits.len()) {
        (UTC_TIME, 12) => {
            let century = if digits.get(..2).is_some_and(|yy| yy >= "50") {
                "19"
            } else {
                "20"
            };
            format!("{century}{digits}")
        }
        (GENERALIZED_TIME, 14) => digits.to_owned(),
        (UTC_TIME | GENERALIZED_TIME, _) => {
            return Err(format!("`{}` is not a whole UTC time", text.escape_debug()));
        }
        _ => return Err("is not a time".to_owned()),
    };
    let part = |from: usize, to: usize| -> u32 {
        full.get(from..to)
            .and_then(|digits| digits.parse().ok())
            .unwrap_or(u32::MAX)
    };
    let (month, day, hour, minute, second) = (
        part(4, 6),
        part(6, 8),
        part(8, 10),
        part(10, 12),
        part(12, 14),
    );
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return Err(format!("`{}` is not a date and time", text.escape_debug()));
    }
    let at = |from: usize, to: usize| full.get(from..to).unwrap_or_default();
    Ok(format!(
        "{}-{}-{}T{}:{}:{}Z",
        at(0, 4),
        at(4, 6),
        at(6, 8),
        at(8, 10),
        at(10, 12),
        at(12, 14)
    ))
}

/// DER elements read one after another from untrusted bytes.
#[derive(Debug)]
pub(crate) struct Der<'a>(pub(crate) &'a [u8]);

impl<'a> Der<'a> {
    /// The next element, which must have `tag`: its whole bytes and its content. The length is
    /// definite, in at most four bytes, and within what is left.
    pub(crate) fn element(
        &mut self,
        tag: u8,
        what: &str,
    ) -> core::result::Result<(&'a [u8], &'a [u8]), String> {
        let (found, whole, content) = self.next(what)?;
        if found != tag {
            return Err(format!("the {what} has the wrong tag"));
        }
        Ok((whole, content))
    }

    /// The next element, whatever its tag: the tag and the content.
    fn any(&mut self, what: &str) -> core::result::Result<(u8, &'a [u8]), String> {
        let (tag, _, content) = self.next(what)?;
        Ok((tag, content))
    }

    fn next(&mut self, what: &str) -> core::result::Result<(u8, &'a [u8], &'a [u8]), String> {
        let bytes = self.0;
        let fail = |problem: &str| format!("the {what} {problem}");
        let (Some(&tag), Some(&first)) = (bytes.first(), bytes.get(1)) else {
            return Err(fail("is missing"));
        };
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
        Ok((tag, whole, content))
    }
}

#[cfg(test)]
#[path = "certificate_test.rs"]
mod tests;
