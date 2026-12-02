//! The zip of a bundle: the central directory and the entries, read from untrusted bytes.

use std::collections::HashSet;
use std::io::{self, Read, Write};
use std::path::Path;

use droidless_core::{Error, Result, Stage, fs, quoted};
use flate2::{Crc, read::DeflateDecoder};

/// The most an entry is read whole to: its inflated size.
pub(crate) const MAX_ENTRY: u64 = 16 * 1024 * 1024;

/// How an entry's bytes are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Method {
    Stored,
    Deflated,
    Other(u16),
}

/// One entry of the central directory.
#[derive(Debug, Clone)]
pub(crate) struct Entry {
    pub name: String,
    pub method: Method,
    pub compressed: u64,
    pub size: u64,
    pub crc32: u32,
    /// The "version made by" field: the host system is its high byte (3 is Unix).
    pub made_by: u16,
    /// The external attributes: a Unix file mode in their high 16 bits when made by Unix.
    pub external: u32,
    header: u64,
}

/// A zip opened for reading entries.
#[derive(Debug)]
pub(crate) struct Archive {
    file: fs::OpenFile,
    entries: Vec<Entry>,
    refusal: Refusal,
    /// Where the central directory starts: an APK Signing Block ends right before it.
    directory_offset: u64,
}

/// How a refused zip is reported: `[<stage>] <path> is not a <noun>: <what> — <fix>`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Refusal {
    pub stage: Stage,
    pub noun: &'static str,
    pub fix: &'static str,
}

impl Refusal {
    /// A bundle read for a check, as M5 refuses one.
    pub(crate) const BUNDLE: Self = Self {
        stage: Stage::Check,
        noun: "readable bundle",
        fix: "build it again, or pass the .aab file",
    };

    /// An APK read for `inspect` or a check.
    pub(crate) const APK: Self = Self {
        stage: Stage::Check,
        noun: "readable APK",
        fix: "build it again, or pass the .apk file",
    };

    /// The error for a refused zip at `path`.
    pub(crate) fn error(self, path: &Path, what: impl AsRef<str>) -> Error {
        Error::new(
            self.stage,
            format!(
                "{} is not a {}: {}",
                path.display(),
                self.noun,
                quoted(what.as_ref(), 200)
            ),
        )
        .with_fix(self.fix)
    }
}

/// The end of central directory is looked for in this many of the file's last bytes: its 22 bytes
/// and a comment of at most 65 535.
const EOCD_WINDOW: u64 = 65_557;
/// The most the central directory may take.
const MAX_DIRECTORY: u64 = 64 * 1024 * 1024;
/// The most entries a zip may list.
const MAX_ENTRIES: u64 = 100_000;
/// How much of an entry is fetched from the file at a time while inflating.
const CHUNK: usize = 64 * 1024;

const EOCD: u32 = 0x0605_4b50;
const EOCD64_LOCATOR: u32 = 0x0706_4b50;
const EOCD64: u32 = 0x0606_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const LOCAL: u32 = 0x0403_4b50;

/// A refusal: `[check] <path> is not a readable bundle: <what> — build it again, or pass the .aab file`.
pub(crate) fn bad(path: &Path, what: impl AsRef<str>) -> Error {
    Refusal::BUNDLE.error(path, what)
}

/// Little-endian numbers read from a slice, never out of range.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bytes<'a>(pub(crate) &'a [u8]);

impl Bytes<'_> {
    pub(crate) fn take<const N: usize>(&self, at: usize) -> Option<[u8; N]> {
        let end = at.checked_add(N)?;
        self.0.get(at..end)?.try_into().ok()
    }

    pub(crate) fn u16(&self, at: usize) -> Option<u16> {
        self.take(at).map(u16::from_le_bytes)
    }

    pub(crate) fn u32(&self, at: usize) -> Option<u32> {
        self.take(at).map(u32::from_le_bytes)
    }

    pub(crate) fn u64(&self, at: usize) -> Option<u64> {
        self.take(at).map(u64::from_le_bytes)
    }

    pub(crate) fn slice(&self, at: usize, len: usize) -> Option<&[u8]> {
        self.0.get(at..at.checked_add(len)?)
    }
}

/// Where the central directory is and how many entries it lists.
#[derive(Debug, Clone, Copy)]
struct Directory {
    offset: u64,
    size: u64,
    count: u64,
}

impl Archive {
    /// Opens a zip and reads its central directory; no entry is read yet.
    pub(crate) fn open(path: &Path) -> Result<Self> {
        Self::open_as(path, Refusal::BUNDLE)
    }

    /// As [`Archive::open`], with a refusal reported as `refusal` says.
    pub(crate) fn open_as(path: &Path, refusal: Refusal) -> Result<Self> {
        let mut file = fs::open(path).map_err(|e| refusal.error(path, e.cause()))?;
        let directory = find_directory(path, &mut file, refusal)?;
        let central = file
            .read_at(
                directory.offset,
                usize::try_from(directory.size).unwrap_or(0),
            )
            .map_err(|e| refusal.error(path, e.cause()))?;
        if u64::try_from(central.len()).ok() != Some(directory.size) {
            return Err(refusal.error(path, "the central directory is cut short"));
        }
        let entries = parse_entries(path, &central, directory.count, file.len(), refusal)?;
        Ok(Self {
            file,
            entries,
            refusal,
            directory_offset: directory.offset,
        })
    }

    /// How a refusal of this zip is reported.
    pub(crate) fn refusal(&self) -> Refusal {
        self.refusal
    }

    /// Where the central directory starts.
    pub(crate) fn directory_offset(&self) -> u64 {
        self.directory_offset
    }

    /// Up to `len` bytes of the file from `offset`: fewer at its end.
    pub(crate) fn read_at(&mut self, offset: u64, len: usize) -> Result<Vec<u8>> {
        let refusal = self.refusal;
        let path = self.file.path().to_path_buf();
        self.file
            .read_at(offset, len)
            .map_err(|e| refusal.error(&path, e.cause()))
    }

    /// The file the zip was opened from.
    pub(crate) fn path(&self) -> &Path {
        self.file.path()
    }

    /// The entries, in the order of the central directory.
    pub(crate) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The entry named `name`.
    pub(crate) fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.name == name)
    }

    /// The whole of an entry, its size and CRC-32 checked. An entry over `max` (or [`MAX_ENTRY`])
    /// is refused before anything is read.
    pub(crate) fn read(&mut self, entry: &Entry, max: u64) -> Result<Vec<u8>> {
        let refusal = self.refusal;
        let path = self.file.path().to_path_buf();
        let max = max.min(MAX_ENTRY);
        if entry.size > max {
            return Err(refusal.error(
                &path,
                format!(
                    "entry {} is {} bytes, over the {max} byte limit",
                    quoted(&entry.name, 80),
                    entry.size
                ),
            ));
        }
        let wanted = entry.size;
        let bytes = self.inflate(entry, wanted.saturating_add(1))?;
        if u64::try_from(bytes.len()).ok() != Some(entry.size) {
            return Err(refusal.error(
                &path,
                format!(
                    "entry {} does not inflate to its declared {} bytes",
                    quoted(&entry.name, 80),
                    entry.size
                ),
            ));
        }
        let mut crc = Crc::new();
        crc.update(&bytes);
        if crc.sum() != entry.crc32 {
            return Err(refusal.error(
                &path,
                format!("entry {} fails its checksum", quoted(&entry.name, 80)),
            ));
        }
        Ok(bytes)
    }

    /// The first `len` bytes of an entry (fewer when it is shorter), inflating no more than that.
    /// The size and CRC-32 are not checked: the rest is not read.
    pub(crate) fn read_prefix(&mut self, entry: &Entry, len: usize) -> Result<Vec<u8>> {
        let len = u64::try_from(len).unwrap_or(u64::MAX).min(MAX_ENTRY);
        self.inflate(entry, len.min(entry.size))
    }

    /// Up to `limit` bytes of an entry, inflated from the file chunk by chunk.
    fn inflate(&mut self, entry: &Entry, limit: u64) -> Result<Vec<u8>> {
        self.stream(entry, |source| {
            let mut out = Vec::new();
            source.take(limit).read_to_end(&mut out)?;
            Ok(out)
        })
    }

    /// The whole of an entry written to `sink` in 64 KiB blocks, however large: bounded memory.
    /// The bytes must come to the entry's declared size, and match its CRC-32, or this is an error
    /// (some bytes may already be in `sink`). An entry over `limit` is refused before any is read.
    /// Returns the bytes written.
    pub(crate) fn copy_entry(
        &mut self,
        entry: &Entry,
        sink: &mut dyn Write,
        limit: u64,
    ) -> Result<u64> {
        let path = self.file.path().to_path_buf();
        let refusal = self.refusal;
        let shown = quoted(&entry.name, 80);
        if entry.size > limit {
            return Err(refusal.error(
                &path,
                format!(
                    "entry {shown} is {} bytes, over the {limit} byte limit",
                    entry.size
                ),
            ));
        }
        let mut write_failure = None;
        let (total, crc) = self
            .stream(entry, |source| {
                let mut crc = Crc::new();
                let mut total = 0u64;
                let mut buffer = vec![0u8; CHUNK];
                // One byte more than declared shows an entry that inflates past its size.
                let mut source = source.take(entry.size.saturating_add(1));
                loop {
                    let read = source.read(&mut buffer)?;
                    let Some(block) = buffer.get(..read).filter(|block| !block.is_empty()) else {
                        return Ok((total, crc));
                    };
                    if let Err(e) = sink.write_all(block) {
                        write_failure = Some(e);
                        return Err(io::ErrorKind::Other.into());
                    }
                    crc.update(block);
                    total += u64::try_from(read).unwrap_or(0);
                }
            })
            .map_err(|e| match write_failure.take() {
                Some(cause) => Error::new(
                    Stage::Config,
                    format!("cannot write entry {shown} of {}: {cause}", path.display()),
                )
                .with_fix("check the disk has room and is yours, then try again"),
                None => e,
            })?;
        if total != entry.size {
            return Err(refusal.error(
                &path,
                format!(
                    "entry {shown} does not inflate to its declared {} bytes",
                    entry.size
                ),
            ));
        }
        if crc.sum() != entry.crc32 {
            return Err(refusal.error(&path, format!("entry {shown} fails its checksum")));
        }
        Ok(total)
    }

    /// Runs `run` over an entry's inflated bytes, read from the file chunk by chunk.
    fn stream<T>(
        &mut self,
        entry: &Entry,
        run: impl FnOnce(&mut dyn Read) -> io::Result<T>,
    ) -> Result<T> {
        let path = self.file.path().to_path_buf();
        let refusal = self.refusal;
        let data = self.data_offset(entry)?;
        let end = data
            .checked_add(entry.compressed)
            .filter(|end| *end <= self.file.len())
            .ok_or_else(|| {
                refusal.error(
                    &path,
                    format!(
                        "entry {} runs past the end of the file",
                        quoted(&entry.name, 80)
                    ),
                )
            })?;
        let source = Ranged {
            file: &mut self.file,
            position: data,
            end,
        };
        let result = match entry.method {
            Method::Stored => {
                if entry.compressed != entry.size {
                    return Err(refusal.error(
                        &path,
                        format!("stored entry {} has two sizes", quoted(&entry.name, 80)),
                    ));
                }
                let mut source = source;
                run(&mut source)
            }
            Method::Deflated => run(&mut DeflateDecoder::new(source)),
            Method::Other(code) => {
                return Err(refusal.error(
                    &path,
                    format!(
                        "entry {} uses compression method {code}, which droidless does not read",
                        quoted(&entry.name, 80)
                    ),
                ));
            }
        };
        result.map_err(|e| {
            refusal.error(
                &path,
                format!("entry {} cannot be read: {e}", quoted(&entry.name, 80)),
            )
        })
    }

    /// Where an entry's data starts: after its local header, whose own lengths count.
    pub(crate) fn data_offset(&mut self, entry: &Entry) -> Result<u64> {
        let refusal = self.refusal;
        let path = self.file.path().to_path_buf();
        let header = self
            .file
            .read_at(entry.header, 30)
            .map_err(|e| refusal.error(&path, e.cause()))?;
        let bytes = Bytes(&header);
        let local = || {
            refusal.error(
                &path,
                format!("entry {} has no local header", quoted(&entry.name, 80)),
            )
        };
        if bytes.u32(0) != Some(LOCAL) {
            return Err(local());
        }
        let name = u64::from(bytes.u16(26).ok_or_else(local)?);
        let extra = u64::from(bytes.u16(28).ok_or_else(local)?);
        entry
            .header
            .checked_add(30 + name + extra)
            .ok_or_else(local)
    }
}

/// A byte range of the file as a `Read`, fetched in chunks.
struct Ranged<'a> {
    file: &'a mut fs::OpenFile,
    position: u64,
    end: u64,
}

impl Read for Ranged<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.end.saturating_sub(self.position);
        let want = usize::try_from(left)
            .unwrap_or(usize::MAX)
            .min(buf.len())
            .min(CHUNK);
        if want == 0 {
            return Ok(0);
        }
        let bytes = self
            .file
            .read_at(self.position, want)
            .map_err(|e| io::Error::other(e.cause().to_owned()))?;
        if bytes.is_empty() {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let Some(target) = buf.get_mut(..bytes.len()) else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        target.copy_from_slice(&bytes);
        self.position += u64::try_from(bytes.len()).unwrap_or(0);
        Ok(bytes.len())
    }
}

impl std::fmt::Debug for Ranged<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ranged")
            .field("position", &self.position)
            .field("end", &self.end)
            .finish_non_exhaustive()
    }
}

/// Finds the end of central directory, through the ZIP64 records when the zip has them.
fn find_directory(path: &Path, file: &mut fs::OpenFile, refusal: Refusal) -> Result<Directory> {
    let len = file.len();
    let not_zip = || refusal.error(path, "it is not a zip file (no end of central directory)");
    if len < 22 {
        return Err(not_zip());
    }
    let window = len.min(EOCD_WINDOW);
    let tail_start = len - window;
    let tail = file
        .read_at(tail_start, usize::try_from(window).unwrap_or(0))
        .map_err(|e| refusal.error(path, e.cause()))?;
    let bytes = Bytes(&tail);
    let eocd = (0..=tail.len().saturating_sub(22))
        .rev()
        .find(|at| {
            bytes.u32(*at) == Some(EOCD)
                && bytes
                    .u16(at + 20)
                    .is_some_and(|comment| at + 22 + usize::from(comment) <= tail.len())
        })
        .ok_or_else(not_zip)?;
    let eocd_at = tail_start + eocd as u64;
    let short = || refusal.error(path, "the end of central directory is cut short");
    if bytes.u16(eocd + 4).ok_or_else(short)? != 0 || bytes.u16(eocd + 6).ok_or_else(short)? != 0 {
        return Err(refusal.error(path, "a zip in several parts is not supported"));
    }
    let count = u64::from(bytes.u16(eocd + 10).ok_or_else(short)?);
    let size = u64::from(bytes.u32(eocd + 12).ok_or_else(short)?);
    let offset = u64::from(bytes.u32(eocd + 16).ok_or_else(short)?);

    let locator = eocd
        .checked_sub(20)
        .filter(|at| bytes.u32(*at) == Some(EOCD64_LOCATOR));
    let directory = if let Some(at) = locator {
        let record = bytes.u64(at + 8).ok_or_else(short)?;
        let end = record.checked_add(56).filter(|end| *end <= eocd_at);
        let Some(end) = end else {
            return Err(refusal.error(path, "the ZIP64 record points outside the file"));
        };
        let raw = file
            .read_at(record, 56)
            .map_err(|e| refusal.error(path, e.cause()))?;
        let zip64 = Bytes(&raw);
        let corrupt = || refusal.error(path, "the ZIP64 end of central directory is cut short");
        if end - record != 56 || zip64.u32(0) != Some(EOCD64) {
            return Err(refusal.error(path, "the ZIP64 end of central directory is missing"));
        }
        Directory {
            count: zip64.u64(32).ok_or_else(corrupt)?,
            size: zip64.u64(40).ok_or_else(corrupt)?,
            offset: zip64.u64(48).ok_or_else(corrupt)?,
        }
    } else {
        Directory {
            offset,
            size,
            count,
        }
    };
    if directory.count > MAX_ENTRIES {
        return Err(refusal.error(
            path,
            format!(
                "it lists {} entries, over the {MAX_ENTRIES} limit",
                directory.count
            ),
        ));
    }
    if directory.size > MAX_DIRECTORY {
        return Err(refusal.error(
            path,
            format!(
                "its central directory is {} bytes, over the {MAX_DIRECTORY} byte limit",
                directory.size
            ),
        ));
    }
    let fits = directory
        .offset
        .checked_add(directory.size)
        .is_some_and(|end| end <= eocd_at);
    if !fits {
        return Err(refusal.error(
            path,
            "its central directory points past the end of the file",
        ));
    }
    Ok(directory)
}

/// The entries of a central directory, each checked.
fn parse_entries(
    path: &Path,
    central: &[u8],
    count: u64,
    file_len: u64,
    refusal: Refusal,
) -> Result<Vec<Entry>> {
    let bytes = Bytes(central);
    let cut = || refusal.error(path, "the central directory is cut short");
    let mut entries = Vec::new();
    let mut names = HashSet::new();
    let mut at = 0usize;
    for _ in 0..count {
        if bytes.u32(at).ok_or_else(cut)? != CENTRAL {
            return Err(refusal.error(path, "the central directory holds a bad entry"));
        }
        let flags = bytes.u16(at + 8).ok_or_else(cut)?;
        let made_by = bytes.u16(at + 4).ok_or_else(cut)?;
        let method = bytes.u16(at + 10).ok_or_else(cut)?;
        let crc32 = bytes.u32(at + 16).ok_or_else(cut)?;
        let compressed32 = bytes.u32(at + 20).ok_or_else(cut)?;
        let size32 = bytes.u32(at + 24).ok_or_else(cut)?;
        let name_len = usize::from(bytes.u16(at + 28).ok_or_else(cut)?);
        let extra_len = usize::from(bytes.u16(at + 30).ok_or_else(cut)?);
        let comment_len = usize::from(bytes.u16(at + 32).ok_or_else(cut)?);
        let external = bytes.u32(at + 38).ok_or_else(cut)?;
        let header32 = bytes.u32(at + 42).ok_or_else(cut)?;
        let name_at = at + 46;
        let name_bytes = bytes.slice(name_at, name_len).ok_or_else(cut)?;
        let extra = bytes.slice(name_at + name_len, extra_len).ok_or_else(cut)?;
        at = name_at + name_len + extra_len + comment_len;
        if at > central.len() {
            return Err(cut());
        }

        let name = String::from_utf8(name_bytes.to_vec())
            .map_err(|_| refusal.error(path, "an entry's name is not UTF-8"))?;
        let shown = quoted(&name, 80);
        if flags & 1 != 0 {
            return Err(refusal.error(path, format!("entry {shown} is encrypted")));
        }
        if name.starts_with('/') || name.split(['/', '\\']).any(|part| part == "..") {
            return Err(refusal.error(path, format!("entry {shown} climbs out of its directory")));
        }
        if !names.insert(name.clone()) {
            return Err(refusal.error(path, format!("entry {shown} appears twice")));
        }

        let wide = zip64_fields(extra, size32, compressed32, header32)
            .ok_or_else(|| refusal.error(path, format!("entry {shown} lacks its ZIP64 sizes")))?;
        let (size, compressed, header) = wide;
        if header >= file_len {
            return Err(refusal.error(
                path,
                format!("entry {shown} starts past the end of the file"),
            ));
        }
        entries.push(Entry {
            name,
            method: match method {
                0 => Method::Stored,
                8 => Method::Deflated,
                other => Method::Other(other),
            },
            compressed,
            size,
            crc32,
            made_by,
            external,
            header,
        });
    }
    Ok(entries)
}

/// The size, compressed size and header offset of an entry: the 32-bit values, or, for each one
/// that is `0xFFFFFFFF`, the next 64-bit value of the ZIP64 extra field (id 1: size, compressed
/// size, offset). `None` when the field is missing or too short for what the entry needs.
fn zip64_fields(extra: &[u8], size: u32, compressed: u32, header: u32) -> Option<(u64, u64, u64)> {
    let need = [size, compressed, header]
        .iter()
        .filter(|v| **v == u32::MAX)
        .count();
    if need == 0 {
        return Some((size.into(), compressed.into(), header.into()));
    }
    let bytes = Bytes(extra);
    let mut at = 0usize;
    let data = loop {
        let id = bytes.u16(at)?;
        let len = usize::from(bytes.u16(at + 2)?);
        let data = bytes.slice(at + 4, len)?;
        if id == 1 {
            break Bytes(data);
        }
        at += 4 + len;
    };
    let mut next = 0usize;
    let mut value = |narrow: u32| -> Option<u64> {
        if narrow == u32::MAX {
            let wide = data.u64(next)?;
            next += 8;
            Some(wide)
        } else {
            Some(narrow.into())
        }
    };
    let size = value(size)?;
    let compressed = value(compressed)?;
    let header = value(header)?;
    Some((size, compressed, header))
}

#[cfg(test)]
#[path = "zip_test.rs"]
mod tests;
