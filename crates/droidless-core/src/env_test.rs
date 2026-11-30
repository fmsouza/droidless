use super::*;
use crate::Stage;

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
