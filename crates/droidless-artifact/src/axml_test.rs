use droidless_testkit::{ApkFixture, ManifestFixture};

use super::*;

fn chunk(kind: u16, header: &[u8], body: &[u8]) -> Vec<u8> {
    let header_size = 8 + header.len();
    let mut out = kind.to_le_bytes().to_vec();
    out.extend_from_slice(&(header_size as u16).to_le_bytes());
    out.extend_from_slice(&((header_size + body.len()) as u32).to_le_bytes());
    out.extend_from_slice(header);
    out.extend_from_slice(body);
    out
}

/// A UTF-8 pool of short strings.
fn pool(strings: &[&str]) -> Vec<u8> {
    let mut data = Vec::new();
    let mut offsets = Vec::new();
    for text in strings {
        offsets.extend_from_slice(&(data.len() as u32).to_le_bytes());
        data.push(text.len() as u8);
        data.push(text.len() as u8);
        data.extend_from_slice(text.as_bytes());
        data.push(0);
    }
    while data.len() % 4 != 0 {
        data.push(0);
    }
    let count = strings.len() as u32;
    let header = [
        count.to_le_bytes(),
        0u32.to_le_bytes(),
        0x100u32.to_le_bytes(),
        (28 + 4 * count).to_le_bytes(),
        0u32.to_le_bytes(),
    ]
    .concat();
    chunk(0x0001, &header, &[offsets, data].concat())
}

fn node(kind: u16, ext: &[u8]) -> Vec<u8> {
    chunk(
        kind,
        &[1u32.to_le_bytes(), u32::MAX.to_le_bytes()].concat(),
        ext,
    )
}

/// A start element named by string `name` with no attributes.
fn start(name: u32) -> Vec<u8> {
    let mut ext = u32::MAX.to_le_bytes().to_vec();
    ext.extend_from_slice(&name.to_le_bytes());
    ext.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    node(0x0102, &ext)
}

fn end(name: u32) -> Vec<u8> {
    node(
        0x0103,
        &[u32::MAX.to_le_bytes(), name.to_le_bytes()].concat(),
    )
}

fn xml(parts: &[Vec<u8>]) -> Vec<u8> {
    chunk(0x0003, &[], &parts.concat())
}

fn failure(bytes: &[u8]) -> String {
    read_binary_manifest(bytes).unwrap_err()
}

#[test]
fn read_binary_manifest_reads_the_fixture_when_it_is_whole() {
    // Arrange
    let bytes = ApkFixture::new().manifest_bytes();

    // Act
    let manifest = read_binary_manifest(&bytes).unwrap();

    // Assert
    assert_eq!(manifest.package, ManifestFixture::default().package);
}

#[test]
fn read_binary_manifest_is_an_error_when_over_one_mebibyte() {
    // Arrange
    let mut bytes = ApkFixture::new().manifest_bytes();
    bytes.resize(1024 * 1024 + 1, 0);

    // Act
    let why = failure(&bytes);

    // Assert
    assert!(why.contains("1048576"), "{why}");
}

#[test]
fn read_binary_manifest_is_an_error_when_it_is_not_binary_xml() {
    // Arrange
    let bytes = b"<?xml version=\"1.0\"?><manifest/>";

    // Act
    let why = failure(bytes);

    // Assert
    assert!(why.contains("binary XML"), "{why}");
}

#[test]
fn read_binary_manifest_is_an_error_when_the_pool_lists_more_than_65536_strings() {
    // Arrange
    let mut bytes = ApkFixture::new().manifest_bytes();
    bytes[16..20].copy_from_slice(&65_537u32.to_le_bytes());

    // Act
    let why = failure(&bytes);

    // Assert
    assert!(why.contains("65536"), "{why}");
}

#[test]
fn read_binary_manifest_is_an_error_when_a_string_length_runs_past_the_pool() {
    // Arrange
    let mut pool = pool(&["manifest"]);
    let first = 28 + 4;
    pool[first] = 0x7f;
    pool[first + 1] = 0x7f;

    // Act
    let why = failure(&xml(&[pool, start(0), end(0)]));

    // Assert
    assert!(why.contains("past"), "{why}");
}

#[test]
fn read_binary_manifest_is_an_error_when_an_element_names_a_string_past_the_pool() {
    // Arrange
    let bytes = xml(&[pool(&["manifest"]), start(5), end(5)]);

    // Act
    let why = failure(&bytes);

    // Assert
    assert!(why.contains("string 5"), "{why}");
}

#[test]
fn read_binary_manifest_is_an_error_when_an_element_ends_that_never_started() {
    // Arrange
    let bytes = xml(&[pool(&["manifest"]), end(0)]);

    // Act
    let why = failure(&bytes);

    // Assert
    assert!(why.contains("never started"), "{why}");
}

#[test]
fn read_binary_manifest_is_an_error_when_a_chunk_header_is_smaller_than_eight_bytes() {
    // Arrange
    let mut map = chunk(0x0180, &[], &[0; 4]);
    map[2] = 4;

    // Act
    let why = failure(&xml(&[pool(&["manifest"]), map]));

    // Assert
    assert!(why.contains("chunk"), "{why}");
}

#[test]
fn read_binary_manifest_is_an_error_when_the_nesting_is_deeper_than_sixty_four() {
    // Arrange
    let mut parts = vec![pool(&["manifest", "meta-data"])];
    parts.push(start(0));
    for _ in 0..64 {
        parts.push(start(1));
    }

    // Act
    let why = failure(&xml(&parts));

    // Assert
    assert!(why.contains("64"), "{why}");
}

#[test]
fn read_binary_manifest_is_an_error_when_an_attribute_runs_past_its_chunk() {
    // Arrange
    let mut ext = u32::MAX.to_le_bytes().to_vec();
    ext.extend_from_slice(&0u32.to_le_bytes());
    ext.extend_from_slice(&[20, 0, 20, 0, 3, 0, 0, 0, 0, 0, 0, 0]);
    ext.extend_from_slice(&[0; 20]);
    let element = node(0x0102, &ext);

    // Act
    let why = failure(&xml(&[pool(&["manifest"]), element, end(0)]));

    // Assert
    assert!(why.contains("attribute"), "{why}");
}

#[test]
fn read_binary_manifest_is_an_error_when_an_element_header_is_smaller_than_a_node() {
    // Arrange
    let mut element = start(0);
    element[2] = 8;

    // Act
    let why = failure(&xml(&[pool(&["manifest"]), element, end(0)]));

    // Assert
    assert!(why.contains("under 16"), "{why}");
}

/// A UTF-8 pool of `count` offsets that all point at one string of `len` bytes.
fn aliased_pool(len: usize, count: u32) -> Vec<u8> {
    let mut data = vec![
        0x80 | (len >> 8) as u8,
        len as u8,
        0x80 | (len >> 8) as u8,
        len as u8,
    ];
    data.extend(std::iter::repeat_n(b'a', len));
    data.push(0);
    while data.len() % 4 != 0 {
        data.push(0);
    }
    let offsets: Vec<u8> = (0..count).flat_map(|_| 0u32.to_le_bytes()).collect();
    let header = [
        count.to_le_bytes(),
        0u32.to_le_bytes(),
        0x100u32.to_le_bytes(),
        (28 + 4 * count).to_le_bytes(),
        0u32.to_le_bytes(),
    ]
    .concat();
    chunk(0x0001, &header, &[offsets, data].concat())
}

#[test]
fn read_binary_manifest_is_an_error_when_strings_alias_past_the_decode_budget() {
    // Arrange
    let bytes = xml(&[aliased_pool(30_000, 40), start(0), end(0)]);
    assert!(bytes.len() < 64 * 1024);

    // Act
    let why = failure(&bytes);

    // Assert
    assert!(why.contains("1048576"), "{why}");
    assert!(why.contains("strings"), "{why}");
}
