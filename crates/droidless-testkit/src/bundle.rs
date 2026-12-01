//! A zip made when the tests run: the shape of an Android App Bundle, with stored and deflated
//! entries, an optional ZIP64 record, and sizes or checksums that lie.

use std::io::Write;
use std::path::Path;

use droidless_core::{Result, fs};
use flate2::{Compression, Crc, write::DeflateEncoder};

/// One entry to write.
#[derive(Debug, Clone)]
struct Item {
    name: String,
    bytes: Vec<u8>,
    deflate: bool,
    declared_size: Option<u64>,
    declared_crc: Option<u32>,
}

/// A zip under construction: entries added in order, written as a zip a reader can open.
#[derive(Debug, Clone, Default)]
pub struct BundleFixture {
    items: Vec<Item>,
    zip64: bool,
}

impl BundleFixture {
    /// An empty zip.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an entry stored as it is.
    #[must_use]
    pub fn entry(self, name: &str, bytes: &[u8]) -> Self {
        self.push(name, bytes, false)
    }

    /// Adds an entry compressed with deflate.
    #[must_use]
    pub fn deflated(self, name: &str, bytes: &[u8]) -> Self {
        self.push(name, bytes, true)
    }

    /// Writes the ZIP64 end records, and each entry's ZIP64 extended-information extra field, with
    /// the 32-bit sizes and offset of its headers set to `0xFFFFFFFF`.
    #[must_use]
    pub fn zip64(mut self) -> Self {
        self.zip64 = true;
        self
    }

    /// Declares, for the entry added last, an uncompressed size other than its bytes' length.
    #[must_use]
    pub fn declared_size(mut self, size: u64) -> Self {
        if let Some(item) = self.items.last_mut() {
            item.declared_size = Some(size);
        }
        self
    }

    /// Declares, for the entry added last, a CRC-32 other than its bytes'.
    #[must_use]
    pub fn declared_crc(mut self, crc: u32) -> Self {
        if let Some(item) = self.items.last_mut() {
            item.declared_crc = Some(crc);
        }
        self
    }

    /// The zip.
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for item in &self.items {
            let offset = out.len() as u64;
            let (method, data) = if item.deflate {
                (8u16, deflate(&item.bytes))
            } else {
                (0, item.bytes.clone())
            };
            let size = item.declared_size.unwrap_or(item.bytes.len() as u64);
            let crc = item.declared_crc.unwrap_or_else(|| crc32(&item.bytes));
            let compressed = data.len() as u64;
            let name = item.name.as_bytes();
            let name_len = u16::try_from(name.len()).unwrap_or(u16::MAX);

            out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0x0800u16.to_le_bytes());
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&[0, 0, 0x21, 0]);
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&small(compressed).to_le_bytes());
            out.extend_from_slice(&small(size).to_le_bytes());
            out.extend_from_slice(&name_len.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name);
            out.extend_from_slice(&data);

            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0x0800u16.to_le_bytes());
            central.extend_from_slice(&method.to_le_bytes());
            central.extend_from_slice(&[0, 0, 0x21, 0]);
            central.extend_from_slice(&crc.to_le_bytes());
            let (c32, s32, o32) = if self.zip64 {
                (u32::MAX, u32::MAX, u32::MAX)
            } else {
                (small(compressed), small(size), small(offset))
            };
            central.extend_from_slice(&c32.to_le_bytes());
            central.extend_from_slice(&s32.to_le_bytes());
            central.extend_from_slice(&name_len.to_le_bytes());
            let extra: &[u8] = &if self.zip64 {
                let mut extra = Vec::new();
                extra.extend_from_slice(&1u16.to_le_bytes());
                extra.extend_from_slice(&24u16.to_le_bytes());
                extra.extend_from_slice(&size.to_le_bytes());
                extra.extend_from_slice(&compressed.to_le_bytes());
                extra.extend_from_slice(&offset.to_le_bytes());
                extra
            } else {
                Vec::new()
            };
            central.extend_from_slice(&(extra.len() as u16).to_le_bytes());
            central.extend_from_slice(&[0; 10]);
            central.extend_from_slice(&o32.to_le_bytes());
            central.extend_from_slice(name);
            central.extend_from_slice(extra);
        }

        let central_offset = out.len() as u64;
        out.extend_from_slice(&central);
        let count = self.items.len() as u64;
        if self.zip64 {
            let record = out.len() as u64;
            out.extend_from_slice(&0x0606_4b50u32.to_le_bytes());
            out.extend_from_slice(&44u64.to_le_bytes());
            out.extend_from_slice(&[45, 0, 45, 0]);
            out.extend_from_slice(&[0; 8]);
            out.extend_from_slice(&count.to_le_bytes());
            out.extend_from_slice(&count.to_le_bytes());
            out.extend_from_slice(&(central.len() as u64).to_le_bytes());
            out.extend_from_slice(&central_offset.to_le_bytes());
            out.extend_from_slice(&0x0706_4b50u32.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&record.to_le_bytes());
            out.extend_from_slice(&1u32.to_le_bytes());
        }
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        let (entries, size, offset) = if self.zip64 {
            (0xFFFF, u32::MAX, u32::MAX)
        } else {
            (
                u16::try_from(count).unwrap_or(u16::MAX),
                small(central.len() as u64),
                small(central_offset),
            )
        };
        out.extend_from_slice(&entries.to_le_bytes());
        out.extend_from_slice(&entries.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    /// Writes the zip to `path`, which must not exist.
    pub fn write(&self, path: &Path) -> Result<()> {
        fs::create_file(path, &self.bytes())
    }

    fn push(mut self, name: &str, bytes: &[u8], deflate: bool) -> Self {
        self.items.push(Item {
            name: name.to_owned(),
            bytes: bytes.to_vec(),
            deflate,
            declared_size: None,
            declared_crc: None,
        });
        self
    }
}

/// A zip of `(name, bytes, deflate)` entries, each stored or deflated as flagged.
#[must_use]
pub fn zip_bytes(entries: &[(&str, &[u8], bool)]) -> Vec<u8> {
    entries
        .iter()
        .fold(BundleFixture::new(), |fixture, (name, bytes, deflate)| {
            fixture.push(name, bytes, *deflate)
        })
        .bytes()
}

fn small(value: u64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = Crc::new();
    crc.update(bytes);
    crc.sum()
}

fn deflate(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    // A write to memory does not fail.
    let _ = encoder.write_all(bytes);
    encoder.finish().unwrap_or_default()
}
