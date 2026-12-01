//! An APK made when the tests run: Android's binary XML manifest, native libraries stored or
//! deflated, a v1 signature in `META-INF`, and an APK Signing Block with v2 or v3 signers.

use std::path::Path;

use droidless_core::Result;

use crate::bundle::{BundleFixture, ManifestFixture, pkcs7_with_certificate};

const ANDROID_NS: &str = "http://schemas.android.com/apk/res/android";

/// The chunk types of Android's binary XML.
const RES_STRING_POOL_TYPE: u16 = 0x0001;
const RES_XML_TYPE: u16 = 0x0003;
const RES_XML_START_NAMESPACE_TYPE: u16 = 0x0100;
const RES_XML_END_NAMESPACE_TYPE: u16 = 0x0101;
const RES_XML_START_ELEMENT_TYPE: u16 = 0x0102;
const RES_XML_END_ELEMENT_TYPE: u16 = 0x0103;
const RES_XML_RESOURCE_MAP_TYPE: u16 = 0x0180;

/// The `Res_value` types the fixture writes.
const TYPE_REFERENCE: u8 = 0x01;
const TYPE_STRING: u8 = 0x03;
const TYPE_INT_DEC: u8 = 0x10;
const TYPE_INT_BOOLEAN: u8 = 0x12;

/// No string.
const NONE: u32 = u32::MAX;
/// The resource id a `versionCode` reference points at.
pub const VERSION_CODE_RESOURCE: u32 = 0x7f01_0001;

/// The APK Signing Block's magic, and the ids of its v2 and v3 signature schemes.
const BLOCK_MAGIC: &[u8; 16] = b"APK Sig Block 42";
pub const V2_BLOCK_ID: u32 = 0x7109_871a;
pub const V3_BLOCK_ID: u32 = 0xf053_68c0;

/// A fault written into the binary manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxmlFault {
    /// The last string's offset points past the end of the string pool.
    StringOffsetPastPool,
    /// The string pool chunk claims more bytes than the XML chunk holds.
    ChunkPastParent,
}

/// An APK under construction.
#[derive(Debug, Clone)]
pub struct ApkFixture {
    /// The manifest, written as binary XML. Its `encoding` and `ignored_*` fields are not used.
    pub manifest: ManifestFixture,
    /// Whether the string pool is UTF-8 (else UTF-16, as aapt writes by default).
    pub utf8: bool,
    pub fault: Option<AxmlFault>,
    zip: BundleFixture,
    pairs: Vec<(u32, Vec<u8>)>,
    raw_block: Option<Vec<u8>>,
}

impl Default for ApkFixture {
    fn default() -> Self {
        Self::new()
    }
}

impl ApkFixture {
    /// An APK holding the default manifest and nothing else.
    #[must_use]
    pub fn new() -> Self {
        Self {
            manifest: ManifestFixture::default(),
            utf8: false,
            fault: None,
            zip: BundleFixture::new(),
            pairs: Vec::new(),
            raw_block: None,
        }
    }

    /// Sets the manifest.
    #[must_use]
    pub fn manifest(mut self, manifest: ManifestFixture) -> Self {
        self.manifest = manifest;
        self
    }

    /// Writes the string pool in UTF-8.
    #[must_use]
    pub fn utf8(mut self) -> Self {
        self.utf8 = true;
        self
    }

    /// Writes `fault` into the binary manifest.
    #[must_use]
    pub fn fault(mut self, fault: AxmlFault) -> Self {
        self.fault = Some(fault);
        self
    }

    /// Adds `lib/<abi>/<name>`, stored, its data starting `skew` bytes past a 16 KB boundary.
    #[must_use]
    pub fn stored_lib(mut self, abi: &str, name: &str, bytes: &[u8], skew: u64) -> Self {
        self.zip = self
            .zip
            .entry(&format!("lib/{abi}/{name}"), bytes)
            .aligned_at(16384, skew);
        self
    }

    /// Adds `lib/<abi>/<name>`, deflated.
    #[must_use]
    pub fn deflated_lib(mut self, abi: &str, name: &str, bytes: &[u8]) -> Self {
        self.zip = self.zip.deflated(&format!("lib/{abi}/{name}"), bytes);
        self
    }

    /// Adds an entry, stored.
    #[must_use]
    pub fn entry(mut self, name: &str, bytes: &[u8]) -> Self {
        self.zip = self.zip.entry(name, bytes);
        self
    }

    /// Signs with the v1 scheme: `META-INF/CERT.SF` and a `META-INF/CERT.RSA` holding
    /// `certificate`.
    #[must_use]
    pub fn v1_signed(mut self, certificate: &[u8]) -> Self {
        self.zip = self
            .zip
            .entry("META-INF/CERT.SF", b"Signature-Version: 1.0\r\n")
            .entry("META-INF/CERT.RSA", &pkcs7_with_certificate(certificate));
        self
    }

    /// Adds a v2 signer whose first certificate is `certificate` to the APK Signing Block.
    #[must_use]
    pub fn v2_signed(mut self, certificate: &[u8]) -> Self {
        self.pairs
            .push((V2_BLOCK_ID, signers(&v2_signer(certificate))));
        self
    }

    /// Adds a v3 signer whose first certificate is `certificate` to the APK Signing Block.
    #[must_use]
    pub fn v3_signed(mut self, certificate: &[u8]) -> Self {
        self.pairs
            .push((V3_BLOCK_ID, signers(&v3_signer(certificate))));
        self
    }

    /// Adds an id-value pair to the APK Signing Block, as it is.
    #[must_use]
    pub fn block_pair(mut self, id: u32, value: &[u8]) -> Self {
        self.pairs.push((id, value.to_vec()));
        self
    }

    /// Writes `bytes` before the central directory instead of a signing block made of the pairs.
    #[must_use]
    pub fn raw_block(mut self, bytes: &[u8]) -> Self {
        self.raw_block = Some(bytes.to_vec());
        self
    }

    /// The binary `AndroidManifest.xml`.
    #[must_use]
    pub fn manifest_bytes(&self) -> Vec<u8> {
        binary_manifest(&self.manifest, self.utf8, self.fault)
    }

    /// The APK.
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        let block = match &self.raw_block {
            Some(raw) => raw.clone(),
            None if self.pairs.is_empty() => Vec::new(),
            None => signing_block(&self.pairs),
        };
        BundleFixture::new()
            .deflated("AndroidManifest.xml", &self.manifest_bytes())
            .append(&self.zip)
            .before_directory(&block)
            .bytes()
    }

    /// Writes the APK to `path`, which must not exist.
    pub fn write(&self, path: &Path) -> Result<()> {
        droidless_core::fs::create_file(path, &self.bytes())
    }
}

/// An APK Signing Block holding `pairs`: its size, the pairs, its size again and the magic.
#[must_use]
pub fn signing_block(pairs: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (id, value) in pairs {
        body.extend_from_slice(&(value.len() as u64 + 4).to_le_bytes());
        body.extend_from_slice(&id.to_le_bytes());
        body.extend_from_slice(value);
    }
    let size = body.len() as u64 + 24;
    let mut out = size.to_le_bytes().to_vec();
    out.extend_from_slice(&body);
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(BLOCK_MAGIC);
    out
}

/// `bytes` with a little-endian `u32` length before them.
fn prefixed(bytes: &[u8]) -> Vec<u8> {
    let mut out = (bytes.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(bytes);
    out
}

/// The value of a scheme's pair: a sequence of one signer.
fn signers(signer: &[u8]) -> Vec<u8> {
    prefixed(&prefixed(signer))
}

/// The signed data of a signer: one digest, the certificate, then what `tail` adds.
fn signed_data(certificate: &[u8], tail: &[u8]) -> Vec<u8> {
    let mut digest = 0x0103u32.to_le_bytes().to_vec();
    digest.extend_from_slice(&prefixed(&[0xab; 32]));
    let mut data = prefixed(&prefixed(&digest));
    data.extend_from_slice(&prefixed(&prefixed(certificate)));
    data.extend_from_slice(tail);
    data
}

/// A v2 signer: signed data, signatures, public key.
fn v2_signer(certificate: &[u8]) -> Vec<u8> {
    let data = signed_data(certificate, &prefixed(&[]));
    let mut signer = prefixed(&data);
    signer.extend_from_slice(&prefixed(&prefixed(&signature())));
    signer.extend_from_slice(&prefixed(b"public key"));
    signer
}

/// A v3 signer: signed data (with its SDK range), its SDK range, signatures, public key.
fn v3_signer(certificate: &[u8]) -> Vec<u8> {
    let mut range = 28u32.to_le_bytes().to_vec();
    range.extend_from_slice(&0x7fff_ffffu32.to_le_bytes());
    let mut tail = range.clone();
    tail.extend_from_slice(&prefixed(&[]));
    let data = signed_data(certificate, &tail);
    let mut signer = prefixed(&data);
    signer.extend_from_slice(&range);
    signer.extend_from_slice(&prefixed(&prefixed(&signature())));
    signer.extend_from_slice(&prefixed(b"public key"));
    signer
}

fn signature() -> Vec<u8> {
    let mut out = 0x0103u32.to_le_bytes().to_vec();
    out.extend_from_slice(&prefixed(b"signature"));
    out
}

/// The strings of a binary manifest, with the attribute names first so the resource map covers
/// them.
#[derive(Debug, Default)]
struct Strings(Vec<String>);

impl Strings {
    fn index(&mut self, text: &str) -> u32 {
        let found = self.0.iter().position(|s| s == text);
        let at = found.unwrap_or_else(|| {
            self.0.push(text.to_owned());
            self.0.len() - 1
        });
        at as u32
    }
}

/// An attribute of a binary manifest: namespace, name, raw value, `Res_value` type and data.
struct Attribute {
    namespace: u32,
    name: u32,
    raw: u32,
    kind: u8,
    data: u32,
}

/// The attribute names with resource ids, in the order of the resource map.
const RESOURCE_NAMES: [(&str, u32); 6] = [
    ("versionCode", 0x0101_021b),
    ("versionName", 0x0101_021c),
    ("minSdkVersion", 0x0101_020c),
    ("targetSdkVersion", 0x0101_0270),
    ("debuggable", 0x0101_000f),
    ("name", 0x0101_0003),
];

/// `manifest` as Android's binary XML.
fn binary_manifest(manifest: &ManifestFixture, utf8: bool, fault: Option<AxmlFault>) -> Vec<u8> {
    let mut strings = Strings::default();
    for (name, _) in RESOURCE_NAMES {
        strings.index(name);
    }
    let ns = strings.index(ANDROID_NS);
    let prefix = strings.index("android");
    let text = |strings: &mut Strings, namespace: u32, name: &str, value: &str| {
        let value = strings.index(value);
        Attribute {
            namespace,
            name: strings.index(name),
            raw: value,
            kind: TYPE_STRING,
            data: value,
        }
    };
    let int = |strings: &mut Strings, name: &str, value: u32| Attribute {
        namespace: ns,
        name: strings.index(name),
        raw: NONE,
        kind: TYPE_INT_DEC,
        data: value,
    };

    let mut body = Vec::new();
    let namespace = [prefix.to_le_bytes(), ns.to_le_bytes()].concat();
    body.push(node(RES_XML_START_NAMESPACE_TYPE, namespace.clone()));

    let version_code = match &manifest.version_code_reference {
        Some(_) => Attribute {
            namespace: ns,
            name: strings.index("versionCode"),
            raw: NONE,
            kind: TYPE_REFERENCE,
            data: VERSION_CODE_RESOURCE,
        },
        None => int(&mut strings, "versionCode", manifest.version_code),
    };
    let root = vec![
        text(&mut strings, NONE, "package", &manifest.package),
        version_code,
        text(&mut strings, ns, "versionName", &manifest.version_name),
    ];
    let root_name = strings.index(&manifest.root);
    body.push(node(RES_XML_START_ELEMENT_TYPE, element(root_name, &root)));

    let target = match &manifest.target_sdk_codename {
        Some(codename) => text(&mut strings, ns, "targetSdkVersion", codename),
        None => int(&mut strings, "targetSdkVersion", manifest.target_sdk),
    };
    let uses_sdk = vec![int(&mut strings, "minSdkVersion", manifest.min_sdk), target];
    let mut children: Vec<(u32, Vec<Attribute>)> = vec![(strings.index("uses-sdk"), uses_sdk)];
    for (name, list) in [
        ("uses-permission", &manifest.permissions),
        ("uses-permission-sdk-23", &manifest.permissions_sdk_23),
    ] {
        for permission in list {
            let attribute = text(&mut strings, ns, "name", permission);
            children.push((strings.index(name), vec![attribute]));
        }
    }
    let mut application = Vec::new();
    if manifest.debuggable {
        application.push(Attribute {
            namespace: ns,
            name: strings.index("debuggable"),
            raw: NONE,
            kind: TYPE_INT_BOOLEAN,
            data: u32::MAX,
        });
    }
    children.push((strings.index("application"), application));
    for (name, attributes) in &children {
        body.push(node(RES_XML_START_ELEMENT_TYPE, element(*name, attributes)));
        body.push(node(
            RES_XML_END_ELEMENT_TYPE,
            [NONE.to_le_bytes(), name.to_le_bytes()].concat(),
        ));
    }
    body.push(node(
        RES_XML_END_ELEMENT_TYPE,
        [NONE.to_le_bytes(), root_name.to_le_bytes()].concat(),
    ));
    body.push(node(RES_XML_END_NAMESPACE_TYPE, namespace));

    let mut pool = string_pool(
        &strings.0,
        utf8,
        fault == Some(AxmlFault::StringOffsetPastPool),
    );
    let map: Vec<u8> = RESOURCE_NAMES
        .iter()
        .flat_map(|(_, id)| id.to_le_bytes())
        .collect();
    let map = chunk(RES_XML_RESOURCE_MAP_TYPE, &[], &map);
    let mut inner = Vec::new();
    if fault == Some(AxmlFault::ChunkPastParent) {
        let claimed = pool.len() as u32 + 4096;
        pool.splice(4..8, claimed.to_le_bytes());
    }
    inner.extend_from_slice(&pool);
    inner.extend_from_slice(&map);
    for part in body {
        inner.extend_from_slice(&part);
    }
    chunk(RES_XML_TYPE, &[], &inner)
}

/// A node chunk: its line number and comment, then `ext`.
fn node(kind: u16, ext: Vec<u8>) -> Vec<u8> {
    chunk(
        kind,
        &[1u32.to_le_bytes(), NONE.to_le_bytes()].concat(),
        &ext,
    )
}

/// A start element's extension: namespace, name, then the attributes of 20 bytes each.
fn element(name: u32, attributes: &[Attribute]) -> Vec<u8> {
    let mut out = NONE.to_le_bytes().to_vec();
    out.extend_from_slice(&name.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes());
    out.extend_from_slice(&(attributes.len() as u16).to_le_bytes());
    out.extend_from_slice(&[0; 6]);
    for attribute in attributes {
        out.extend_from_slice(&attribute.namespace.to_le_bytes());
        out.extend_from_slice(&attribute.name.to_le_bytes());
        out.extend_from_slice(&attribute.raw.to_le_bytes());
        out.extend_from_slice(&8u16.to_le_bytes());
        out.push(0);
        out.push(attribute.kind);
        out.extend_from_slice(&attribute.data.to_le_bytes());
    }
    out
}

/// A chunk: its type, header size and size, the rest of its header, then its body.
fn chunk(kind: u16, header: &[u8], body: &[u8]) -> Vec<u8> {
    let header_size = 8 + header.len();
    let size = header_size + body.len();
    let mut out = kind.to_le_bytes().to_vec();
    out.extend_from_slice(&(header_size as u16).to_le_bytes());
    out.extend_from_slice(&(size as u32).to_le_bytes());
    out.extend_from_slice(header);
    out.extend_from_slice(body);
    out
}

/// A string pool of `strings`, UTF-8 or UTF-16, with no styles. With `past`, the last string's
/// offset points past the pool.
fn string_pool(strings: &[String], utf8: bool, past: bool) -> Vec<u8> {
    let mut data = Vec::new();
    let mut offsets = Vec::new();
    for text in strings {
        offsets.push(data.len() as u32);
        if utf8 {
            let units = text.encode_utf16().count();
            length8(&mut data, units);
            length8(&mut data, text.len());
            data.extend_from_slice(text.as_bytes());
            data.push(0);
        } else {
            let units: Vec<u16> = text.encode_utf16().collect();
            length16(&mut data, units.len());
            for unit in units {
                data.extend_from_slice(&unit.to_le_bytes());
            }
            data.extend_from_slice(&[0, 0]);
        }
    }
    while data.len() % 4 != 0 {
        data.push(0);
    }
    if past && let Some(last) = offsets.last_mut() {
        *last = data.len() as u32 + 64;
    }
    let count = strings.len() as u32;
    let start = 28 + 4 * count;
    let mut header = count.to_le_bytes().to_vec();
    header.extend_from_slice(&0u32.to_le_bytes());
    header.extend_from_slice(&(if utf8 { 0x100u32 } else { 0 }).to_le_bytes());
    header.extend_from_slice(&start.to_le_bytes());
    header.extend_from_slice(&0u32.to_le_bytes());
    let mut body: Vec<u8> = offsets.iter().flat_map(|o| o.to_le_bytes()).collect();
    body.extend_from_slice(&data);
    chunk(RES_STRING_POOL_TYPE, &header, &body)
}

/// A UTF-8 pool length: one byte, or two with the high bit set.
fn length8(out: &mut Vec<u8>, len: usize) {
    if len > 0x7f {
        out.push(0x80 | ((len >> 8) as u8 & 0x7f));
    }
    out.push(len as u8);
}

/// A UTF-16 pool length: one unit, or two with the high bit set.
fn length16(out: &mut Vec<u8>, len: usize) {
    if len > 0x7fff {
        out.extend_from_slice(&(0x8000 | ((len >> 16) as u16 & 0x7fff)).to_le_bytes());
    }
    out.extend_from_slice(&(len as u16).to_le_bytes());
}
