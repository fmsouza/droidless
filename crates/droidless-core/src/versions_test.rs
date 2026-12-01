use super::*;

const GOOD: &str = "PLAY_TARGET_API=36\nPLAY_TARGET_API_WEAR=35\nPLAY_TARGET_API_AUTOMOTIVE=35\n\
PLAY_TARGET_API_TV=34\nPLAY_TARGET_API_XR=34\nPLAY_16KB_TARGET_API=35\nPLAY_16KB_FROM=2027-02-01\n";

#[test]
fn play_floors_parse_when_read_from_versions_env() {
    // Arrange
    let from = parse_date("2027-02-01").unwrap();
    // Act
    let floors = play_floors().unwrap();
    // Assert
    assert_eq!(
        floors,
        PlayFloors {
            phone: 36,
            wear: 35,
            automotive: 35,
            tv: 34,
            xr: 34,
            page_size_target: 35,
            page_size_from: from,
        }
    );
}

#[test]
fn parse_skips_comments_and_blank_lines_when_the_file_has_them() {
    // Arrange
    let text = format!("# a comment\n\n   \n{GOOD}# the end\n");
    // Act
    let floors = parse(&text).unwrap();
    // Assert
    assert_eq!(floors.phone, 36);
}

#[test]
fn parse_names_the_key_when_one_is_missing() {
    // Arrange
    let text = GOOD.replace("PLAY_TARGET_API_TV=34\n", "");
    // Act
    let error = parse(&text).unwrap_err();
    // Assert
    assert_eq!(error, "PLAY_TARGET_API_TV is missing");
}

#[test]
fn parse_names_the_line_when_a_value_is_not_a_number() {
    // Arrange
    let text = GOOD.replace("PLAY_TARGET_API=36", "PLAY_TARGET_API=thirty");
    // Act
    let error = parse(&text).unwrap_err();
    // Assert
    assert_eq!(error, "line 1: PLAY_TARGET_API is not a number");
}

#[test]
fn parse_names_the_line_when_the_date_is_not_on_the_calendar() {
    // Arrange
    let text = GOOD.replace("2027-02-01", "2027-02-30");
    // Act
    let error = parse(&text).unwrap_err();
    // Assert
    assert_eq!(error, "line 7: PLAY_16KB_FROM is not a date as YYYY-MM-DD");
}

#[test]
fn parse_names_the_line_when_a_key_is_unknown_or_repeated() {
    // Arrange
    let unknown = format!("{GOOD}PLAY_NEW=1\n");
    let repeated = format!("{GOOD}PLAY_TARGET_API=37\n");
    // Act
    let unknown = parse(&unknown).unwrap_err();
    let repeated = parse(&repeated).unwrap_err();
    // Assert
    assert_eq!(unknown, "line 8: PLAY_NEW is not a key droidless reads");
    assert_eq!(repeated, "line 8: PLAY_TARGET_API is set twice");
}

#[test]
fn parse_names_the_line_when_it_is_not_a_key_and_a_value() {
    // Arrange
    let text = format!("{GOOD}just words\n");
    // Act
    let error = parse(&text).unwrap_err();
    // Assert
    assert_eq!(error, "line 8: expected KEY=value");
}

#[test]
fn versions_error_is_a_run_error_with_one_dash_when_the_file_cannot_be_read() {
    // Arrange
    let reason = String::from("PLAY_TARGET_API is missing");
    // Act
    let error = unreadable(&reason);
    // Assert
    assert_eq!(error.exit_code(), 2);
    assert_eq!(
        error.to_string(),
        "[run] versions.env cannot be read: PLAY_TARGET_API is missing — report this as a bug"
    );
}
