//! An Android App Bundle or APK read without Java: its zip, its manifest, its native libraries
//! and its signer; and an X.509 certificate.

mod apk;
mod axml;
mod bundle;
mod certificate;
mod config;
mod elf;
mod extract;
mod manifest;
mod signer;
mod signing_block;
mod wire;
mod zip;

pub use apk::{ApkInfo, Artifact, read_apk, read_artifact};
pub use bundle::{BundleInfo, LibraryAlignment, PageSize, ZipAlignment, read_bundle};
pub use certificate::{Certificate, KeyAlgorithm};
pub use extract::{ExtractLimits, Extracted, extract_zip};
pub use manifest::{Attr, Manifest, Sdk};
pub use signer::Signer;
