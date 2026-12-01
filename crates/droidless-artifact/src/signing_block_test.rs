use droidless_testkit::{ApkFixture, V2_BLOCK_ID, fake_certificate, signing_block};
use tempfile::TempDir;

use crate::zip::Refusal;

use super::*;

fn open(fixture: &ApkFixture) -> (TempDir, Archive) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.apk");
    std::fs::write(&path, fixture.bytes()).unwrap();
    let archive = Archive::open_as(&path, Refusal::APK).unwrap();
    (dir, archive)
}

fn refused(error: &droidless_core::Error) {
    assert_eq!(error.exit_code(), 13);
    assert!(
        error.cause().contains("APK Signing Block"),
        "{}",
        error.cause()
    );
}

#[test]
fn read_signing_block_is_empty_when_the_apk_has_none() {
    // Arrange
    let (_dir, mut archive) = open(&ApkFixture::new());

    // Act
    let block = read_signing_block(&mut archive).unwrap();

    // Assert
    assert_eq!(block, SigningBlock::default());
}

#[test]
fn read_signing_block_finds_both_signers_when_v2_and_v3_sign() {
    // Arrange
    let v2 = fake_certificate(b"two");
    let v3 = fake_certificate(b"three");
    let fixture = ApkFixture::new()
        .block_pair(0x4242_4242, b"padding pair")
        .v2_signed(&v2)
        .v3_signed(&v3);
    let (_dir, mut archive) = open(&fixture);

    // Act
    let block = read_signing_block(&mut archive).unwrap();

    // Assert
    assert_eq!(block.v2.unwrap().certificate_sha256, fingerprint(&v2));
    assert_eq!(block.v3.unwrap().certificate_sha256, fingerprint(&v3));
}

#[test]
fn read_signing_block_is_an_error_when_its_size_runs_before_the_file() {
    // Arrange
    let mut block = signing_block(&[(V2_BLOCK_ID, vec![0; 8])]);
    let at = block.len() - 24;
    block[at..at + 8].copy_from_slice(&(1u64 << 40).to_le_bytes());
    let (_dir, mut archive) = open(&ApkFixture::new().raw_block(&block));

    // Act
    let error = read_signing_block(&mut archive).unwrap_err();

    // Assert
    refused(&error);
    assert!(error.cause().contains("claims"), "{}", error.cause());
}

#[test]
fn read_signing_block_is_an_error_when_its_two_sizes_differ() {
    // Arrange
    let mut block = signing_block(&[(V2_BLOCK_ID, vec![0; 8])]);
    block[0] ^= 0x01;
    let (_dir, mut archive) = open(&ApkFixture::new().raw_block(&block));

    // Act
    let error = read_signing_block(&mut archive).unwrap_err();

    // Assert
    refused(&error);
    assert!(error.cause().contains("two sizes"), "{}", error.cause());
}

#[test]
fn read_signing_block_is_an_error_when_a_pair_runs_past_the_block() {
    // Arrange
    let mut block = signing_block(&[(V2_BLOCK_ID, vec![0; 8])]);
    block[8..16].copy_from_slice(&4096u64.to_le_bytes());
    let (_dir, mut archive) = open(&ApkFixture::new().raw_block(&block));

    // Act
    let error = read_signing_block(&mut archive).unwrap_err();

    // Assert
    refused(&error);
    assert!(error.cause().contains("pair"), "{}", error.cause());
}

#[test]
fn read_signing_block_is_an_error_when_the_v2_signer_is_cut_short() {
    // Arrange
    let value = [200u32.to_le_bytes(), 0u32.to_le_bytes()].concat();
    let fixture = ApkFixture::new().block_pair(V2_BLOCK_ID, &value);
    let (_dir, mut archive) = open(&fixture);

    // Act
    let error = read_signing_block(&mut archive).unwrap_err();

    // Assert
    refused(&error);
    assert!(error.cause().contains("v2"), "{}", error.cause());
}

#[test]
fn read_signing_block_is_an_error_when_the_v2_signer_has_no_certificate() {
    // Arrange
    let fixture = ApkFixture::new().v2_signed(&[]);
    let (_dir, mut archive) = open(&fixture);

    // Act
    let error = read_signing_block(&mut archive).unwrap_err();

    // Assert
    refused(&error);
    assert!(error.cause().contains("certificate"), "{}", error.cause());
}
