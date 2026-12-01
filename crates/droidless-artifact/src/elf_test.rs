use std::path::Path;

use droidless_core::Error;
use droidless_testkit::elf_with_alignments;

use super::*;

const NAME: &str = "base/lib/arm64-v8a/libx.so";

fn align(bytes: &[u8]) -> Result<u64> {
    smallest_load_align(Refusal::BUNDLE, Path::new("app.aab"), NAME, bytes)
}

fn refused(error: &Error, reason: &str) {
    assert_eq!(error.exit_code(), 13);
    assert_eq!(error.cause().matches(" — ").count(), 0);
    assert!(error.cause().contains("is not a readable bundle"));
    assert!(error.cause().contains(NAME));
    assert!(error.cause().contains(reason), "{}", error.cause());
    assert_eq!(error.fix(), Some("build it again, or pass the .aab file"));
}

#[test]
fn elf_alignment_is_16384_when_every_load_segment_is_so_aligned() {
    // Arrange
    let elf = elf_with_alignments(&[16384, 65536, 16384]);

    // Act
    let smallest = align(&elf).unwrap();

    // Assert
    assert_eq!(smallest, 16384);
}

#[test]
fn elf_alignment_names_the_smallest_when_one_segment_is_4096() {
    // Arrange
    let elf = elf_with_alignments(&[16384, 4096, 65536]);

    // Act
    let smallest = align(&elf).unwrap();

    // Assert
    assert_eq!(smallest, 4096);
}

#[test]
fn elf_alignment_skips_other_segments_when_a_header_is_not_a_load() {
    // Arrange: the first program header becomes PT_DYNAMIC (2) with a small alignment.
    let mut elf = elf_with_alignments(&[4, 16384]);
    elf[64..68].copy_from_slice(&2u32.to_le_bytes());

    // Act
    let smallest = align(&elf).unwrap();

    // Assert
    assert_eq!(smallest, 16384);
}

#[test]
fn elf_is_exit_13_when_the_program_header_count_runs_past_the_file() {
    // Arrange
    let mut elf = elf_with_alignments(&[16384]);
    elf[56..58].copy_from_slice(&200u16.to_le_bytes());

    // Act
    let error = align(&elf).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 13);
    refused(&error, "program headers");
}

#[test]
fn elf_is_exit_13_when_the_program_header_count_is_above_4096() {
    // Arrange
    let mut elf = elf_with_alignments(&[16384]);
    elf[56..58].copy_from_slice(&4097u16.to_le_bytes());

    // Act
    let error = align(&elf).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 13);
    refused(&error, "program headers");
}

#[test]
fn elf_is_exit_13_when_the_file_is_32_bit() {
    // Arrange
    let mut elf = elf_with_alignments(&[16384]);
    elf[4] = 1;

    // Act
    let error = align(&elf).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 13);
    refused(&error, "is not a 64-bit little-endian ELF file");
}

#[test]
fn elf_is_exit_13_when_the_file_is_big_endian() {
    // Arrange
    let mut elf = elf_with_alignments(&[16384]);
    elf[5] = 2;

    // Act
    let error = align(&elf).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 13);
    refused(&error, "is not a 64-bit little-endian ELF file");
}

#[test]
fn elf_is_exit_13_when_the_file_is_not_an_elf() {
    // Arrange
    let bytes = b"MZ not an ELF at all, though it is longer than a header should be.......";

    // Act
    let error = align(bytes).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 13);
    refused(&error, "is not a 64-bit little-endian ELF file");
}

#[test]
fn elf_is_exit_13_when_the_library_has_no_load_segment() {
    // Arrange
    let mut elf = elf_with_alignments(&[16384]);
    elf[64..68].copy_from_slice(&2u32.to_le_bytes());

    // Act
    let error = align(&elf).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 13);
    refused(&error, "no loadable segment");
}

#[test]
fn elf_is_exit_13_when_the_program_header_entries_are_too_small() {
    // Arrange
    let mut elf = elf_with_alignments(&[16384]);
    elf[54..56].copy_from_slice(&32u16.to_le_bytes());

    // Act
    let error = align(&elf).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 13);
    refused(&error, "program headers");
}
