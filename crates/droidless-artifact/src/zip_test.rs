use droidless_testkit::BundleFixture;
use tempfile::TempDir;

use super::*;

const SO: &[u8] = b"\x7fELF-not-really-but-long-enough-to-deflate-deflate-deflate-deflate";

fn write(dir: &TempDir, bytes: &[u8]) -> std::path::PathBuf {
    let path = dir.path().join("app.aab");
    std::fs::write(&path, bytes).unwrap();
    path
}

fn open(bytes: &[u8]) -> (TempDir, Result<Archive>) {
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, bytes);
    let archive = Archive::open(&path);
    (dir, archive)
}

fn refused(error: &Error) {
    assert_eq!(error.exit_code(), 13);
    assert_eq!(error.cause().matches(" — ").count(), 0);
    assert!(error.cause().contains("is not a readable bundle"));
    assert_eq!(error.fix(), Some("build it again, or pass the .aab file"));
}

#[test]
fn archive_reads_stored_and_deflated_entries_when_the_zip_is_well_formed() {
    // Arrange
    let bytes = BundleFixture::new()
        .entry("BundleConfig.pb", b"config")
        .deflated("base/lib/arm64-v8a/libx.so", SO)
        .bytes();
    let (_dir, archive) = open(&bytes);
    let mut archive = archive.unwrap();

    // Act
    let names: Vec<String> = archive.entries().iter().map(|e| e.name.clone()).collect();
    let stored = archive.find("BundleConfig.pb").cloned().unwrap();
    let deflated = archive.find("base/lib/arm64-v8a/libx.so").cloned().unwrap();
    let stored_bytes = archive.read(&stored, MAX_ENTRY).unwrap();
    let deflated_bytes = archive.read(&deflated, MAX_ENTRY).unwrap();

    // Assert
    assert_eq!(names, ["BundleConfig.pb", "base/lib/arm64-v8a/libx.so"]);
    assert_eq!(stored.method, Method::Stored);
    assert_eq!(deflated.method, Method::Deflated);
    assert_eq!(stored_bytes, b"config");
    assert_eq!(deflated_bytes, SO);
    assert!(archive.find("missing").is_none());
}

#[test]
fn archive_reads_entries_when_the_zip_has_a_zip64_record() {
    // Arrange
    let bytes = BundleFixture::new()
        .zip64()
        .entry("a", b"first")
        .deflated("b", SO)
        .bytes();
    let (_dir, archive) = open(&bytes);
    let mut archive = archive.unwrap();

    // Act
    let a = archive.find("a").cloned().unwrap();
    let b = archive.find("b").cloned().unwrap();

    // Assert
    assert_eq!(archive.entries().len(), 2);
    assert_eq!(archive.read(&a, MAX_ENTRY).unwrap(), b"first");
    assert_eq!(archive.read(&b, MAX_ENTRY).unwrap(), SO);
}

#[test]
fn archive_is_exit_13_when_the_file_is_not_a_zip() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, b"this is just some text, not a zip file at all");

    // Act
    let error = Archive::open(&path).unwrap_err();

    // Assert
    refused(&error);
    assert!(error.cause().contains(&path.display().to_string()));
}

#[test]
fn archive_is_exit_13_when_the_central_directory_points_past_the_end() {
    // Arrange
    let mut bytes = BundleFixture::new().entry("a", b"x").bytes();
    let at = bytes.len() - 6;
    bytes[at..at + 4].copy_from_slice(&0xFFFF_FF00u32.to_le_bytes());
    let (_dir, archive) = open(&bytes);

    // Act
    let error = archive.unwrap_err();

    // Assert
    refused(&error);
    assert!(error.cause().contains("past the end"));
}

#[test]
fn read_is_exit_13_when_the_inflated_size_differs_from_the_declared_one() {
    // Arrange
    let bytes = BundleFixture::new()
        .deflated("lib", SO)
        .declared_size(3)
        .entry("fine", b"ok")
        .bytes();
    let (_dir, archive) = open(&bytes);
    let mut archive = archive.unwrap();
    let lib = archive.find("lib").cloned().unwrap();
    let fine = archive.find("fine").cloned().unwrap();

    // Act
    let error = archive.read(&lib, MAX_ENTRY).unwrap_err();

    // Assert
    refused(&error);
    assert_eq!(archive.read(&fine, MAX_ENTRY).unwrap(), b"ok");
}

#[test]
fn read_is_exit_13_when_the_crc_differs() {
    // Arrange
    let bytes = BundleFixture::new()
        .entry("a", b"payload")
        .declared_crc(0xDEAD_BEEF)
        .entry("b", b"payload")
        .bytes();
    let (_dir, archive) = open(&bytes);
    let mut archive = archive.unwrap();
    let a = archive.find("a").cloned().unwrap();
    let b = archive.find("b").cloned().unwrap();

    // Act
    let error = archive.read(&a, MAX_ENTRY).unwrap_err();

    // Assert
    refused(&error);
    assert!(error.cause().contains("checksum"));
    assert_eq!(archive.read(&b, MAX_ENTRY).unwrap(), b"payload");
}

#[test]
fn read_refuses_before_inflating_when_the_declared_size_is_over_max() {
    // Arrange
    let four_gib = 4u64 * 1024 * 1024 * 1024;
    let bytes = BundleFixture::new()
        .zip64()
        .deflated("big", SO)
        .declared_size(four_gib)
        .entry("small", b"ok")
        .bytes();
    let (_dir, archive) = open(&bytes);
    let mut archive = archive.unwrap();
    let big = archive.find("big").cloned().unwrap();
    let small = archive.find("small").cloned().unwrap();

    // Act
    let error = archive.read(&big, 1024).unwrap_err();

    // Assert
    refused(&error);
    assert!(error.cause().contains("over the 1024 byte limit"));
    assert_eq!(big.size, four_gib);
    assert_eq!(archive.read(&small, 1024).unwrap(), b"ok");
}

#[test]
fn archive_reads_an_entry_size_when_it_is_in_the_zip64_extra_field() {
    // Arrange
    let bytes = BundleFixture::new().zip64().deflated("lib", SO).bytes();
    let (_dir, archive) = open(&bytes);
    let archive = archive.unwrap();

    // Act
    let entry = archive.find("lib").unwrap();

    // Assert
    assert_eq!(entry.size, SO.len() as u64);
    assert!(entry.compressed > 0);
    assert!(entry.compressed < entry.size);
}

#[test]
fn archive_is_exit_13_when_the_zip64_extra_field_is_missing() {
    // Arrange: a 32-bit size of 0xFFFFFFFF with no extra field to take the real one from.
    let mut bytes = BundleFixture::new().entry("a", b"x").bytes();
    let central = bytes
        .windows(4)
        .position(|w| w == 0x0201_4b50u32.to_le_bytes())
        .unwrap();
    bytes[central + 24..central + 28].copy_from_slice(&u32::MAX.to_le_bytes());
    let (_dir, archive) = open(&bytes);

    // Act
    let error = archive.unwrap_err();

    // Assert
    refused(&error);
    assert!(error.cause().contains("ZIP64"));
}

#[test]
fn archive_is_exit_13_when_a_name_climbs_out_with_dot_dot() {
    // Arrange
    let bytes = BundleFixture::new()
        .entry("base/../../etc/passwd", b"x")
        .bytes();
    let (_dir, archive) = open(&bytes);

    // Act
    let error = archive.unwrap_err();

    // Assert
    refused(&error);
    assert!(error.cause().contains("climbs out"));
}

#[test]
fn archive_is_exit_13_when_a_name_starts_with_a_slash() {
    // Arrange
    let bytes = BundleFixture::new().entry("/etc/passwd", b"x").bytes();
    let (_dir, archive) = open(&bytes);

    // Act
    let error = archive.unwrap_err();

    // Assert
    refused(&error);
    assert!(error.cause().contains("climbs out"));
}

#[test]
fn archive_is_exit_13_when_two_entries_share_a_name() {
    // Arrange
    let bytes = BundleFixture::new()
        .entry("a", b"1")
        .entry("a", b"2")
        .bytes();
    let (_dir, archive) = open(&bytes);

    // Act
    let error = archive.unwrap_err();

    // Assert
    refused(&error);
    assert!(error.cause().contains("twice"));
}

#[test]
fn archive_is_exit_13_when_an_entry_is_encrypted() {
    // Arrange
    let mut bytes = BundleFixture::new().entry("a", b"x").bytes();
    let central = bytes
        .windows(4)
        .position(|w| w == 0x0201_4b50u32.to_le_bytes())
        .unwrap();
    bytes[central + 8] |= 1;
    let (_dir, archive) = open(&bytes);

    // Act
    let error = archive.unwrap_err();

    // Assert
    refused(&error);
    assert!(error.cause().contains("encrypted"));
}

#[test]
fn archive_never_panics_when_the_zip_is_cut_anywhere() {
    // Arrange
    let bytes = BundleFixture::new()
        .zip64()
        .entry("a", b"first")
        .deflated("b", SO)
        .bytes();
    let dir = tempfile::tempdir().unwrap();

    // Act
    let outcomes: Vec<bool> = (0..bytes.len())
        .map(|cut| {
            let path = dir.path().join(format!("cut{cut}.aab"));
            std::fs::write(&path, &bytes[..cut]).unwrap();
            Archive::open(&path).is_ok()
        })
        .collect();

    // Assert
    assert!(outcomes.iter().all(|ok| !ok));
    assert!(open(&bytes).1.is_ok());
}

#[test]
fn read_prefix_returns_the_first_bytes_when_the_entry_is_deflated() {
    // Arrange
    let bytes = BundleFixture::new()
        .deflated("lib", SO)
        .entry("raw", b"0123456789")
        .bytes();
    let (_dir, archive) = open(&bytes);
    let mut archive = archive.unwrap();
    let lib = archive.find("lib").cloned().unwrap();
    let raw = archive.find("raw").cloned().unwrap();

    // Act
    let prefix = archive.read_prefix(&lib, 8).unwrap();
    let whole = archive.read_prefix(&lib, 10_000).unwrap();
    let stored = archive.read_prefix(&raw, 4).unwrap();

    // Assert
    assert_eq!(prefix, &SO[..8]);
    assert_eq!(whole, SO);
    assert_eq!(stored, b"0123");
}

fn refusal() -> Refusal {
    Refusal {
        stage: Stage::Sdk,
        noun: "readable archive",
        fix: "download it again",
    }
}

#[test]
fn open_as_names_its_own_stage_and_noun_when_the_zip_is_refused() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, b"not a zip at all, not even close to one");

    // Act
    let error = Archive::open_as(&path, refusal()).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 11);
    assert!(error.cause().contains("is not a readable archive"));
    assert_eq!(error.fix(), Some("download it again"));
}

#[test]
fn entry_carries_made_by_and_external_attributes_when_the_directory_has_them() {
    // Arrange
    let bytes = BundleFixture::new()
        .entry("run", b"x")
        .attributes((3 << 8) | 20, 0o100_755 << 16)
        .bytes();
    let (_dir, archive) = open(&bytes);
    let archive = archive.unwrap();

    // Act
    let entry = archive.find("run").unwrap();

    // Assert
    assert_eq!(entry.made_by, (3 << 8) | 20);
    assert_eq!(entry.external, 0o100_755 << 16);
}

#[test]
fn copy_entry_streams_the_bytes_and_counts_them_when_the_crc_matches() {
    // Arrange
    let bytes = BundleFixture::new().deflated("a", &SO.repeat(2000)).bytes();
    let (_dir, archive) = open(&bytes);
    let mut archive = archive.unwrap();
    let entry = archive.find("a").cloned().unwrap();
    let mut sink = Vec::new();

    // Act
    let copied = archive.copy_entry(&entry, &mut sink, u64::MAX).unwrap();

    // Assert
    assert_eq!(copied, sink.len() as u64);
    assert_eq!(sink, SO.repeat(2000));
}

#[test]
fn copy_entry_is_refused_when_the_entry_does_not_inflate_to_its_declared_size() {
    // Arrange
    let bytes = BundleFixture::new()
        .deflated("a", b"twelve bytes")
        .declared_size(5)
        .bytes();
    let (_dir, archive) = open(&bytes);
    let mut archive = archive.unwrap();
    let entry = archive.find("a").cloned().unwrap();

    // Act
    let error = archive
        .copy_entry(&entry, &mut Vec::new(), u64::MAX)
        .unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 13);
    assert!(error.cause().contains("declared 5 bytes"));
}
