use super::*;

#[test]
fn exit_code_matches_the_spec_table_when_asked_for_every_stage() {
    // Arrange
    let table = [
        (Stage::Run, 2, "run"),
        (Stage::Config, 10, "config"),
        (Stage::Sdk, 11, "sdk"),
        (Stage::Build, 12, "build"),
        (Stage::Check, 13, "check"),
        (Stage::Sign, 14, "sign"),
        (Stage::Upload, 15, "upload"),
        (Stage::Prepare, 19, "prepare"),
        (Stage::Account, 20, "account"),
        (Stage::Preflight, 21, "release"),
        (Stage::InReview, 22, "release"),
        (Stage::Input, 23, "input"),
        (Stage::WebSession, 24, "web"),
        (Stage::ConsoleShape, 25, "web"),
        (Stage::Usage, 64, "usage"),
    ];
    // Act
    let got: Vec<_> = table
        .iter()
        .map(|(s, _, _)| (s.exit_code(), s.label()))
        .collect();
    // Assert
    let want: Vec<_> = table.iter().map(|(_, c, l)| (*c, *l)).collect();
    assert_eq!(got, want);
}

#[test]
fn display_is_stage_cause_and_fix_when_a_fix_is_given() {
    // Arrange
    let error =
        Error::new(Stage::Config, "droidless.yml has no package").with_fix("add `package:`");
    // Act
    let text = error.to_string();
    // Assert
    assert_eq!(
        text,
        "[config] droidless.yml has no package — add `package:`"
    );
}

#[test]
fn display_has_no_dash_when_no_fix_is_given() {
    // Arrange
    let error = Error::new(Stage::Sign, "jarsigner was not found");
    // Act
    let text = error.to_string();
    // Assert
    assert_eq!(text, "[sign] jarsigner was not found");
}

#[test]
fn cause_is_the_text_alone_when_the_error_has_a_stage_and_a_fix() {
    // Arrange
    let error = Error::new(Stage::Config, "the store refuses").with_fix("unlock it");
    // Act
    let cause = error.cause();
    // Assert
    assert_eq!(cause, "the store refuses");
}
