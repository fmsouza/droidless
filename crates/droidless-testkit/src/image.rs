//! Image bytes made when the tests run: just enough of PNG and JPEG for droidless to read a
//! format and a size from, and a hash of bytes.

use sha2::{Digest, Sha256};

/// A PNG header: the signature, an `IHDR` of `width` by `height` (8 bits, colour type 6 with
/// alpha or 2 without), a `tEXt` chunk holding `seed` so two seeds differ, and `IEND`. CRCs are zero.
#[must_use]
pub fn png(width: u32, height: u32, alpha: bool, seed: u8) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::new();
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, if alpha { 6 } else { 2 }, 0, 0, 0]);
    chunk(&mut bytes, b"IHDR", &header);
    chunk(&mut bytes, b"tEXt", &[seed]);
    chunk(&mut bytes, b"IEND", &[]);
    bytes
}

fn chunk(bytes: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    let length = u32::try_from(data.len()).unwrap_or_default();
    bytes.extend_from_slice(&length.to_be_bytes());
    bytes.extend_from_slice(name);
    bytes.extend_from_slice(data);
    bytes.extend_from_slice(&[0; 4]);
}

/// A JPEG header: `SOI`, an `APP0` segment holding `seed` so two seeds differ, a baseline `SOF0`
/// of `width` by `height`, and `EOI`.
#[must_use]
pub fn jpeg(width: u32, height: u32, seed: u8) -> Vec<u8> {
    let mut bytes = vec![0xff, 0xd8, 0xff, 0xe0, 0x00, 0x03, seed];
    bytes.extend_from_slice(&[0xff, 0xc0, 0x00, 0x0b, 8]);
    bytes.extend_from_slice(&u16::try_from(height).unwrap_or(u16::MAX).to_be_bytes());
    bytes.extend_from_slice(&u16::try_from(width).unwrap_or(u16::MAX).to_be_bytes());
    bytes.extend_from_slice(&[1, 1, 0x11, 0]);
    bytes.extend_from_slice(&[0xff, 0xd9]);
    bytes
}

/// The SHA-256 of `bytes`, in lower-case hex.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
#[path = "image_test.rs"]
mod tests;
