//! An Android App Bundle read without Java: its zip, its manifest, its native libraries and its
//! signer.

mod bundle;
mod config;
mod elf;
mod extract;
mod manifest;
mod signer;
mod wire;
mod zip;

pub use bundle::{BundleInfo, LibraryAlignment, PageSize, ZipAlignment, read_bundle};
pub use extract::{ExtractLimits, Extracted, extract_zip};
pub use manifest::{Attr, Manifest, Sdk};
pub use signer::Signer;
