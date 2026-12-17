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
        (Stage::Listing, 20, "listing"),
        (Stage::Testers, 20, "testers"),
        (Stage::Preflight, 21, "release"),
        (Stage::InReview, 22, "release"),
        (Stage::Input, 23, "input"),
        (Stage::WebSession, 24, "web"),
        (Stage::ConsoleShape, 25, "web"),
        (Stage::WebWrite, 26, "web"),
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

#[test]
fn fix_is_the_fix_alone_when_the_error_has_one() {
    // Arrange
    let fixed = Error::new(Stage::Config, "the store refuses").with_fix("unlock it");
    let bare = Error::new(Stage::Config, "the store refuses");
    // Act
    let (fix, none) = (fixed.fix(), bare.fix());
    // Assert
    assert_eq!(fix, Some("unlock it"));
    assert_eq!(none, None);
}

#[test]
fn restaged_changes_only_the_named_stage_when_asked() {
    // Arrange
    let config = Error::new(Stage::Config, "the file is bad").with_fix("fix the file");
    let input = Error::new(Stage::Input, "the input is bad").with_fix("fix the input");
    // Act
    let moved = config.restaged(Stage::Config, Stage::Account);
    let kept = input.restaged(Stage::Config, Stage::Account);
    // Assert
    assert_eq!(moved.stage(), Stage::Account);
    assert_eq!(
        moved.to_string(),
        "[account] the file is bad — fix the file"
    );
    assert_eq!(kept.stage(), Stage::Input);
    assert_eq!(kept.to_string(), "[input] the input is bad — fix the input");
}

#[test]
fn status_is_kept_when_an_error_is_restaged() {
    // Arrange
    let error = Error::new(Stage::Account, "Google refused")
        .with_fix("run it again")
        .with_status(403);
    // Act
    let moved = error.restaged(Stage::Account, Stage::Upload);
    // Assert
    assert_eq!(moved.stage(), Stage::Upload);
    assert_eq!(moved.status(), Some(403));
    assert_eq!(Error::new(Stage::Account, "x").status(), None);
}

#[test]
fn quoted_folds_whitespace_and_dashes_when_googles_text_has_them() {
    // Arrange
    let cases = [
        ("a\n\tb  c — d", 100, "a b c; d"),
        ("  x \r\n", 100, "x"),
        ("abc —def", 5, "abc"),
        ("a — — b", 100, "a;; b"),
    ];
    let accents = "é".repeat(10);
    // Act
    let shown = cases.map(|(text, max, _)| quoted(text, max));
    let cut = quoted(&accents, 3);
    // Assert
    for (shown, (_, _, expected)) in shown.iter().zip(cases) {
        assert_eq!(shown, expected);
    }
    assert_eq!(cut, "ééé");
}

#[test]
fn quoted_drops_a_leading_dash_when_the_text_starts_with_one() {
    // Arrange
    let cases = [
        ("— no such image", "no such image"),
        ("— — x", "x"),
        ("—", ""),
    ];
    // Act
    let shown = cases.map(|(text, _)| quoted(text, 100));
    // Assert
    for (shown, (_, expected)) in shown.iter().zip(cases) {
        assert_eq!(shown, expected);
    }
    assert_eq!(
        format!("[sdk] docker said: {} — fix it", shown[0])
            .matches(" — ")
            .count(),
        1
    );
}
