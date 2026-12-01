use super::*;

fn all(bytes: &[u8]) -> Vec<Result<(u32, Value<'_>), String>> {
    fields(bytes).collect()
}

#[test]
fn fields_is_an_error_when_a_length_runs_past_the_buffer() {
    // Arrange
    let bytes = [0x0a, 0x05, 1, 2];

    // Act
    let read = all(&bytes);

    // Assert
    assert_eq!(read.len(), 1);
    assert!(read[0].as_ref().is_err_and(|e| e.contains("length")));
}

#[test]
fn fields_is_an_error_when_a_varint_has_eleven_bytes() {
    // Arrange
    let mut bytes = vec![0x08];
    bytes.extend([0x80; 10]);
    bytes.push(0x01);

    // Act
    let read = all(&bytes);

    // Assert
    assert_eq!(read.len(), 1);
    assert!(read[0].as_ref().is_err_and(|e| e.contains("varint")));
}

#[test]
fn fields_reads_a_varint_of_ten_bytes_when_it_fits_in_sixty_four_bits() {
    // Arrange
    let mut bytes = vec![0x08];
    bytes.extend([0xff; 9]);
    bytes.push(0x01);

    // Act
    let read = all(&bytes);

    // Assert
    assert_eq!(read, vec![Ok((1, Value::Varint(u64::MAX)))]);
}

#[test]
fn fields_is_an_error_when_a_varint_of_ten_bytes_overflows() {
    // Arrange
    let mut bytes = vec![0x08];
    bytes.extend([0xff; 9]);
    bytes.push(0x02);

    // Act
    let read = all(&bytes);

    // Assert
    assert!(read[0].is_err());
}

#[test]
fn fields_skips_unknown_fields_when_reading() {
    // Arrange
    let mut bytes = vec![0x08, 0x96, 0x01]; // field 1: varint 150
    bytes.extend([0x11, 1, 0, 0, 0, 0, 0, 0, 0]); // field 2: fixed64 1
    bytes.extend([0x1a, 0x02, b'h', b'i']); // field 3: bytes "hi"
    bytes.extend([0x25, 7, 0, 0, 0]); // field 4: fixed32 7
    bytes.extend([0x28, 0x01]); // field 5: varint 1

    // Act
    let wanted = fields(&bytes)
        .filter_map(core::result::Result::ok)
        .find(|(field, _)| *field == 5);
    let all = all(&bytes);

    // Assert
    assert_eq!(wanted, Some((5, Value::Varint(1))));
    assert_eq!(
        all,
        vec![
            Ok((1, Value::Varint(150))),
            Ok((2, Value::Fixed64(1))),
            Ok((3, Value::Bytes(b"hi"))),
            Ok((4, Value::Fixed32(7))),
            Ok((5, Value::Varint(1))),
        ]
    );
}

#[test]
fn fields_is_an_error_when_the_wire_type_is_a_group() {
    // Arrange
    let start = [0x0b];
    let end = [0x0c];

    // Act
    let started = all(&start);
    let ended = all(&end);

    // Assert
    assert!(started[0].as_ref().is_err_and(|e| e.contains("group")));
    assert!(ended[0].as_ref().is_err_and(|e| e.contains("group")));
}

#[test]
fn fields_is_an_error_when_the_field_number_is_zero() {
    // Arrange
    let bytes = [0x00, 0x01];

    // Act
    let read = all(&bytes);

    // Assert
    assert!(
        read[0]
            .as_ref()
            .is_err_and(|e| e.contains("field number 0"))
    );
}

#[test]
fn fields_is_an_error_when_a_fixed_value_is_cut_short() {
    // Arrange
    let fixed32 = [0x25, 1, 2];
    let fixed64 = [0x11, 1, 2, 3];

    // Act
    let short32 = all(&fixed32);
    let short64 = all(&fixed64);

    // Assert
    assert!(short32[0].is_err());
    assert!(short64[0].is_err());
}

#[test]
fn fields_ends_after_an_error_when_the_bytes_are_bad() {
    // Arrange
    let bytes = [0x0a, 0x05, 1, 2, 0x08, 0x01];

    // Act
    let read = all(&bytes);

    // Assert
    assert_eq!(read.len(), 1);
    assert!(read[0].is_err());
}

#[test]
fn fields_is_empty_when_there_are_no_bytes() {
    // Arrange
    let bytes: [u8; 0] = [];

    // Act
    let read = all(&bytes);

    // Assert
    assert!(read.is_empty());
}

#[test]
fn fields_returns_slices_of_its_input_when_decoding() {
    // Arrange
    let mut bytes = vec![0x0a, 0x03, 1, 2, 3, 0x08, 0x01, 0x12, 0x02, 4, 5];
    bytes.extend([0x1a, 0x00]);
    let range = bytes.as_ptr_range();

    // Act
    let read = all(&bytes);

    // Assert
    let slices: Vec<&[u8]> = read
        .iter()
        .filter_map(|field| match field {
            Ok((_, Value::Bytes(slice))) => Some(*slice),
            _ => None,
        })
        .collect();
    assert_eq!(slices.len(), 3);
    for slice in slices {
        let inside = slice.as_ptr_range();
        assert!(
            range.start <= inside.start && inside.end <= range.end,
            "{slice:?} lies outside the input"
        );
    }
}

#[test]
fn fields_is_an_error_without_reading_when_a_length_claims_4_gib() {
    // Arrange: field 1, wire type 2, a length of 2^32, then 11 more bytes: 16 in all.
    let mut bytes = vec![0x0a, 0x80, 0x80, 0x80, 0x80, 0x10];
    bytes.extend([0xaa; 10]);
    assert_eq!(bytes.len(), 16);

    // Act
    let read = all(&bytes);

    // Assert
    assert_eq!(read.len(), 1);
    assert!(read[0].as_ref().is_err_and(|e| e.contains("runs past")));
}
