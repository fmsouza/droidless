//! A zip made when the tests run: the shape of an Android App Bundle, with stored and deflated
//! entries, an optional ZIP64 record, and sizes or checksums that lie.

use std::io::Write;
use std::path::Path;

use droidless_core::{Result, fs};
use flate2::{Compression, Crc, write::DeflateEncoder};

/// One entry to write.
#[derive(Debug, Clone)]
struct Item {
    name: String,
    bytes: Vec<u8>,
    deflate: bool,
    declared_size: Option<u64>,
    declared_crc: Option<u32>,
    made_by: u16,
    external: u32,
    /// When above 1, the local header's extra field is padded so the data starts `skew` bytes
    /// past a multiple of `align`.
    align: u64,
    skew: u64,
}

/// A zip under construction: entries added in order, written as a zip a reader can open.
#[derive(Debug, Clone, Default)]
pub struct BundleFixture {
    items: Vec<Item>,
    zip64: bool,
    /// Bytes written between the last entry and the central directory: an APK Signing Block.
    before_directory: Vec<u8>,
}

impl BundleFixture {
    /// An empty zip.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an entry stored as it is.
    #[must_use]
    pub fn entry(self, name: &str, bytes: &[u8]) -> Self {
        self.push(name, bytes, false)
    }

    /// Adds an entry compressed with deflate.
    #[must_use]
    pub fn deflated(self, name: &str, bytes: &[u8]) -> Self {
        self.push(name, bytes, true)
    }

    /// Writes the ZIP64 end records, and each entry's ZIP64 extended-information extra field, with
    /// the 32-bit sizes and offset of its headers set to `0xFFFFFFFF`.
    #[must_use]
    pub fn zip64(mut self) -> Self {
        self.zip64 = true;
        self
    }

    /// Declares, for the entry added last, an uncompressed size other than its bytes' length.
    #[must_use]
    pub fn declared_size(mut self, size: u64) -> Self {
        if let Some(item) = self.items.last_mut() {
            item.declared_size = Some(size);
        }
        self
    }

    /// Declares, for the entry added last, a CRC-32 other than its bytes'.
    #[must_use]
    pub fn declared_crc(mut self, crc: u32) -> Self {
        if let Some(item) = self.items.last_mut() {
            item.declared_crc = Some(crc);
        }
        self
    }

    /// Sets, for the entry added last, the "version made by" (the host system in its high byte, 3
    /// for Unix) and the external attributes (a Unix file mode in their high 16 bits).
    #[must_use]
    pub fn attributes(mut self, made_by: u16, external: u32) -> Self {
        if let Some(item) = self.items.last_mut() {
            item.made_by = made_by;
            item.external = external;
        }
        self
    }

    /// Adds the entries of `other` after this zip's own.
    #[must_use]
    pub fn append(mut self, other: &Self) -> Self {
        self.items.extend(other.items.iter().cloned());
        self
    }

    /// Pads the local header of the entry added last so its data starts on a multiple of `align`
    /// bytes from the start of the zip, as `zipalign` does.
    #[must_use]
    pub fn aligned(self, align: u64) -> Self {
        self.aligned_at(align, 0)
    }

    /// Pads the local header of the entry added last so its data starts `skew` bytes past a
    /// multiple of `align` bytes from the start of the zip.
    #[must_use]
    pub fn aligned_at(mut self, align: u64, skew: u64) -> Self {
        if let Some(item) = self.items.last_mut() {
            item.align = align;
            item.skew = skew;
        }
        self
    }

    /// Writes `bytes` between the last entry and the central directory, where an APK keeps its
    /// signing block.
    #[must_use]
    pub fn before_directory(mut self, bytes: &[u8]) -> Self {
        self.before_directory = bytes.to_vec();
        self
    }

    /// Adds the manifest of `module`, as `<module>/manifest/AndroidManifest.xml`.
    #[must_use]
    pub fn manifest(self, module: &str, fixture: &ManifestFixture) -> Self {
        self.push(
            &format!("{module}/manifest/AndroidManifest.xml"),
            &fixture.bytes(),
            true,
        )
    }

    /// Adds a library, stored, as `<module>/lib/<abi>/<name>`.
    #[must_use]
    pub fn native_lib(self, module: &str, abi: &str, name: &str, bytes: &[u8]) -> Self {
        self.push(&format!("{module}/lib/{abi}/{name}"), bytes, false)
    }

    /// Adds `BundleConfig.pb` with `optimizations.uncompress_native_libraries` set to `enabled`
    /// and `alignment` (`PageAlignment`: 0 unspecified, 1 4 KB, 2 16 KB, 3 64 KB).
    #[must_use]
    pub fn config(self, enabled: bool, alignment: u32) -> Self {
        let mut uncompress = Vec::new();
        field_varint(&mut uncompress, 1, u64::from(enabled));
        field_varint(&mut uncompress, 2, u64::from(alignment));
        let mut optimizations = Vec::new();
        field_bytes(&mut optimizations, 2, &uncompress);
        let mut config = Vec::new();
        field_bytes(&mut config, 2, &optimizations);
        self.push("BundleConfig.pb", &config, false)
    }

    /// Adds `META-INF/CERT.SF` and a `META-INF/CERT.RSA` signature block holding `certificate`.
    #[must_use]
    pub fn signed(self, certificate: &[u8]) -> Self {
        self.push("META-INF/CERT.SF", b"Signature-Version: 1.0\r\n", false)
            .push(
                "META-INF/CERT.RSA",
                &pkcs7_with_certificate(certificate),
                false,
            )
    }

    /// The zip.
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for item in &self.items {
            let offset = out.len() as u64;
            let (method, data) = if item.deflate {
                (8u16, deflate(&item.bytes))
            } else {
                (0, item.bytes.clone())
            };
            let size = item.declared_size.unwrap_or(item.bytes.len() as u64);
            let crc = item.declared_crc.unwrap_or_else(|| crc32(&item.bytes));
            let compressed = data.len() as u64;
            let name = item.name.as_bytes();
            let name_len = u16::try_from(name.len()).unwrap_or(u16::MAX);
            let padding = if item.align > 1 {
                let start = offset + 30 + u64::from(name_len);
                (item.align + item.skew % item.align - start % item.align) % item.align
            } else {
                0
            };

            out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0x0800u16.to_le_bytes());
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&[0, 0, 0x21, 0]);
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&small(compressed).to_le_bytes());
            out.extend_from_slice(&small(size).to_le_bytes());
            out.extend_from_slice(&name_len.to_le_bytes());
            out.extend_from_slice(&u16::try_from(padding).unwrap_or(u16::MAX).to_le_bytes());
            out.extend_from_slice(name);
            out.resize(out.len() + usize::try_from(padding).unwrap_or(0), 0);
            out.extend_from_slice(&data);

            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&item.made_by.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0x0800u16.to_le_bytes());
            central.extend_from_slice(&method.to_le_bytes());
            central.extend_from_slice(&[0, 0, 0x21, 0]);
            central.extend_from_slice(&crc.to_le_bytes());
            let (c32, s32, o32) = if self.zip64 {
                (u32::MAX, u32::MAX, u32::MAX)
            } else {
                (small(compressed), small(size), small(offset))
            };
            central.extend_from_slice(&c32.to_le_bytes());
            central.extend_from_slice(&s32.to_le_bytes());
            central.extend_from_slice(&name_len.to_le_bytes());
            let extra: &[u8] = &if self.zip64 {
                let mut extra = Vec::new();
                extra.extend_from_slice(&1u16.to_le_bytes());
                extra.extend_from_slice(&24u16.to_le_bytes());
                extra.extend_from_slice(&size.to_le_bytes());
                extra.extend_from_slice(&compressed.to_le_bytes());
                extra.extend_from_slice(&offset.to_le_bytes());
                extra
            } else {
                Vec::new()
            };
            central.extend_from_slice(&(extra.len() as u16).to_le_bytes());
            central.extend_from_slice(&[0; 6]);
            central.extend_from_slice(&item.external.to_le_bytes());
            central.extend_from_slice(&o32.to_le_bytes());
            central.extend_from_slice(name);
            central.extend_from_slice(extra);
        }

        out.extend_from_slice(&self.before_directory);
        let central_offset = out.len() as u64;
        out.extend_from_slice(&central);
        let count = self.items.len() as u64;
        if self.zip64 {
            let record = out.len() as u64;
            out.extend_from_slice(&0x0606_4b50u32.to_le_bytes());
            out.extend_from_slice(&44u64.to_le_bytes());
            out.extend_from_slice(&[45, 0, 45, 0]);
            out.extend_from_slice(&[0; 8]);
            out.extend_from_slice(&count.to_le_bytes());
            out.extend_from_slice(&count.to_le_bytes());
            out.extend_from_slice(&(central.len() as u64).to_le_bytes());
            out.extend_from_slice(&central_offset.to_le_bytes());
            out.extend_from_slice(&0x0706_4b50u32.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&record.to_le_bytes());
            out.extend_from_slice(&1u32.to_le_bytes());
        }
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        let (entries, size, offset) = if self.zip64 {
            (0xFFFF, u32::MAX, u32::MAX)
        } else {
            (
                u16::try_from(count).unwrap_or(u16::MAX),
                small(central.len() as u64),
                small(central_offset),
            )
        };
        out.extend_from_slice(&entries.to_le_bytes());
        out.extend_from_slice(&entries.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    /// Writes the zip to `path`, which must not exist.
    pub fn write(&self, path: &Path) -> Result<()> {
        fs::create_file(path, &self.bytes())
    }

    fn push(mut self, name: &str, bytes: &[u8], deflate: bool) -> Self {
        self.items.push(Item {
            name: name.to_owned(),
            bytes: bytes.to_vec(),
            deflate,
            declared_size: None,
            declared_crc: None,
            made_by: 20,
            external: 0,
            align: 0,
            skew: 0,
        });
        self
    }
}

/// A zip of `(name, bytes, deflate)` entries, each stored or deflated as flagged.
#[must_use]
pub fn zip_bytes(entries: &[(&str, &[u8], bool)]) -> Vec<u8> {
    entries
        .iter()
        .fold(BundleFixture::new(), |fixture, (name, bytes, deflate)| {
            fixture.push(name, bytes, *deflate)
        })
        .bytes()
}

fn small(value: u64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = Crc::new();
    crc.update(bytes);
    crc.sum()
}

fn deflate(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    // A write to memory does not fail.
    let _ = encoder.write_all(bytes);
    encoder.finish().unwrap_or_default()
}

/// How a manifest fixture writes the values of its attributes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ManifestEncoding {
    /// A compiled item (a primitive or a string) beside the value text, as aapt2 writes them.
    #[default]
    Compiled,
    /// The value text only, with no compiled item.
    Text,
    /// A compiled item, with the attribute's name left empty and its resource id set.
    ResourceId,
}

/// An `AndroidManifest.xml` as aapt2's protocol buffer (`XmlNode`), made when the tests run.
#[derive(Debug, Clone)]
pub struct ManifestFixture {
    /// The name of the root element.
    pub root: String,
    pub package: String,
    pub version_code: u32,
    pub version_name: String,
    pub min_sdk: u32,
    pub target_sdk: u32,
    pub debuggable: bool,
    /// The `uses-permission` elements.
    pub permissions: Vec<String>,
    /// The `uses-permission-sdk-23` elements.
    pub permissions_sdk_23: Vec<String>,
    pub encoding: ManifestEncoding,
    /// When set, `versionCode` is a reference with this name (an empty name: an id only).
    pub version_code_reference: Option<String>,
    /// When set, `targetSdkVersion` is this text (a codename) instead of a number.
    pub target_sdk_codename: Option<String>,
    /// How many `activity` elements the manifest holds besides the ones it is read for.
    pub ignored_elements: usize,
    /// How many `android:label` attributes the root, `application` and each ignored element hold.
    pub ignored_attributes: usize,
    /// When above 0, one more `activity` holds a chain of this many nested elements.
    pub ignored_depth: usize,
    /// When set, the root holds a second `versionCode` attribute with this value, after the first.
    pub second_version_code: Option<u32>,
}

impl Default for ManifestFixture {
    fn default() -> Self {
        Self {
            root: "manifest".to_owned(),
            package: "com.example.app".to_owned(),
            version_code: 42,
            version_name: "1.2.3".to_owned(),
            min_sdk: 24,
            target_sdk: 36,
            debuggable: false,
            permissions: Vec::new(),
            permissions_sdk_23: Vec::new(),
            encoding: ManifestEncoding::Compiled,
            version_code_reference: None,
            target_sdk_codename: None,
            ignored_elements: 0,
            ignored_attributes: 0,
            ignored_depth: 0,
            second_version_code: None,
        }
    }
}

const ANDROID_NS: &str = "http://schemas.android.com/apk/res/android";

/// What an attribute holds, before it is written.
enum Content {
    Int(u32),
    Bool(bool),
    Text(String),
    Reference { id: u32, name: String },
}

impl ManifestFixture {
    /// The manifest, as the protocol buffer a bundle holds at `base/manifest/AndroidManifest.xml`.
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        let version_code = match &self.version_code_reference {
            Some(name) => Content::Reference {
                id: 0x7f01_0001,
                name: name.clone(),
            },
            None => Content::Int(self.version_code),
        };
        let target = match &self.target_sdk_codename {
            Some(name) => Content::Text(name.clone()),
            None => Content::Int(self.target_sdk),
        };
        let mut root = Vec::new();
        field_bytes(&mut root, 3, self.root.as_bytes());
        field_bytes(&mut root, 4, &self.plain("package", &self.package));
        field_bytes(
            &mut root,
            4,
            &self.android("versionCode", 0x0101_021b, &version_code),
        );
        field_bytes(
            &mut root,
            4,
            &self.android(
                "versionName",
                0x0101_021c,
                &Content::Text(self.version_name.clone()),
            ),
        );
        if let Some(second) = self.second_version_code {
            field_bytes(
                &mut root,
                4,
                &self.android("versionCode", 0x0101_021b, &Content::Int(second)),
            );
        }
        for _ in 0..self.ignored_attributes {
            field_bytes(&mut root, 4, &self.label());
        }
        let mut uses_sdk = element("uses-sdk");
        field_bytes(
            &mut uses_sdk,
            4,
            &self.android("minSdkVersion", 0x0101_020c, &Content::Int(self.min_sdk)),
        );
        field_bytes(
            &mut uses_sdk,
            4,
            &self.android("targetSdkVersion", 0x0101_0270, &target),
        );
        field_bytes(&mut root, 5, &node(&uses_sdk));
        for (name, list) in [
            ("uses-permission", &self.permissions),
            ("uses-permission-sdk-23", &self.permissions_sdk_23),
        ] {
            for permission in list {
                let mut child = element(name);
                field_bytes(
                    &mut child,
                    4,
                    &self.android("name", 0x0101_0003, &Content::Text(permission.clone())),
                );
                field_bytes(&mut root, 5, &node(&child));
            }
        }
        let mut application = element("application");
        if self.debuggable {
            field_bytes(
                &mut application,
                4,
                &self.android("debuggable", 0x0101_000f, &Content::Bool(true)),
            );
        }
        for _ in 0..self.ignored_attributes {
            field_bytes(&mut application, 4, &self.label());
        }
        field_bytes(&mut root, 5, &node(&application));
        for _ in 0..self.ignored_elements {
            let mut activity = element("activity");
            for _ in 0..self.ignored_attributes {
                field_bytes(&mut activity, 4, &self.label());
            }
            field_bytes(&mut activity, 5, &node(&element("intent-filter")));
            field_bytes(&mut root, 5, &node(&activity));
        }
        if self.ignored_depth > 0 {
            let mut chain = element("meta-data");
            for _ in 1..self.ignored_depth {
                let mut outer = element("meta-data");
                field_bytes(&mut outer, 5, &node(&chain));
                chain = outer;
            }
            let mut activity = element("activity");
            field_bytes(&mut activity, 5, &node(&chain));
            field_bytes(&mut root, 5, &node(&activity));
        }
        node(&root)
    }

    /// An `android:label` attribute: one the manifest is not read for.
    fn label(&self) -> Vec<u8> {
        self.android("label", 0x0101_0001, &Content::Text("x".to_owned()))
    }

    fn plain(&self, name: &str, value: &str) -> Vec<u8> {
        let mut out = Vec::new();
        field_bytes(&mut out, 2, name.as_bytes());
        field_bytes(&mut out, 3, value.as_bytes());
        out
    }

    fn android(&self, name: &str, id: u32, content: &Content) -> Vec<u8> {
        let mut out = Vec::new();
        field_bytes(&mut out, 1, ANDROID_NS.as_bytes());
        if self.encoding != ManifestEncoding::ResourceId {
            field_bytes(&mut out, 2, name.as_bytes());
        }
        let text = match content {
            Content::Int(value) => value.to_string(),
            Content::Bool(value) => value.to_string(),
            Content::Text(value) => value.clone(),
            Content::Reference { .. } => String::new(),
        };
        field_bytes(&mut out, 3, text.as_bytes());
        if self.encoding == ManifestEncoding::ResourceId {
            field_varint(&mut out, 5, u64::from(id));
        }
        if self.encoding != ManifestEncoding::Text || matches!(content, Content::Reference { .. }) {
            field_bytes(&mut out, 6, &item(content));
        }
        out
    }
}

fn element(name: &str) -> Vec<u8> {
    let mut out = Vec::new();
    field_bytes(&mut out, 3, name.as_bytes());
    out
}

/// An `XmlNode` holding the `XmlElement` bytes.
fn node(element: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    field_bytes(&mut out, 1, element);
    out
}

fn item(content: &Content) -> Vec<u8> {
    let mut out = Vec::new();
    match content {
        Content::Int(value) => {
            let mut prim = Vec::new();
            field_varint(&mut prim, 6, u64::from(*value));
            field_bytes(&mut out, 7, &prim);
        }
        Content::Bool(value) => {
            let mut prim = Vec::new();
            field_varint(&mut prim, 8, u64::from(*value));
            field_bytes(&mut out, 7, &prim);
        }
        Content::Text(value) => {
            let mut string = Vec::new();
            field_bytes(&mut string, 1, value.as_bytes());
            field_bytes(&mut out, 2, &string);
        }
        Content::Reference { id, name } => {
            let mut reference = Vec::new();
            field_varint(&mut reference, 2, u64::from(*id));
            if !name.is_empty() {
                field_bytes(&mut reference, 3, name.as_bytes());
            }
            field_bytes(&mut out, 1, &reference);
        }
    }
    out
}

/// A varint.
fn varint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let low = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(low);
            return;
        }
        out.push(low | 0x80);
    }
}

/// A field of wire type 0.
fn field_varint(out: &mut Vec<u8>, field: u32, value: u64) {
    varint(out, u64::from(field) << 3);
    varint(out, value);
}

/// A field of wire type 2.
fn field_bytes(out: &mut Vec<u8>, field: u32, bytes: &[u8]) {
    varint(out, (u64::from(field) << 3) | 2);
    varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

/// A 64-bit little-endian ELF shared object whose program headers are `PT_LOAD` segments with
/// these `p_align` values, in order.
#[must_use]
pub fn elf_with_alignments(alignments: &[u64]) -> Vec<u8> {
    let count = u16::try_from(alignments.len()).unwrap_or(u16::MAX);
    let mut out = Vec::new();
    // e_ident: magic, class 64-bit, little-endian, then padding to 16 bytes.
    out.extend_from_slice(b"\x7fELF\x02\x01");
    out.resize(32, 0);
    // e_phoff at 32, then e_shoff and e_flags and e_ehsize up to e_phentsize at 54.
    out.extend_from_slice(&64u64.to_le_bytes());
    out.resize(54, 0);
    out.extend_from_slice(&56u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.resize(64, 0);
    for align in alignments {
        let mut header = Vec::new();
        header.extend_from_slice(&1u32.to_le_bytes());
        header.resize(48, 0);
        header.extend_from_slice(&align.to_le_bytes());
        out.extend_from_slice(&header);
    }
    out
}

/// A DER `SEQUENCE` holding `body`: a stand-in for an X.509 certificate.
#[must_use]
pub fn fake_certificate(body: &[u8]) -> Vec<u8> {
    der(0x30, body)
}

/// A PKCS #7 `ContentInfo` holding a `SignedData` whose certificates are `certificate`, which is
/// a whole DER element.
#[must_use]
pub fn pkcs7_with_certificate(certificate: &[u8]) -> Vec<u8> {
    let mut signed = der(0x02, &[1]);
    signed.extend_from_slice(&der(0x31, &[]));
    signed.extend_from_slice(&der(
        0x30,
        &der(
            0x06,
            &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x01],
        ),
    ));
    signed.extend_from_slice(&der(0xa0, certificate));
    signed.extend_from_slice(&der(0x31, &[]));
    let mut content = der(
        0x06,
        &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02],
    );
    content.extend_from_slice(&der(0xa0, &der(0x30, &signed)));
    der(0x30, &content)
}

/// The key algorithm of an [`x509_certificate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyAlgorithm {
    /// `rsaEncryption`, 1.2.840.113549.1.1.1.
    Rsa,
    /// `id-ecPublicKey`, 1.2.840.10045.2.1, on P-256.
    Ec,
    /// Another algorithm: the content bytes of its object identifier.
    Other(Vec<u8>),
}

/// The object identifier `sha256WithRSAEncryption`, 1.2.840.113549.1.1.11.
const SHA256_WITH_RSA: [u8; 9] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b];
/// `rsaEncryption`, `id-ecPublicKey` and the curve `prime256v1`.
const RSA_ENCRYPTION: [u8; 9] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
const EC_PUBLIC_KEY: [u8; 7] = [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
const PRIME256V1: [u8; 8] = [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
/// The object identifier `commonName`, 2.5.4.3.
const COMMON_NAME: [u8; 3] = [0x55, 0x04, 0x03];

/// An X.509 certificate shaped as keytool writes one: version 3, a serial, `CN=droidless test`
/// as issuer and subject, a validity ending at `not_after` (RFC 3339, `YYYY-MM-DDTHH:MM:SSZ`;
/// a `UTCTime` before 2050 and a `GeneralizedTime` from then, as RFC 5280 says), a public key of
/// `key`'s algorithm and a signature. The key and the signature are filler: nothing verifies them.
#[must_use]
pub fn x509_certificate(key: KeyAlgorithm, not_after: &str) -> Vec<u8> {
    let algorithm_identifier = |oid: &[u8], parameters: Vec<u8>| {
        let mut content = der(0x06, oid);
        content.extend_from_slice(&parameters);
        der(0x30, &content)
    };
    let signature_algorithm = algorithm_identifier(&SHA256_WITH_RSA, der(0x05, &[]));
    let name = der(
        0x30,
        &der(0x31, &{
            let mut attribute = der(0x06, &COMMON_NAME);
            attribute.extend_from_slice(&der(0x0c, b"droidless test"));
            der(0x30, &attribute)
        }),
    );
    let mut validity = der(0x17, b"250101000000Z");
    validity.extend_from_slice(&asn1_time(not_after));
    let key_algorithm = match &key {
        KeyAlgorithm::Rsa => algorithm_identifier(&RSA_ENCRYPTION, der(0x05, &[])),
        KeyAlgorithm::Ec => algorithm_identifier(&EC_PUBLIC_KEY, der(0x06, &PRIME256V1)),
        KeyAlgorithm::Other(oid) => algorithm_identifier(oid, Vec::new()),
    };
    let mut public_key = key_algorithm;
    public_key.extend_from_slice(&der(0x03, &[0, 0x04, 0x01, 0x02, 0x03]));

    let mut tbs = der(0xa0, &der(0x02, &[2]));
    tbs.extend_from_slice(&der(0x02, &[0x01, 0x23, 0x45, 0x67]));
    tbs.extend_from_slice(&signature_algorithm);
    tbs.extend_from_slice(&name);
    tbs.extend_from_slice(&der(0x30, &validity));
    tbs.extend_from_slice(&name);
    tbs.extend_from_slice(&der(0x30, &public_key));

    let mut certificate = der(0x30, &tbs);
    certificate.extend_from_slice(&signature_algorithm);
    certificate.extend_from_slice(&der(0x03, &[0, 0xde, 0xad, 0xbe, 0xef]));
    der(0x30, &certificate)
}

/// `YYYY-MM-DDTHH:MM:SSZ` as a DER `UTCTime` before 2050, a `GeneralizedTime` from then.
fn asn1_time(rfc3339: &str) -> Vec<u8> {
    let digits: String = rfc3339.chars().filter(char::is_ascii_digit).collect();
    let year: u32 = digits.get(..4).and_then(|y| y.parse().ok()).unwrap_or(0);
    if year < 2050 {
        der(
            0x17,
            format!("{}Z", digits.get(2..).unwrap_or_default()).as_bytes(),
        )
    } else {
        der(0x18, format!("{digits}Z").as_bytes())
    }
}

/// One DER element.
fn der(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    match content.len() {
        len if len < 0x80 => out.push(len as u8),
        len if len <= 0xff => out.extend_from_slice(&[0x81, len as u8]),
        len if len <= 0xffff => out.extend_from_slice(&[0x82, (len >> 8) as u8, len as u8]),
        len => out.extend_from_slice(&[0x83, (len >> 16) as u8, (len >> 8) as u8, len as u8]),
    }
    out.extend_from_slice(content);
    out
}
