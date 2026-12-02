//! An APK read: its binary manifest, its native code and its 16 KB alignment, and its signer.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use droidless_core::{Error, Result, Stage};

use crate::axml::{MAX_MANIFEST, read_binary_manifest};
use crate::bundle::{
    ABIS_64, BundleInfo, PAGE_16K, PageSize, ZipAlignment, file_sha256, library_alignments,
    read_bundle,
};
use crate::manifest::Manifest;
use crate::signer::{Signer, read_signer};
use crate::signing_block::read_signing_block;
use crate::zip::{Archive, Method, Refusal};

/// What a release needs to know of an `.apk`.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApkInfo {
    pub path: PathBuf,
    pub sha256: String,
    pub manifest: Manifest,
    pub abis: Vec<String>,
    /// The 64-bit libraries' segment alignment. `zip` says how they are stored: `compressed` when
    /// none is stored, `aligned16K` when every stored one starts on a 16 KB boundary, else
    /// `unspecified`, so that [`PageSize::passes`] holds for an APK too.
    pub page_size: PageSize,
    /// The stored 64-bit libraries whose data does not start on a 16 KB boundary.
    pub misaligned_libraries: Vec<String>,
    /// The signer of the newest scheme found: v3, else v2, else v1.
    pub signer: Option<Signer>,
    /// The signature schemes found, of 1 (`META-INF`), 2 and 3, in order.
    pub schemes: Vec<u8>,
}

/// An `.aab` or an `.apk`.
#[derive(Debug, Clone)]
pub enum Artifact {
    Bundle(BundleInfo),
    Apk(ApkInfo),
}

const MANIFEST: &str = "AndroidManifest.xml";
const BUNDLE_CONFIG: &str = "BundleConfig.pb";
const BASE_MANIFEST: &str = "base/manifest/AndroidManifest.xml";

/// Reads the APK at `path`: its binary manifest, the headers of its 64-bit libraries and where
/// their data starts, its `META-INF` signature and its APK Signing Block.
///
/// # Errors
///
/// Fails in the `check` stage when the file is not a readable APK.
pub fn read_apk(path: &Path) -> Result<ApkInfo> {
    let mut archive = Archive::open_as(path, Refusal::APK)?;
    let refusal = archive.refusal();
    let entry = archive
        .find(MANIFEST)
        .cloned()
        .ok_or_else(|| refusal.error(path, format!("it has no {MANIFEST} at its root")))?;
    let bytes = archive.read(&entry, MAX_MANIFEST as u64)?;
    let manifest = read_binary_manifest(&bytes)
        .map_err(|why| refusal.error(path, format!("{MANIFEST}: {why}")))?;

    let mut abis = BTreeSet::new();
    let mut libraries = Vec::new();
    for entry in archive.entries() {
        let parts: Vec<&str> = entry.name.split('/').collect();
        if let ["lib", abi, file] = parts.as_slice()
            && !file.is_empty()
        {
            abis.insert((*abi).to_owned());
            if ABIS_64.contains(abi) && file.ends_with(".so") {
                libraries.push(entry.clone());
            }
        }
    }
    libraries.sort_by(|a, b| a.name.cmp(&b.name));
    let aligned = library_alignments(&mut archive, &libraries)?;
    let mut stored = 0usize;
    let mut misaligned = Vec::new();
    for library in libraries.iter().filter(|l| l.method == Method::Stored) {
        stored += 1;
        if archive.data_offset(library)? % PAGE_16K != 0 {
            misaligned.push(library.name.clone());
        }
    }
    let zip = match (stored, misaligned.is_empty()) {
        (0, _) => ZipAlignment::Compressed,
        (_, true) => ZipAlignment::Aligned16K,
        (_, false) => ZipAlignment::Unspecified,
    };

    let v1 = read_signer(&mut archive)?;
    let block = read_signing_block(&mut archive)?;
    let schemes = [
        (1, v1.is_some()),
        (2, block.v2.is_some()),
        (3, block.v3.is_some()),
    ]
    .iter()
    .filter(|(_, found)| *found)
    .map(|(scheme, _)| *scheme)
    .collect();
    Ok(ApkInfo {
        path: path.to_path_buf(),
        sha256: file_sha256(path)?,
        manifest,
        abis: abis.into_iter().collect(),
        page_size: PageSize {
            libraries: aligned,
            zip,
        },
        misaligned_libraries: misaligned,
        signer: block.v3.or(block.v2).or(v1),
        schemes,
    })
}

/// Reads the `.aab` or `.apk` at `path`, told apart by its entries: `BundleConfig.pb` or a base
/// module manifest makes a bundle, an `AndroidManifest.xml` at the root an APK.
///
/// # Errors
///
/// Fails in the `check` stage when the file is neither, or cannot be read as the one it is.
pub fn read_artifact(path: &Path) -> Result<Artifact> {
    const NEITHER: Refusal = Refusal {
        stage: Stage::Check,
        noun: "readable .aab or .apk",
        fix: "pass an .aab or an .apk file",
    };
    let archive = Archive::open_as(path, NEITHER)?;
    if archive.find(BUNDLE_CONFIG).is_some() || archive.find(BASE_MANIFEST).is_some() {
        return read_bundle(path).map(Artifact::Bundle);
    }
    if archive.find(MANIFEST).is_some() {
        return read_apk(path).map(Artifact::Apk);
    }
    Err(Error::new(
        Stage::Check,
        format!(
            "{} is neither an .aab nor an .apk: it holds no {BUNDLE_CONFIG} and no {MANIFEST}",
            path.display()
        ),
    )
    .with_fix(NEITHER.fix))
}

#[cfg(test)]
#[path = "apk_test.rs"]
mod tests;
