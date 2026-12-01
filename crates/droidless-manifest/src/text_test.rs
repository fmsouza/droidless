use super::*;

#[test]
fn normalise_drops_bom_crlf_and_final_newlines_when_a_file_has_them() {
    // Arrange
    let raw = "\u{FEFF}a\r\nb\r\n\n";
    // Act
    let value = normalise(raw);
    // Assert
    assert_eq!(value, "a\nb");
    assert_eq!(normalise("a  "), "a  ");
}

#[test]
fn char_count_counts_scalar_values_when_text_has_accents() {
    // Arrange
    let accents = "é".repeat(30);
    // Act / Assert
    assert_eq!(char_count(&accents), 30);
    assert_eq!(char_count("👍"), 1);
}

#[test]
fn text_file_bytes_end_with_one_newline_when_the_value_is_not_empty() {
    // Arrange / Act / Assert
    assert_eq!(text_file_bytes("a"), b"a\n".to_vec());
    assert_eq!(text_file_bytes(""), Vec::<u8>::new());
}

#[test]
fn text_field_names_files_wire_names_and_limits_when_listed() {
    // Arrange / Act
    let rows: Vec<_> = TextField::ALL
        .into_iter()
        .map(|field| (field.file_name(), field.wire(), field.limit()))
        .collect();
    // Assert
    assert_eq!(
        rows,
        vec![
            ("title.txt", "title", Some(30)),
            ("short_description.txt", "shortDescription", Some(80)),
            ("full_description.txt", "fullDescription", Some(4000)),
            ("video_url.txt", "video", None),
        ]
    );
    assert_eq!(RELEASE_NOTES_LIMIT, 500);
}
