use std::path::Path;

use droidless_core::{Error, Stage};

use super::{Resume, resumed_alike, shell_word, with_403_fix};

fn none() -> Resume<'static> {
    Resume {
        project: None,
        app: None,
        config: None,
        docker: false,
    }
}

fn failed() -> Error {
    Error::new(Stage::Sign, "jarsigner failed")
        .with_fix("read its output, then run droidless run --from sign")
}

#[test]
fn shell_word_leaves_a_plain_path_when_it_needs_no_quotes() {
    // Arrange
    let text = "/w/app-1/x.yml";
    // Act
    let word = shell_word(text);
    // Assert
    assert_eq!(word, "/w/app-1/x.yml");
}

#[test]
fn shell_word_quotes_a_path_when_it_holds_a_space() {
    // Arrange
    let text = "/tmp/my apps/a.yml";
    // Act
    let word = shell_word(text);
    // Assert
    assert_eq!(word, "'/tmp/my apps/a.yml'");
}

#[test]
fn shell_word_escapes_a_single_quote_when_one_is_inside() {
    // Arrange
    let text = "it's";
    // Act
    let word = shell_word(text);
    // Assert
    assert_eq!(word, "'it'\\''s'");
}

#[test]
fn resumed_alike_repeats_project_and_app_when_both_were_given() {
    // Arrange
    let resume = Resume {
        project: Some(Path::new("/w/app")),
        app: Some("com.x"),
        ..none()
    };
    // Act
    let error = resumed_alike(failed(), &resume);
    // Assert
    assert_eq!(
        error.fix(),
        Some("read its output, then run droidless run --project /w/app --app com.x --from sign")
    );
}

#[test]
fn resumed_alike_quotes_the_config_path_when_it_holds_a_space() {
    // Arrange
    let resume = Resume {
        config: Some(Path::new("/tmp/my apps/a.yml")),
        docker: true,
        ..none()
    };
    let error = Error::new(Stage::Build, "gradle failed")
        .with_fix("fix it, then run droidless run --from build");
    // Act
    let error = resumed_alike(error, &resume);
    // Assert
    assert_eq!(
        error.fix(),
        Some("fix it, then run droidless run --config '/tmp/my apps/a.yml' --docker --from build")
    );
}

#[test]
fn resumed_alike_keeps_the_error_when_no_option_was_given() {
    // Arrange
    let before = failed();
    let code = before.exit_code();
    // Act
    let error = resumed_alike(before, &none());
    // Assert
    assert_eq!(error.stage(), Stage::Sign);
    assert_eq!(error.exit_code(), code);
    assert_eq!(
        error.fix(),
        Some("read its output, then run droidless run --from sign")
    );
}

#[test]
fn with_403_fix_adds_the_permission_to_the_fix_when_google_answered_403() {
    // Arrange
    let error = Error::new(Stage::Account, "GET /x was refused (403)")
        .with_fix("check the account")
        .with_status(403);
    // Act
    let fixed = with_403_fix(error, "the service account needs P");
    // Assert
    assert_eq!(
        fixed.to_string(),
        "[account] GET /x was refused (403) \u{2014} check the account; the service account needs P"
    );
    assert_eq!(fixed.status(), Some(403));
}

#[test]
fn with_403_fix_keeps_the_error_when_the_status_is_not_403() {
    // Arrange
    let error = Error::new(Stage::Account, "GET /x failed (500)")
        .with_fix("try again")
        .with_status(500);
    // Act
    let kept = with_403_fix(error, "the service account needs P");
    // Assert
    assert_eq!(
        kept.to_string(),
        "[account] GET /x failed (500) \u{2014} try again"
    );
}
