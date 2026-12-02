//! An APK's `AndroidManifest.xml`: Android's binary XML (`ResXMLTree`), read from untrusted bytes
//! for what a release needs. Every chunk lies within its parent and every string within the pool.

use crate::manifest::{
    Attribute, Content, Element, MAX_DEPTH, Manifest, Selected, adopt, is_read_child, manifest_of,
};
use crate::zip::Bytes;

type Parsed<T> = core::result::Result<T, String>;

/// The most a binary manifest may take.
pub(crate) const MAX_MANIFEST: usize = 1024 * 1024;
/// The most strings its pool may list.
const MAX_STRINGS: usize = 65_536;

/// Chunk types.
const RES_STRING_POOL_TYPE: u16 = 0x0001;
const RES_XML_TYPE: u16 = 0x0003;
const RES_XML_START_ELEMENT_TYPE: u16 = 0x0102;
const RES_XML_END_ELEMENT_TYPE: u16 = 0x0103;
const RES_XML_RESOURCE_MAP_TYPE: u16 = 0x0180;

/// A chunk header: type, header size, size.
const CHUNK_HEADER: usize = 8;
/// A string pool's header: the chunk header, then five `u32`s.
const POOL_HEADER: usize = 28;
/// `ResStringPool_header.flags`: the strings are UTF-8.
const UTF8_FLAG: u32 = 0x100;
/// A node's header: the chunk header, its line number and its comment.
const NODE_HEADER: usize = 16;
/// `ResXMLTree_attrExt`, and one `ResXMLTree_attribute`.
const ATTR_EXT: usize = 20;
const ATTRIBUTE: usize = 20;
/// No string.
const NONE: u32 = u32::MAX;

/// `Res_value` types.
const TYPE_REFERENCE: u8 = 0x01;
const TYPE_STRING: u8 = 0x03;
const TYPE_INT_DEC: u8 = 0x10;
const TYPE_INT_HEX: u8 = 0x11;
const TYPE_INT_BOOLEAN: u8 = 0x12;

/// The manifest in `bytes`, or why it cannot be read.
pub(crate) fn read_binary_manifest(bytes: &[u8]) -> Parsed<Manifest> {
    if bytes.len() > MAX_MANIFEST {
        return Err(format!(
            "it is {} bytes, over the {MAX_MANIFEST} byte limit",
            bytes.len()
        ));
    }
    let not_xml = || "it is not Android's binary XML".to_owned();
    let top = Bytes(bytes);
    let (kind, header, size) = header_of(top, 0).ok_or_else(not_xml)?;
    if kind != RES_XML_TYPE || header < CHUNK_HEADER || size < header || size > bytes.len() {
        return Err(not_xml());
    }
    let xml = bytes.get(..size).ok_or_else(not_xml)?;
    let mut strings: Option<Vec<String>> = None;
    let mut resource_ids: Vec<u32> = Vec::new();
    let mut walk = Walk::default();
    for chunk in chunks(xml, header) {
        let chunk = chunk?;
        match chunk.kind {
            RES_STRING_POOL_TYPE if strings.is_none() => strings = Some(pool(&chunk)?),
            RES_XML_RESOURCE_MAP_TYPE => resource_ids = resource_map(&chunk),
            RES_XML_START_ELEMENT_TYPE | RES_XML_END_ELEMENT_TYPE => {
                if chunk.header < NODE_HEADER {
                    return Err(format!(
                        "an element chunk has a header of {} bytes, under {NODE_HEADER}",
                        chunk.header
                    ));
                }
                let strings = Strings(strings.as_deref().unwrap_or_default());
                let context = Context {
                    strings,
                    resource_ids: &resource_ids,
                };
                if chunk.kind == RES_XML_START_ELEMENT_TYPE {
                    walk.start(&context, &chunk)?;
                } else {
                    walk.end()?;
                }
            }
            _ => {}
        }
        if walk.done {
            break;
        }
    }
    let root = walk.root.ok_or("the manifest has no root element")?;
    manifest_of(&root)
}

/// One chunk inside its parent: its type, its header and its whole bytes.
#[derive(Debug)]
struct Chunk<'a> {
    kind: u16,
    header: usize,
    bytes: &'a [u8],
}

/// A chunk header at `at`: type, header size, size.
fn header_of(bytes: Bytes<'_>, at: usize) -> Option<(u16, usize, usize)> {
    let kind = bytes.u16(at)?;
    let header = usize::from(bytes.u16(at.checked_add(2)?)?);
    let size = usize::try_from(bytes.u32(at.checked_add(4)?)?).ok()?;
    Some((kind, header, size))
}

/// The chunks of `parent` after its header of `start` bytes, each checked to lie within it.
fn chunks(parent: &[u8], start: usize) -> impl Iterator<Item = Parsed<Chunk<'_>>> {
    let mut at = start;
    let mut failed = false;
    std::iter::from_fn(move || {
        if failed || at >= parent.len() {
            return None;
        }
        let left = parent.len() - at;
        let checked = header_of(Bytes(parent), at)
            .filter(|_| left >= CHUNK_HEADER)
            .ok_or_else(|| format!("a chunk at byte {at} is cut short"))
            .and_then(|(kind, header, size)| {
                if header < CHUNK_HEADER || header > size {
                    return Err(format!(
                        "the chunk at byte {at} has a header of {header} bytes in a size of {size}"
                    ));
                }
                if size > left {
                    return Err(format!(
                        "the chunk at byte {at} claims {size} bytes where its parent has {left} left"
                    ));
                }
                let bytes = parent
                    .get(at..at + size)
                    .ok_or_else(|| format!("the chunk at byte {at} runs past its parent"))?;
                Ok(Chunk {
                    kind,
                    header,
                    bytes,
                })
            });
        match &checked {
            Ok(chunk) => at += chunk.bytes.len(),
            Err(_) => failed = true,
        }
        Some(checked)
    })
}

/// Every string of a pool, each offset and length checked against the pool. Offsets may alias
/// one another, so the encoded bytes decoded across all strings are bounded too: at most
/// [`MAX_MANIFEST`], which a pool whose strings do not alias never reaches.
fn pool(chunk: &Chunk<'_>) -> Parsed<Vec<String>> {
    let bytes = Bytes(chunk.bytes);
    let short = || "the string pool's header is cut short".to_owned();
    if chunk.header < POOL_HEADER {
        return Err(short());
    }
    let count = usize::try_from(bytes.u32(8).ok_or_else(short)?).unwrap_or(usize::MAX);
    let flags = bytes.u32(16).ok_or_else(short)?;
    let start = usize::try_from(bytes.u32(20).ok_or_else(short)?).unwrap_or(usize::MAX);
    if count > MAX_STRINGS {
        return Err(format!(
            "the string pool lists {count} strings, over the {MAX_STRINGS} limit"
        ));
    }
    let size = chunk.bytes.len();
    let offsets_end = count
        .checked_mul(4)
        .and_then(|len| len.checked_add(chunk.header))
        .filter(|end| *end <= size);
    if offsets_end.is_none() {
        return Err("the string pool's offsets run past the pool".to_owned());
    }
    if count > 0 && (start > size || start < chunk.header) {
        return Err("the string pool's strings start outside the pool".to_owned());
    }
    let utf8 = flags & UTF8_FLAG != 0;
    let mut strings = Vec::with_capacity(count);
    let mut decoded = 0usize;
    for index in 0..count {
        let offset = bytes
            .u32(chunk.header + index * 4)
            .and_then(|offset| usize::try_from(offset).ok())
            .ok_or_else(short)?;
        let past = || format!("string {index} of the pool points past the pool");
        let at = start
            .checked_add(offset)
            .filter(|at| *at < size)
            .ok_or_else(past)?;
        let raw = if utf8 {
            utf8_raw(bytes, at)
        } else {
            utf16_raw(bytes, at)
        }
        .ok_or_else(past)?;
        decoded = decoded.saturating_add(raw.len());
        if decoded > MAX_MANIFEST {
            return Err(format!(
                "the string pool's strings come to more than {MAX_MANIFEST} bytes, \
                 its offsets reusing the same bytes"
            ));
        }
        strings.push(if utf8 {
            String::from_utf8(raw.to_vec())
                .map_err(|_| "the manifest holds a string that is not UTF-8".to_owned())?
        } else {
            let units: Vec<u16> = raw
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect();
            String::from_utf16(&units)
                .map_err(|_| "the manifest holds a string that is not UTF-16".to_owned())?
        });
    }
    Ok(strings)
}

/// The bytes of a UTF-8 pool string at `at`, after its length in UTF-16 units and its length in
/// bytes. `None` when it runs past the pool.
fn utf8_raw(bytes: Bytes<'_>, at: usize) -> Option<&[u8]> {
    let length = |at: usize| -> Option<(usize, usize)> {
        let first = *bytes.0.get(at)?;
        if first & 0x80 == 0 {
            return Some((usize::from(first), at + 1));
        }
        let second = *bytes.0.get(at + 1)?;
        Some((
            (usize::from(first & 0x7f) << 8) | usize::from(second),
            at + 2,
        ))
    };
    let (_, at) = length(at)?;
    let (len, at) = length(at)?;
    bytes.0.get(at..at.checked_add(len)?)
}

/// The units of a UTF-16 pool string at `at`, after its length in units (one, or two with the
/// high bit set). `None` when it runs past the pool.
fn utf16_raw(bytes: Bytes<'_>, at: usize) -> Option<&[u8]> {
    let first = bytes.u16(at)?;
    let (len, at) = if first & 0x8000 == 0 {
        (usize::from(first), at + 2)
    } else {
        let second = bytes.u16(at + 2)?;
        (
            (usize::from(first & 0x7fff) << 16) | usize::from(second),
            at + 4,
        )
    };
    bytes.0.get(at..at.checked_add(len.checked_mul(2)?)?)
}

/// The resource ids of the strings at the start of the pool.
fn resource_map(chunk: &Chunk<'_>) -> Vec<u32> {
    let body = chunk.bytes.get(chunk.header..).unwrap_or_default();
    body.as_chunks::<4>()
        .0
        .iter()
        .take(MAX_STRINGS)
        .map(|id| u32::from_le_bytes(*id))
        .collect()
}

/// The pool's strings, looked up by an index from the document.
#[derive(Debug, Clone, Copy)]
struct Strings<'a>(&'a [String]);

impl Strings<'_> {
    /// The string at `index`; empty for no string.
    fn get(&self, index: u32) -> Parsed<String> {
        if index == NONE {
            return Ok(String::new());
        }
        usize::try_from(index)
            .ok()
            .and_then(|at| self.0.get(at))
            .cloned()
            .ok_or_else(|| {
                format!(
                    "the manifest names string {index}, past the pool's {}",
                    self.0.len()
                )
            })
    }
}

#[derive(Debug)]
struct Context<'a> {
    strings: Strings<'a>,
    resource_ids: &'a [u32],
}

/// The elements walked so far: how deep, the root, and the child of the root being read.
#[derive(Debug, Default)]
struct Walk {
    depth: usize,
    root: Option<Element>,
    child: Option<Element>,
    permissions: usize,
    /// Whether the root has ended: nothing after it is read.
    done: bool,
}

impl Walk {
    fn start(&mut self, context: &Context<'_>, chunk: &Chunk<'_>) -> Parsed<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(format!(
                "the manifest nests elements deeper than {MAX_DEPTH} levels"
            ));
        }
        let element = Bytes(chunk.bytes);
        let ext = chunk.header;
        let name_index = element
            .u32(ext + 4)
            .ok_or("an element's start is cut short")?;
        let name = context.strings.get(name_index)?;
        match self.depth {
            1 => self.root = Some(read_element(context, chunk, name)?),
            2 if is_read_child(&name) => {
                self.child = Some(read_element(context, chunk, name)?);
            }
            _ => {}
        }
        Ok(())
    }

    fn end(&mut self) -> Parsed<()> {
        if self.depth == 0 {
            return Err("the manifest ends an element it never started".to_owned());
        }
        if self.depth == 2
            && let (Some(root), Some(child)) = (self.root.as_mut(), self.child.take())
        {
            adopt(root, child, &mut self.permissions)?;
        }
        self.depth -= 1;
        self.done = self.depth == 0;
        Ok(())
    }
}

/// The element `name` of a start chunk, holding the attributes a release reads.
fn read_element(context: &Context<'_>, chunk: &Chunk<'_>, name: String) -> Parsed<Element> {
    let bytes = Bytes(chunk.bytes);
    let ext = chunk.header;
    let short = || format!("the element `{}` is cut short", name.escape_debug());
    let start = usize::from(bytes.u16(ext + 8).ok_or_else(short)?);
    let size = usize::from(bytes.u16(ext + 10).ok_or_else(short)?);
    let count = usize::from(bytes.u16(ext + 12).ok_or_else(short)?);
    if ext + ATTR_EXT > chunk.bytes.len() || size < ATTRIBUTE {
        return Err(short());
    }
    let mut element = Element {
        name,
        ..Element::default()
    };
    let mut selected = Selected::default();
    for index in 0..count {
        let at = ext + start + index * size;
        let past = || {
            format!(
                "attribute {index} of `{}` runs past its chunk",
                element.name.escape_debug()
            )
        };
        let raw = bytes.slice(at, ATTRIBUTE).ok_or_else(past)?;
        let attribute = read_attribute(context, Bytes(raw)).ok_or_else(past)??;
        selected.keep(&mut element, attribute);
    }
    Ok(element)
}

/// One `ResXMLTree_attribute`: namespace, name, raw value and typed value. `None` when cut short.
fn read_attribute(context: &Context<'_>, raw: Bytes<'_>) -> Option<Parsed<Attribute>> {
    let namespace = raw.u32(0)?;
    let name = raw.u32(4)?;
    let text = raw.u32(8)?;
    let kind = *raw.0.get(15)?;
    let data = raw.u32(16)?;
    let read = || -> Parsed<Attribute> {
        let strings = context.strings;
        let item = match kind {
            TYPE_INT_DEC => Some(Content::Int(i64::from(data as i32))),
            TYPE_INT_HEX => Some(Content::Int(i64::from(data))),
            TYPE_INT_BOOLEAN => Some(Content::Bool(data != 0)),
            TYPE_STRING => Some(Content::Text(strings.get(data)?)),
            TYPE_REFERENCE => Some(Content::Reference(format!("0x{data:08x}"))),
            _ => None,
        };
        let resource_id = usize::try_from(name)
            .ok()
            .and_then(|at| context.resource_ids.get(at))
            .copied()
            .unwrap_or(0);
        Ok(Attribute {
            namespace: strings.get(namespace)?,
            name: strings.get(name)?,
            text: strings.get(text)?,
            resource_id,
            item,
        })
    };
    Some(read())
}

#[cfg(test)]
#[path = "axml_test.rs"]
mod tests;
