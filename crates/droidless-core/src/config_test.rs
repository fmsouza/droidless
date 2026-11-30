use super::*;
use std::time::Duration;

const HOUR: u64 = 3_600;

fn dirs(config: &str) -> Dirs {
    Dirs {
        config: config.into(),
        data: "/d".into(),
        state: "/s".into(),
        runtime: None,
    }
}

#[test]
fn parse_gives_the_defaults_when_the_file_is_empty() {
    // Arrange
    let text = "";
    // Act
    let config = UserConfig::parse(text, "/c/config.yml").unwrap();
    // Assert
    assert_eq!(config.developer, None);
    assert_eq!(config.store.backend, Backend::Auto);
    assert_eq!(config.store.helper, None);
    assert_eq!(config.unlock.duration, Duration::from_secs(8 * HOUR));
    assert_eq!(config.unlock.idle, Duration::from_secs(2 * HOUR));
    assert_eq!(config.unlock.maximum, Duration::from_secs(7 * 24 * HOUR));
    assert!(config.unlock.lock_on_sleep);
    assert!(config.unlock.lock_on_screen_lock);
    assert_eq!(config, UserConfig::default());
}

#[test]
fn parse_reads_every_key_when_the_file_sets_them() {
    // Arrange
    let text = "developer: \"1234567890123456789\"\n\
                secrets:\n  backend: helper\n  helper: secret-tool\n\
                unlock:\n  duration: 4h\n  idle: 30m\n  maximum: 2d\n  \
                lockOnSleep: false\n  lockOnScreenLock: false\n";
    // Act
    let config = UserConfig::parse(text, "/c/config.yml").unwrap();
    // Assert
    assert_eq!(config.developer.as_deref(), Some("1234567890123456789"));
    assert_eq!(config.store.backend, Backend::Helper);
    assert_eq!(config.store.helper.as_deref(), Some("secret-tool"));
    assert_eq!(config.unlock.duration, Duration::from_secs(4 * HOUR));
    assert_eq!(config.unlock.idle, Duration::from_secs(1_800));
    assert_eq!(config.unlock.maximum, Duration::from_secs(48 * HOUR));
    assert!(!config.unlock.lock_on_sleep);
    assert!(!config.unlock.lock_on_screen_lock);
}

#[test]
fn parse_reads_an_unquoted_developer_as_text_when_it_is_all_digits() {
    // Arrange
    let text = "developer: 1234567890123456789\n";
    // Act
    let config = UserConfig::parse(text, "/c/config.yml").unwrap();
    // Assert
    assert_eq!(config.developer.as_deref(), Some("1234567890123456789"));
}

#[test]
fn parse_is_a_config_error_that_names_the_file_when_the_input_is_refused() {
    // Arrange
    let refused = [
        "unknownKey: 1",
        "secrets: { backend: keyring }",
        "secrets: { backend: helper }",
        "unlock: { maximum: 8d }",
        "unlock: { duration: 3d, maximum: 2d }",
        "unlock: { idle: soon }",
        "developer: abc",
        "secrets: { backend: helper, helper: ../x }",
    ];
    // Act
    let errors: Vec<_> = refused
        .iter()
        .map(|text| UserConfig::parse(text, "/c/config.yml").unwrap_err())
        .collect();
    // Assert
    assert_eq!(errors.len(), refused.len());
    for (text, error) in refused.iter().zip(&errors) {
        assert_eq!(error.exit_code(), 10, "{text}");
        assert!(
            error.to_string().starts_with("[config] /c/config.yml: "),
            "{text}: {error}"
        );
    }
}

#[test]
fn backend_round_trips_through_its_label_when_it_is_any_backend() {
    // Arrange
    let all = [
        Backend::Auto,
        Backend::Keychain,
        Backend::CredentialManager,
        Backend::SecretService,
        Backend::Vault,
        Backend::Helper,
    ];
    // Act
    let back: Vec<_> = all.iter().map(|b| Backend::from_label(b.label())).collect();
    // Assert
    let want: Vec<_> = all.iter().copied().map(Some).collect();
    assert_eq!(back, want);
    assert_eq!(Backend::from_label("keyring"), None);
}

#[test]
fn load_gives_the_defaults_when_there_is_no_file() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let dirs = dirs(dir.path().to_str().unwrap());
    // Act
    let config = UserConfig::load(&dirs).unwrap();
    // Assert
    assert_eq!(config, UserConfig::default());
}

#[test]
fn load_reads_the_file_when_the_config_directory_has_one() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("config.yml"), "developer: 42\n").unwrap();
    let dirs = dirs(dir.path().to_str().unwrap());
    // Act
    let config = UserConfig::load(&dirs).unwrap();
    // Assert
    assert_eq!(config.developer.as_deref(), Some("42"));
}

#[test]
fn parse_is_one_line_without_the_file_values_when_the_yaml_is_refused() {
    // Arrange
    let refused = [
        "unknownKey: hunter2",
        "- a\n- b",
        "developer: [hunter2",
        "a: b: hunter2",
    ];
    // Act
    let messages: Vec<_> = refused
        .iter()
        .map(|text| {
            UserConfig::parse(text, "/c/config.yml")
                .unwrap_err()
                .to_string()
        })
        .collect();
    // Assert
    for (text, message) in refused.iter().zip(&messages) {
        assert_eq!(message.lines().count(), 1, "{text}: {message}");
        assert!(message.starts_with("[config] /c/config.yml: "), "{message}");
        assert!(!message.contains("hunter2"), "{message}");
        assert!(!message.contains("<input>"), "{message}");
    }
}
