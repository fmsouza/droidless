//! A zip unpacked into a directory, refusing anything that would land outside it.

use std::path::{Path, PathBuf};

use droidless_core::{Error, Result, Stage, fs, quoted};

use crate::zip::{Archive, Entry, Refusal};

/// What an extraction may take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtractLimits {
    /// The most the entries' declared sizes may add up to.
    pub max_total: u64,
    /// The most entries the archive may list.
    pub max_entries: usize,
}

/// What an extraction wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extracted {
    /// Regular files written.
    pub files: usize,
    /// Bytes in them.
    pub bytes: u64,
}

const FIX: &str = "download it again";

const UNIX: u16 = 3;
const S_IFMT: u32 = 0o170_000;
const S_IFLNK: u32 = 0o120_000;

/// An entry checked and ready to write: where it goes, below the destination.
struct Planned<'a> {
    entry: &'a Entry,
    segments: Vec<&'a str>,
    directory: bool,
    mode: u32,
}

/// Unpacks `archive` into `dest`, which must not exist, dropping the first `strip` segments of
/// every name (1 for the tools' `cmdline-tools/`).
///
/// An entry whose name is empty, holds NUL or `\`, climbs with `..`, starts with `/` or a drive
/// prefix, or is a symlink, stops the whole extraction before anything is written, as do declared
/// sizes or an entry count over `limits`. Entries stream through 64 KiB buffers, their sizes and
/// CRC-32 checked as they go. Files are written into `<dest>.partial`, which is renamed to `dest`
/// at the end and removed again on any failure, so `dest` holds all of the archive or nothing.
pub fn extract_zip(
    archive: &Path,
    dest: &Path,
    strip: usize,
    limits: ExtractLimits,
) -> Result<Extracted> {
    let refusal = Refusal {
        stage: Stage::Sdk,
        noun: "readable archive",
        fix: FIX,
    };
    let mut zip = Archive::open_as(archive, refusal)?;
    let entries: Vec<Entry> = zip.entries().to_vec();
    let plan = plan(archive, &entries, strip, limits)?;

    let mut name = dest.file_name().unwrap_or_default().to_owned();
    name.push(".partial");
    let partial = dest.with_file_name(name);
    fs::remove_tree(&partial)?;
    fs::create_dirs(&partial)?;
    let written = write_all(&mut zip, &plan, &partial, limits).and_then(|extracted| {
        fs::rename(&partial, dest)?;
        Ok(extracted)
    });
    if written.is_err() {
        let _ = fs::remove_tree(&partial);
    }
    written
}

/// Checks every entry and the totals, before anything is written.
fn plan<'a>(
    archive: &Path,
    entries: &'a [Entry],
    strip: usize,
    limits: ExtractLimits,
) -> Result<Vec<Planned<'a>>> {
    let will_not = |why: String| {
        Error::new(
            Stage::Sdk,
            format!(
                "{} holds an entry droidless will not extract ({why})",
                archive.display()
            ),
        )
        .with_fix(FIX)
    };
    if entries.len() > limits.max_entries {
        return Err(will_not(format!(
            "it lists {} entries, over the {} limit",
            entries.len(),
            limits.max_entries
        )));
    }
    let declared = entries
        .iter()
        .fold(0u64, |sum, entry| sum.saturating_add(entry.size));
    if declared > limits.max_total {
        return Err(Error::new(
            Stage::Sdk,
            format!(
                "{} holds {declared} declared bytes, over the {} byte limit",
                archive.display(),
                limits.max_total
            ),
        )
        .with_fix(FIX));
    }

    let mut plan = Vec::new();
    for entry in entries {
        let shown = quoted(&entry.name, 80);
        let name = entry.name.as_str();
        if name.is_empty() {
            return Err(will_not("a name is empty".to_owned()));
        }
        if name.contains('\0') {
            return Err(will_not(format!("name {shown} holds NUL")));
        }
        if name.contains('\\') {
            return Err(will_not(format!("name {shown} holds a backslash")));
        }
        if name.starts_with('/') || name.split('/').any(|part| part == "..") {
            return Err(will_not(format!(
                "name {shown} climbs out of its directory"
            )));
        }
        if name.split('/').any(has_drive_prefix) {
            return Err(will_not(format!("name {shown} has a drive prefix")));
        }
        let unix = entry.made_by >> 8 == UNIX;
        let mode = entry.external >> 16;
        if unix && mode & S_IFMT == S_IFLNK {
            return Err(will_not(format!("{shown} is a symlink")));
        }
        let directory = name.ends_with('/');
        let segments: Vec<&str> = name
            .split('/')
            .filter(|part| !part.is_empty() && *part != ".")
            .skip(strip)
            .collect();
        if segments.is_empty() {
            if directory {
                continue;
            }
            return Err(will_not(format!(
                "{shown} is not inside the {strip} directory level(s) being dropped"
            )));
        }
        plan.push(Planned {
            entry,
            segments,
            directory,
            mode: if unix && mode & 0o111 != 0 {
                0o755
            } else {
                0o644
            },
        });
    }
    Ok(plan)
}

/// Whether a path segment starts like `C:`.
fn has_drive_prefix(segment: &str) -> bool {
    let mut chars = segment.chars();
    matches!((chars.next(), chars.next()), (Some(letter), Some(':')) if letter.is_ascii_alphabetic())
}

/// Writes the plan below `root`.
fn write_all(
    zip: &mut Archive,
    plan: &[Planned<'_>],
    root: &Path,
    limits: ExtractLimits,
) -> Result<Extracted> {
    let mut extracted = Extracted { files: 0, bytes: 0 };
    for item in plan {
        let mut path: PathBuf = root.to_path_buf();
        for segment in &item.segments {
            path.push(segment);
        }
        if item.directory {
            fs::create_dirs(&path)?;
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dirs(parent)?;
        }
        let mut file = fs::create_with_mode(&path, item.mode)?;
        let bytes = zip.copy_entry(item.entry, &mut file, limits.max_total)?;
        file.sync_all().map_err(|e| {
            Error::new(Stage::Config, format!("{}: {e}", path.display()))
                .with_fix("check the disk has room and is yours, then try again")
        })?;
        extracted.files += 1;
        extracted.bytes += bytes;
    }
    Ok(extracted)
}

#[cfg(test)]
#[path = "extract_test.rs"]
mod tests;
