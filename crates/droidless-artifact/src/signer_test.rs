use droidless_core::Error;
use droidless_testkit::{BundleFixture, fake_certificate, pkcs7_with_certificate, sha256_hex};
use tempfile::TempDir;

use super::*;

fn open(fixture: &BundleFixture) -> (TempDir, Archive) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.aab");
    std::fs::write(&path, fixture.bytes()).unwrap();
    let archive = Archive::open(&path).unwrap();
    (dir, archive)
}

fn fingerprint(certificate: &[u8]) -> String {
    let hex = sha256_hex(certificate).to_uppercase();
    let pairs: Vec<&str> = (0..hex.len())
        .step_by(2)
        .map(|at| &hex[at..at + 2])
        .collect();
    pairs.join(":")
}

fn refused(error: &Error) {
    assert_eq!(error.exit_code(), 13);
    assert_eq!(error.cause().matches(" — ").count(), 0);
    assert!(error.cause().contains("is not a readable bundle"));
    assert!(
        error.cause().contains("META-INF/CERT.RSA"),
        "{}",
        error.cause()
    );
    assert_eq!(error.fix(), Some("build it again, or pass the .aab file"));
}

#[test]
fn signer_gives_the_certificate_fingerprint_when_the_bundle_is_signed() {
    // Arrange
    let certificate = fake_certificate(b"the first certificate");
    let (_dir, mut archive) = open(&BundleFixture::new().signed(&certificate));

    // Act
    let signer = read_signer(&mut archive).unwrap().unwrap();

    // Assert
    assert_eq!(signer.certificate_sha256, fingerprint(&certificate));
    assert_eq!(signer.certificate_sha256.len(), 32 * 3 - 1);
    assert_eq!(signer.files, ["META-INF/CERT.SF", "META-INF/CERT.RSA"]);
}

#[test]
fn signer_is_none_when_meta_inf_has_no_signature_block() {
    // Arrange
    let fixture = BundleFixture::new()
        .entry("META-INF/MANIFEST.MF", b"Manifest-Version: 1.0\r\n")
        .entry("META-INF/CERT.SF", b"Signature-Version: 1.0\r\n")
        .entry("META-INF/OTHER.RSA", b"a block with no .SF");

    // Act
    let (_dir, mut archive) = open(&fixture);
    let signer = read_signer(&mut archive).unwrap();

    // Assert
    assert_eq!(signer, None);
}

#[test]
fn signer_takes_the_first_pair_when_an_earlier_signature_file_has_no_block() {
    // Arrange
    let certificate = fake_certificate(b"second");
    let fixture = BundleFixture::new()
        .entry("META-INF/A.SF", b"no block for A")
        .entry("META-INF/B.SF", b"B")
        .entry("META-INF/B.EC", &pkcs7_with_certificate(&certificate));

    // Act
    let (_dir, mut archive) = open(&fixture);
    let signer = read_signer(&mut archive).unwrap().unwrap();

    // Assert
    assert_eq!(signer.files, ["META-INF/B.SF", "META-INF/B.EC"]);
    assert_eq!(signer.certificate_sha256, fingerprint(&certificate));
}

#[test]
fn signer_is_exit_13_when_a_der_length_runs_past_the_block() {
    // Arrange
    let mut block = pkcs7_with_certificate(&fake_certificate(b"a certificate"));
    block.truncate(block.len() - 12);
    let fixture = BundleFixture::new()
        .entry("META-INF/CERT.SF", b"sf")
        .entry("META-INF/CERT.RSA", &block);

    // Act
    let (_dir, mut archive) = open(&fixture);
    let error = read_signer(&mut archive).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 13);
    refused(&error);
}

#[test]
fn signer_is_exit_13_when_a_der_length_is_indefinite() {
    // Arrange
    let fixture = BundleFixture::new()
        .entry("META-INF/CERT.SF", b"sf")
        .entry("META-INF/CERT.RSA", &[0x30, 0x80, 0x06, 0x00, 0x00, 0x00]);

    // Act
    let (_dir, mut archive) = open(&fixture);
    let error = read_signer(&mut archive).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 13);
    refused(&error);
    assert!(error.cause().contains("indefinite"), "{}", error.cause());
}

#[test]
fn signer_is_exit_13_when_the_block_holds_no_certificate() {
    // Arrange
    let fixture = BundleFixture::new()
        .entry("META-INF/CERT.SF", b"sf")
        .entry("META-INF/CERT.RSA", &pkcs7_with_certificate(&[]));

    // Act
    let (_dir, mut archive) = open(&fixture);
    let error = read_signer(&mut archive).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 13);
    refused(&error);
    assert!(error.cause().contains("certificate"), "{}", error.cause());
}
