//! The program headers of a 64-bit ELF library: the alignment of its loadable segments.

use std::path::Path;

use droidless_core::{Result, quoted};

use crate::zip::{Bytes, Refusal};

/// How much of a library is read: its header and its program headers.
pub(crate) const HEADERS_MAX: usize = 64 * 1024;
/// The most program headers a library may have.
const MAX_PROGRAM_HEADERS: u16 = 4096;
/// The size of an ELF64 header, and of an ELF64 program header.
const HEADER: usize = 64;
const PROGRAM_HEADER: usize = 56;
/// `p_type` of a loadable segment.
const PT_LOAD: u32 = 1;

/// The smallest `p_align` among the `PT_LOAD` segments of the library in `bytes`, the first
/// 64 KiB of the entry `name` of the zip at `path`, refused as `refusal` says.
pub(crate) fn smallest_load_align(
    refusal: Refusal,
    path: &Path,
    name: &str,
    bytes: &[u8],
) -> Result<u64> {
    let fail = |reason: &str| refusal.error(path, format!("{} {reason}", quoted(name, 80)));
    let head = Bytes(bytes);
    let class = head.slice(0, 6);
    let is_elf64_le = class.is_some_and(|ident| {
        ident.starts_with(b"\x7fELF") && ident.get(4) == Some(&2) && ident.get(5) == Some(&1)
    });
    if !is_elf64_le {
        return Err(fail("is not a 64-bit little-endian ELF file"));
    }
    let table = (|| {
        let offset = usize::try_from(head.u64(32)?).ok()?;
        let size = usize::from(head.u16(54)?);
        let count = head.u16(56)?;
        Some((offset, size, count))
    })()
    .ok_or_else(|| fail("has a cut-short ELF header"))?;
    let (offset, size, count) = table;
    if size < PROGRAM_HEADER || count > MAX_PROGRAM_HEADERS || offset < HEADER {
        return Err(fail("has program headers droidless cannot read"));
    }
    let all = size
        .checked_mul(usize::from(count))
        .and_then(|total| total.checked_add(offset))
        .filter(|end| *end <= HEADERS_MAX && *end <= bytes.len());
    if all.is_none() {
        return Err(fail("has program headers that run past the file"));
    }
    let mut smallest: Option<u64> = None;
    for index in 0..usize::from(count) {
        let at = offset + index * size;
        let (Some(kind), Some(align)) = (head.u32(at), head.u64(at + 48)) else {
            return Err(fail("has program headers that run past the file"));
        };
        if kind == PT_LOAD {
            smallest = Some(smallest.map_or(align, |current| current.min(align)));
        }
    }
    smallest.ok_or_else(|| fail("has no loadable segment"))
}

#[cfg(test)]
#[path = "elf_test.rs"]
mod tests;
