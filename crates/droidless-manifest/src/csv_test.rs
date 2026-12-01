use super::*;

#[test]
fn csv_rows_keeps_one_field_when_quotes_hold_commas_quotes_and_line_breaks() {
    // Arrange
    let text = "a,\"b,c\",\"d\"\"e\",\"f\ng\"";
    // Act
    let rows = csv_rows(text).unwrap();
    // Assert
    assert_eq!(rows, vec![vec!["a", "b,c", "d\"e", "f\ng"]]);
}

#[test]
fn csv_rows_splits_rows_when_lines_end_with_crlf_or_lf_and_skips_blank_lines() {
    // Arrange
    let text = "a,b\r\nc,d\n\ne,\n";
    // Act
    let rows = csv_rows(text).unwrap();
    // Assert
    assert_eq!(rows, vec![vec!["a", "b"], vec!["c", "d"], vec!["e", ""]]);
}

#[test]
fn csv_rows_names_the_opening_line_when_a_quote_is_never_closed() {
    // Arrange
    let text = "a,b\nc,\"d\ne\n";
    // Act
    let problem = csv_rows(text).unwrap_err();
    // Assert
    assert_eq!(problem, CsvProblem::OpenQuote { line: 2 });
}
