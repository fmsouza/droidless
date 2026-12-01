use super::*;

#[test]
fn png_starts_with_the_signature_and_differs_when_seeds_differ() {
    // Arrange
    let first = png(512, 512, false, 1);
    let second = png(512, 512, false, 2);
    // Act
    let alpha = png(512, 512, true, 1);
    // Assert
    assert!(first.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_ne!(first, second);
    assert_eq!(&first[12..16], b"IHDR");
    assert_eq!(&first[16..20], 512_u32.to_be_bytes());
    assert_eq!(first[25], 2, "colour type 2 has no alpha");
    assert_eq!(alpha[25], 6, "colour type 6 has alpha");
    assert!(first.ends_with(b"IEND\0\0\0\0"));
}

#[test]
fn jpeg_holds_its_size_and_differs_when_seeds_differ() {
    // Arrange
    let first = jpeg(320, 480, 1);
    // Act
    let second = jpeg(320, 480, 2);
    // Assert
    assert!(first.starts_with(&[0xff, 0xd8]));
    assert!(first.ends_with(&[0xff, 0xd9]));
    assert_ne!(first, second);
    let sof = first
        .windows(2)
        .position(|pair| pair == [0xff, 0xc0])
        .unwrap();
    assert_eq!(&first[sof + 5..sof + 7], 480_u16.to_be_bytes());
    assert_eq!(&first[sof + 7..sof + 9], 320_u16.to_be_bytes());
}

#[test]
fn sha256_hex_is_the_lower_case_digest_when_given_bytes() {
    // Arrange
    let bytes = b"hello";
    // Act
    let digest = sha256_hex(bytes);
    // Assert
    assert_eq!(
        digest,
        "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
    );
}
