use std::path::Path;

use droidless_core::{Error, Stage};

use super::{Resume, resumed_alike, shell_word};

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
