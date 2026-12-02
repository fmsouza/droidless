use droidless_testkit::BundleFixture;
use tempfile::TempDir;

use super::*;

const LIMITS: ExtractLimits = ExtractLimits {
    max_total: 2 * 1024 * 1024 * 1024,
    max_entries: 1000,
};
const UNIX: u16 = (3 << 8) | 20;

struct Case {
    _dir: TempDir,
    archive: std::path::PathBuf,
    dest: std::path::PathBuf,
}

fn case(fixture: &BundleFixture) -> Case {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("tools.zip");
    fixture.write(&archive).unwrap();
    let dest = dir.path().join("sdk");
    Case {
        _dir: dir,
        archive,
        dest,
    }
}

fn partial(dest: &Path) -> std::path::PathBuf {
    let mut name = dest.file_name().unwrap().to_owned();
    name.push(".partial");
    dest.with_file_name(name)
}

fn assert_refused(fixture: &BundleFixture, reason: &str) {
    // Arrange
    let case = case(fixture);

    // Act
    let result = extract_zip(&case.archive, &case.dest, 0, LIMITS);

    // Assert
    let error = result.unwrap_err();
    assert_eq!(error.exit_code(), 11);
    assert!(error.cause().contains(&case.archive.display().to_string()));
    assert!(error.cause().contains(reason), "{}", error.cause());
    assert_eq!(error.fix(), Some("download it again"));
    assert!(!case.dest.exists());
    assert!(!partial(&case.dest).exists());
}

#[test]
fn extract_zip_writes_every_file_under_dest_when_the_archive_is_clean() {
    // Arrange
    let case = case(
        &BundleFixture::new()
            .entry("bin/", b"")
            .entry("bin/tool", b"first")
            .deflated("lib/deep/data.txt", &b"second ".repeat(100)),
    );

    // Act
    let extracted = extract_zip(&case.archive, &case.dest, 0, LIMITS).unwrap();

    // Assert
    assert_eq!(extracted.files, 2);
    assert_eq!(extracted.bytes, 5 + 700);
    assert_eq!(
        std::fs::read(case.dest.join("bin").join("tool")).unwrap(),
        b"first"
    );
    assert_eq!(
        std::fs::read(case.dest.join("lib").join("deep").join("data.txt")).unwrap(),
        b"second ".repeat(100)
    );
    assert!(!partial(&case.dest).exists());
}

#[test]
fn extract_zip_strips_the_first_segment_when_strip_is_1() {
    // Arrange
    let case = case(
        &BundleFixture::new()
            .entry("cmdline-tools/", b"")
            .entry("cmdline-tools/bin/sdkmanager", b"run"),
    );

    // Act
    let extracted = extract_zip(&case.archive, &case.dest, 1, LIMITS).unwrap();

    // Assert
    assert_eq!(extracted.files, 1);
    assert_eq!(
        std::fs::read(case.dest.join("bin").join("sdkmanager")).unwrap(),
        b"run"
    );
    assert!(!case.dest.join("cmdline-tools").exists());
}

#[test]
fn extract_zip_refuses_the_archive_when_a_name_has_dot_dot() {
    // Arrange / Act / Assert
    let fixture = BundleFixture::new()
        .entry("ok", b"fine")
        .entry("a/../../escape", b"x");
    assert_refused(&fixture, "escape");
}

#[test]
fn extract_zip_refuses_the_archive_when_a_name_starts_with_a_slash() {
    // Arrange / Act / Assert
    assert_refused(
        &BundleFixture::new().entry("/etc/passwd", b"x"),
        "/etc/passwd",
    );
}

#[test]
fn extract_zip_refuses_the_archive_when_a_name_has_a_backslash() {
    // Arrange / Act / Assert
    assert_refused(
        &BundleFixture::new().entry("ok", b"y").entry("a\\b", b"x"),
        "backslash",
    );
}

#[test]
fn extract_zip_refuses_the_archive_when_a_name_has_a_drive_prefix() {
    // Arrange / Act / Assert
    assert_refused(&BundleFixture::new().entry("C:/x", b"x"), "drive");
}

#[test]
fn extract_zip_refuses_the_archive_when_a_name_is_empty() {
    // Arrange / Act / Assert
    assert_refused(&BundleFixture::new().entry("", b"x"), "empty");
}

#[test]
fn extract_zip_refuses_the_archive_when_a_name_has_a_nul() {
    // Arrange / Act / Assert
    assert_refused(&BundleFixture::new().entry("a\0b", b"x"), "NUL");
}

#[test]
fn extract_zip_refuses_the_archive_when_an_entry_is_a_symlink() {
    // Arrange / Act / Assert
    assert_refused(
        &BundleFixture::new()
            .entry("ok", b"fine")
            .entry("link", b"/etc")
            .attributes(UNIX, 0o120_777 << 16),
        "symlink",
    );
}

#[test]
fn extract_zip_is_an_error_when_declared_sizes_exceed_the_limit() {
    // Arrange
    let case = case(
        &BundleFixture::new()
            .zip64()
            .entry("a", b"aaaa")
            .entry("b", b"bbbb")
            .declared_size(4 * 1024 * 1024 * 1024),
    );

    // Act
    let error = extract_zip(&case.archive, &case.dest, 0, LIMITS).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 11);
    assert!(error.cause().contains("declared"), "{}", error.cause());
    assert!(!case.dest.exists());
    assert!(!partial(&case.dest).exists());
}

#[test]
fn extract_zip_is_an_error_when_there_are_more_entries_than_the_limit() {
    // Arrange
    let case = case(&BundleFixture::new().entry("a", b"1").entry("b", b"2"));
    let limits = ExtractLimits {
        max_entries: 1,
        ..LIMITS
    };

    // Act
    let error = extract_zip(&case.archive, &case.dest, 0, limits).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 11);
    assert!(!case.dest.exists());
    assert!(!partial(&case.dest).exists());
}

#[test]
fn extract_zip_is_an_error_when_a_crc_differs() {
    // Arrange
    let case = case(
        &BundleFixture::new()
            .entry("a", b"fine")
            .entry("b", b"corrupt")
            .declared_crc(0xDEAD_BEEF),
    );

    // Act
    let error = extract_zip(&case.archive, &case.dest, 0, LIMITS).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 11);
    assert!(error.cause().contains("checksum"), "{}", error.cause());
    assert!(error.cause().contains(&case.archive.display().to_string()));
    assert!(!case.dest.exists());
    assert!(!partial(&case.dest).exists());
}

#[cfg(unix)]
#[test]
fn extract_zip_keeps_the_execute_bit_when_made_by_unix() {
    // Arrange
    use std::os::unix::fs::PermissionsExt;
    let case = case(
        &BundleFixture::new()
            .entry("run", b"#!/bin/sh")
            .attributes(UNIX, 0o100_750 << 16)
            .entry("data", b"d")
            .attributes(UNIX, 0o100_600 << 16)
            .entry("dos", b"d"),
    );

    // Act
    extract_zip(&case.archive, &case.dest, 0, LIMITS).unwrap();

    // Assert
    let mode = |name: &str| {
        std::fs::metadata(case.dest.join(name))
            .unwrap()
            .permissions()
            .mode()
            & 0o7777
    };
    assert_eq!(mode("run"), 0o755);
    assert_eq!(mode("data"), 0o644);
    assert_eq!(mode("dos"), 0o644);
}

#[test]
fn extract_zip_writes_the_entry_when_it_is_larger_than_16_mib() {
    // Arrange
    let big = vec![7u8; 20 * 1024 * 1024];
    let case = case(&BundleFixture::new().deflated("big.bin", &big));

    // Act
    let extracted = extract_zip(&case.archive, &case.dest, 0, LIMITS).unwrap();

    // Assert
    assert_eq!(extracted.bytes, big.len() as u64);
    assert_eq!(std::fs::read(case.dest.join("big.bin")).unwrap(), big);
}

#[test]
fn extract_zip_replaces_a_stale_partial_directory_when_one_is_left_over() {
    // Arrange
    let case = case(&BundleFixture::new().entry("a", b"1"));
    std::fs::create_dir_all(partial(&case.dest)).unwrap();
    std::fs::write(partial(&case.dest).join("stale"), b"old").unwrap();

    // Act
    extract_zip(&case.archive, &case.dest, 0, LIMITS).unwrap();

    // Assert
    assert!(case.dest.join("a").exists());
    assert!(!case.dest.join("stale").exists());
}
