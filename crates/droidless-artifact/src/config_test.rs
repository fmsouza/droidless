use super::*;

/// A `BundleConfig` holding `optimizations.uncompress_native_libraries`.
fn config(enabled: u64, alignment: u64) -> Vec<u8> {
    let mut uncompress = vec![0x08, enabled as u8];
    uncompress.extend_from_slice(&[0x10, alignment as u8]);
    let mut optimizations = vec![0x12, uncompress.len() as u8];
    optimizations.extend_from_slice(&uncompress);
    let mut config = vec![0x12, optimizations.len() as u8];
    config.extend_from_slice(&optimizations);
    config
}

#[test]
fn alignment_is_16k_when_libraries_are_uncompressed_with_page_alignment_16k() {
    // Arrange
    let bytes = config(1, 2);

    // Act
    let alignment = read_alignment(&bytes).unwrap();

    // Assert
    assert_eq!(alignment, ZipAlignment::Aligned16K);
}

#[test]
fn alignment_is_64k_4k_or_unspecified_when_libraries_are_uncompressed() {
    // Arrange
    let configs = [config(1, 3), config(1, 1), config(1, 0)];

    // Act
    let alignments: Vec<_> = configs
        .iter()
        .map(|bytes| read_alignment(bytes).unwrap())
        .collect();

    // Assert
    assert_eq!(
        alignments,
        [
            ZipAlignment::Aligned64K,
            ZipAlignment::Aligned4K,
            ZipAlignment::Unspecified
        ]
    );
}

#[test]
fn alignment_is_compressed_when_uncompressing_is_not_enabled() {
    // Arrange
    let disabled = config(0, 1);

    // Act
    let from_disabled = read_alignment(&disabled).unwrap();
    let from_empty = read_alignment(&[]).unwrap();

    // Assert
    assert_eq!(from_disabled, ZipAlignment::Compressed);
    assert_eq!(from_empty, ZipAlignment::Compressed);
}

#[test]
fn alignment_is_an_error_when_the_page_alignment_is_not_one_droidless_knows() {
    // Arrange
    let bytes = config(1, 9);

    // Act
    let error = read_alignment(&bytes).unwrap_err();

    // Assert
    assert!(error.contains("alignment 9"), "{error}");
}

#[test]
fn alignment_is_an_error_when_a_length_runs_past_the_message() {
    // Arrange
    let mut bytes = config(1, 2);
    bytes.truncate(bytes.len() - 1);

    // Act
    let error = read_alignment(&bytes).unwrap_err();

    // Assert
    assert!(error.contains("runs past"), "{error}");
}
