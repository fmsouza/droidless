//! The listing's images: their types, and the format and size read from a file's header.

use std::path::PathBuf;

use sha2::{Digest, Sha256};

/// An image type Play stores (D7), in the order of the pinned discovery document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ImageKind {
    PhoneScreenshots,
    SevenInchScreenshots,
    TenInchScreenshots,
    TvScreenshots,
    WearScreenshots,
    Icon,
    FeatureGraphic,
    TvBanner,
}

impl ImageKind {
    pub const ALL: [Self; 8] = [
        Self::PhoneScreenshots,
        Self::SevenInchScreenshots,
        Self::TenInchScreenshots,
        Self::TvScreenshots,
        Self::WearScreenshots,
        Self::Icon,
        Self::FeatureGraphic,
        Self::TvBanner,
    ];

    /// Google's name, which is also the screenshots' directory name.
    #[must_use]
    pub const fn wire(self) -> &'static str {
        match self {
            Self::PhoneScreenshots => "phoneScreenshots",
            Self::SevenInchScreenshots => "sevenInchScreenshots",
            Self::TenInchScreenshots => "tenInchScreenshots",
            Self::TvScreenshots => "tvScreenshots",
            Self::WearScreenshots => "wearScreenshots",
            Self::Icon => "icon",
            Self::FeatureGraphic => "featureGraphic",
            Self::TvBanner => "tvBanner",
        }
    }

    #[must_use]
    pub fn from_wire(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.wire() == name)
    }

    /// The file stem of a type that holds one image; `None` for screenshots.
    #[must_use]
    pub const fn single_stem(self) -> Option<&'static str> {
        match self {
            Self::Icon => Some("icon"),
            Self::FeatureGraphic => Some("feature_graphic"),
            Self::TvBanner => Some("tv_banner"),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
}

impl ImageFormat {
    #[must_use]
    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
        }
    }

    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
        }
    }
}

/// What an image's header says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageInfo {
    pub format: ImageFormat,
    pub width: u32,
    pub height: u32,
    pub alpha: bool,
}

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The format, size and transparency of a PNG or JPEG from its header; `None` for anything
/// else, an empty size or a truncated header. The bytes are untrusted: nothing here indexes or
/// reads past the input, and every scan step moves forward.
#[must_use]
pub fn image_info(bytes: &[u8]) -> Option<ImageInfo> {
    if bytes.starts_with(PNG_SIGNATURE) {
        png_info(bytes)
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        jpeg_info(bytes)
    } else {
        None
    }
}

fn be_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let end = at.checked_add(4)?;
    Some(u32::from_be_bytes(bytes.get(at..end)?.try_into().ok()?))
}

fn be_u16(bytes: &[u8], at: usize) -> Option<u16> {
    let end = at.checked_add(2)?;
    Some(u16::from_be_bytes(bytes.get(at..end)?.try_into().ok()?))
}

fn png_info(bytes: &[u8]) -> Option<ImageInfo> {
    // The signature, then IHDR: length (4), name (4), width, height, depth, colour type.
    if bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    let width = be_u32(bytes, 16)?;
    let height = be_u32(bytes, 20)?;
    let colour = *bytes.get(25)?;
    bytes.get(24)?;
    if width == 0 || height == 0 {
        return None;
    }
    let mut alpha = matches!(colour, 4 | 6);
    // After IHDR's data and checksum: chunks until the image data, which a transparency chunk
    // must come before.
    let mut at: usize = 33;
    while !alpha {
        let (Some(length), Some(name)) = (
            be_u32(bytes, at),
            bytes.get(at.saturating_add(4)..at.saturating_add(8)),
        ) else {
            break;
        };
        match name {
            b"tRNS" => alpha = true,
            b"IDAT" | b"IEND" => break,
            _ => {}
        }
        let step = usize::try_from(length).ok().and_then(|n| n.checked_add(12));
        match step.and_then(|step| at.checked_add(step)) {
            Some(next) => at = next,
            None => break,
        }
    }
    Some(ImageInfo {
        format: ImageFormat::Png,
        width,
        height,
        alpha,
    })
}

fn jpeg_info(bytes: &[u8]) -> Option<ImageInfo> {
    let mut at: usize = 2;
    loop {
        if *bytes.get(at)? != 0xff {
            return None;
        }
        let marker = *bytes.get(at.checked_add(1)?)?;
        match marker {
            // Fill bytes before a marker.
            0xff => at = at.checked_add(1)?,
            // Markers with no length: TEM, RSTn.
            0x01 | 0xd0..=0xd7 => at = at.checked_add(2)?,
            // EOI, SOS: no frame header came first.
            0xd9 | 0xda => return None,
            0xc0..=0xcf if !matches!(marker, 0xc4 | 0xc8 | 0xcc) => {
                let height = u32::from(be_u16(bytes, at.checked_add(5)?)?);
                let width = u32::from(be_u16(bytes, at.checked_add(7)?)?);
                if width == 0 || height == 0 {
                    return None;
                }
                return Some(ImageInfo {
                    format: ImageFormat::Jpeg,
                    width,
                    height,
                    alpha: false,
                });
            }
            _ => {
                let length = usize::from(be_u16(bytes, at.checked_add(2)?)?);
                if length < 2 {
                    return None;
                }
                at = at.checked_add(2)?.checked_add(length)?;
            }
        }
    }
}

/// An image file read from disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageFile {
    pub path: PathBuf,
    pub size: u64,
    /// Lower-case hex SHA-256 of the file's bytes.
    pub sha256: String,
    /// `None` when the header is not a PNG or JPEG one.
    pub info: Option<ImageInfo>,
}

/// The SHA-256 of `bytes`, in lower-case hex.
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
#[path = "image_test.rs"]
mod tests;
