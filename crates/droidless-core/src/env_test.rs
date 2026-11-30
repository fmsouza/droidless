use super::*;
use crate::{Os, Stage};

#[test]
fn no_input_is_read_when_the_value_is_documented() {
    // Arrange
    let cases = [
        (None, false),
        (Some(""), false),
        (Some("0"), false),
        (Some("false"), false),
        (Some("1"), true),
        (Some("TRUE"), true),
    ];
    // Act
    let got: Vec<_> = cases
        .iter()
        .map(|(value, _)| {
            let env = Env::from_pairs(value.map(|v| ("DROIDLESS_NO_INPUT", v)));
            env.no_input().ok()
        })
        .collect();
    // Assert
    let want: Vec<_> = cases.iter().map(|(_, on)| Some(*on)).collect();
    assert_eq!(got, want);
}

#[test]
fn no_input_is_a_config_error_when_the_value_is_unknown() {
    // Arrange
    let env = Env::from_pairs([("DROIDLESS_NO_INPUT", "yes")]);
    // Act
    let error = env.no_input().unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(error.to_string().contains("DROIDLESS_NO_INPUT"));
    assert!(error.to_string().contains("yes"));
}

#[test]
fn debug_hides_values_when_env_holds_a_secret() {
    // Arrange
    let env = Env::from_pairs([("DROIDLESS_UPLOAD_KEYSTORE_PASSWORD", "s3cr3t-value")]);
    // Act
    let shown = format!("{env:?}");
    // Assert
    assert!(!shown.contains("s3cr3t-value"), "{shown}");
    assert!(
        shown.contains("DROIDLESS_UPLOAD_KEYSTORE_PASSWORD"),
        "{shown}"
    );
    assert!(shown.contains("<redacted>"), "{shown}");
}

#[test]
fn get_ignores_the_case_of_a_name_when_the_system_is_windows() {
    // Arrange
    let env = Env::for_os(
        Os::Windows,
        [
            ("droidless_no_input", "1"),
            ("Path", "C:\\a"),
            ("PATH", "C:\\b"),
        ],
    );
    // Act
    let no_input = env.no_input();
    let path = env.get("path");
    // Assert
    assert_eq!(no_input.ok(), Some(true));
    assert_eq!(path, Some("C:\\b"));
    assert_eq!(env.pairs().count(), 2);
    assert!(env.pairs().any(|(name, _)| name == "PATH"));
}

#[test]
fn get_respects_the_case_of_a_name_when_the_system_is_not_windows() {
    // Arrange
    let pairs = [
        ("droidless_no_input", "1"),
        ("Path", "C:\\a"),
        ("PATH", "C:\\b"),
    ];
    // Act
    let linux = Env::for_os(Os::Linux, pairs);
    let macos = Env::for_os(Os::Macos, pairs);
    // Assert
    assert_eq!(linux.no_input().ok(), Some(false));
    assert_eq!(macos.no_input().ok(), Some(false));
    assert_eq!(linux.get("path"), None);
    assert_eq!(linux.pairs().count(), 3);
}

#[test]
fn os_is_the_given_one_when_the_env_is_made_for_it() {
    // Arrange
    let env = Env::for_os(Os::Windows, [("A", "1")]);
    // Act
    let os = env.os();
    // Assert
    assert_eq!(os, Os::Windows);
    assert_eq!(Env::from_pairs([("A", "1")]).os(), Os::current());
}

#[test]
fn current_program_is_a_path_when_the_system_knows_it() {
    // Arrange / Act
    let program = Env::current_program();
    // Assert
    assert!(program.is_ok_and(|p| p.is_absolute()));
}

#[test]
fn no_secret_store_is_true_only_when_the_variable_is_one() {
    // Arrange
    let cases = [
        (None, false),
        (Some(""), false),
        (Some("0"), false),
        (Some("true"), false),
        (Some("1"), true),
    ];
    // Act
    let got: Vec<bool> = cases
        .iter()
        .map(|(value, _)| {
            let pairs: Vec<(&str, &str)> = value
                .iter()
                .map(|v| ("DROIDLESS_NO_SECRET_STORE", *v))
                .collect();
            Env::from_pairs(pairs).no_secret_store()
        })
        .collect();
    // Assert
    let want: Vec<bool> = cases.iter().map(|(_, w)| *w).collect();
    assert_eq!(got, want);
}
