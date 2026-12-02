//! A bundle read: its manifest, its native code, its page-size alignment and its signer.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use droidless_core::{Error, Result, Stage, fs, quoted};
use sha2::{Digest, Sha256};

use crate::config::read_alignment;
use crate::elf::{HEADERS_MAX, smallest_load_align};
use crate::manifest::{Manifest, read_manifest};
use crate::signer::{Signer, read_signer};
use crate::zip::{Archive, Entry, MAX_ENTRY, bad};

/// What a release needs to know of an `.aab`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleInfo {
    pub path: PathBuf,
    pub sha256: String,
    pub modules: Vec<String>,
    pub manifest: Manifest,
    pub abis: Vec<String>,
    pub page_size: PageSize,
    pub signer: Option<Signer>,
}

/// Whether the bundle's 64-bit code supports 16 KB pages.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageSize {
    pub libraries: Vec<LibraryAlignment>,
    pub zip: ZipAlignment,
}

/// The alignment of one library's loadable segments.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryAlignment {
    pub path: String,
    pub smallest_align: u64,
    pub ok: bool,
}

/// What `BundleConfig.pb` asks of the zip alignment of native libraries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ZipAlignment {
    Compressed,
    Aligned16K,
    Aligned64K,
    Aligned4K,
    Unspecified,
    /// A `PageAlignment` value this droidless does not know; it counts as failing.
    Unknown(u64),
}

/// The smallest `p_align` that 16 KB pages allow.
pub(crate) const PAGE_16K: u64 = 16384;
/// The 64-bit ABIs, the only ones the 16 KB rule is for.
pub(crate) const ABIS_64: [&str; 2] = ["arm64-v8a", "x86_64"];
const BASE_MANIFEST: &str = "base/manifest/AndroidManifest.xml";
const CONFIG: &str = "BundleConfig.pb";
/// How much of the file is hashed at a time.
const HASH_CHUNK: usize = 1024 * 1024;

impl PageSize {
    /// Whether the bundle passes the 16 KB rule: no 64-bit code, or every loadable segment of it
    /// aligned to 16 KB and its libraries stored compressed or 16 KB aligned in the zip.
    #[must_use]
    pub fn passes(&self) -> bool {
        !self.has_64_bit_code()
            || (self.libraries.iter().all(|library| library.ok)
                && matches!(
                    self.zip,
                    ZipAlignment::Compressed | ZipAlignment::Aligned16K | ZipAlignment::Aligned64K
                ))
    }

    /// Whether the bundle holds a library for a 64-bit ABI.
    #[must_use]
    pub fn has_64_bit_code(&self) -> bool {
        !self.libraries.is_empty()
    }

    /// What fails the rule, one line each.
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        if !self.has_64_bit_code() {
            return Vec::new();
        }
        let mut problems: Vec<String> = self
            .libraries
            .iter()
            .filter(|library| !library.ok)
            .map(|library| {
                format!(
                    "{} has a loadable segment aligned to {} bytes; 16 KB pages need {PAGE_16K} or more",
                    quoted(&library.path, 80),
                    library.smallest_align
                )
            })
            .collect();
        let stated = match self.zip {
            ZipAlignment::Aligned4K => Some("PAGE_ALIGNMENT_4K".to_owned()),
            ZipAlignment::Unspecified => Some("PAGE_ALIGNMENT_UNSPECIFIED".to_owned()),
            ZipAlignment::Unknown(value) => {
                problems.push(format!(
                    "BundleConfig.pb stores native libraries uncompressed with page alignment \
                     {value}, which droidless does not know — update droidless, or build with \
                     PAGE_ALIGNMENT_16K"
                ));
                None
            }
            ZipAlignment::Compressed | ZipAlignment::Aligned16K | ZipAlignment::Aligned64K => None,
        };
        if let Some(stated) = stated {
            problems.push(format!(
                "BundleConfig.pb stores native libraries uncompressed with {stated}; \
                 use PAGE_ALIGNMENT_16K (Android Gradle Plugin 8.5.1 or later, or useLegacyPackaging)"
            ));
        }
        problems
    }
}

/// Reads the bundle at `path`: its base manifest, `BundleConfig.pb`, the headers of its 64-bit
/// libraries and its signature block.
///
/// # Errors
///
/// Fails in the `check` stage when the file is not a readable bundle.
pub fn read_bundle(path: &Path) -> Result<BundleInfo> {
    let mut archive = Archive::open(path)?;
    let entry = archive.find(BASE_MANIFEST).cloned().ok_or_else(|| {
        Error::new(
            Stage::Check,
            format!("{} has no base module manifest", path.display()),
        )
        .with_fix("is it an .aab?")
    })?;
    let bytes = archive.read(&entry, MAX_ENTRY)?;
    let manifest =
        read_manifest(&bytes).map_err(|why| bad(path, format!("{BASE_MANIFEST}: {why}")))?;

    let mut modules = BTreeSet::new();
    let mut abis = BTreeSet::new();
    let mut libraries = Vec::new();
    for entry in archive.entries() {
        let parts: Vec<&str> = entry.name.split('/').collect();
        match parts.as_slice() {
            [module, "manifest", "AndroidManifest.xml"] => {
                modules.insert((*module).to_owned());
            }
            [_, "lib", abi, file] if !file.is_empty() => {
                abis.insert((*abi).to_owned());
                if ABIS_64.contains(abi) && file.ends_with(".so") {
                    libraries.push(entry.clone());
                }
            }
            _ => {}
        }
    }
    libraries.sort_by(|a, b| a.name.cmp(&b.name));
    let aligned = library_alignments(&mut archive, &libraries)?;
    let zip = match archive.find(CONFIG).cloned() {
        Some(config) => {
            let bytes = archive.read(&config, MAX_ENTRY)?;
            read_alignment(&bytes).map_err(|why| bad(path, format!("{CONFIG}: {why}")))?
        }
        None => ZipAlignment::Compressed,
    };
    let signer = read_signer(&mut archive)?;
    Ok(BundleInfo {
        path: path.to_path_buf(),
        sha256: file_sha256(path)?,
        modules: modules.into_iter().collect(),
        manifest,
        abis: abis.into_iter().collect(),
        page_size: PageSize {
            libraries: aligned,
            zip,
        },
        signer,
    })
}

/// The smallest segment alignment of each library, read from its ELF program headers.
pub(crate) fn library_alignments(
    archive: &mut Archive,
    libraries: &[Entry],
) -> Result<Vec<LibraryAlignment>> {
    let path = archive.path().to_path_buf();
    let mut aligned = Vec::new();
    for library in libraries {
        let headers = archive.read_prefix(library, HEADERS_MAX)?;
        let smallest_align =
            smallest_load_align(archive.refusal(), &path, &library.name, &headers)?;
        aligned.push(LibraryAlignment {
            path: library.name.clone(),
            smallest_align,
            ok: smallest_align >= PAGE_16K,
        });
    }
    Ok(aligned)
}

/// The SHA-256 of the file, lower-case hex, read a megabyte at a time.
pub(crate) fn file_sha256(path: &Path) -> Result<String> {
    let mut file = fs::open(path)?;
    let mut hasher = Sha256::new();
    let mut offset = 0;
    while offset < file.len() {
        let bytes = file.read_at(offset, HASH_CHUNK)?;
        if bytes.is_empty() {
            break;
        }
        offset += u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        hasher.update(&bytes);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

#[cfg(test)]
#[path = "bundle_test.rs"]
mod tests;
