use super::*;
use crate::OsRandom;
use std::path::{Path, PathBuf};
use std::time::Duration;

const HOUR: u64 = 3_600;

fn dirs(config: &str) -> Dirs {
    Dirs {
        config: config.into(),
        data: "/d".into(),
        state: "/s".into(),
        cache: "/ca".into(),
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
fn config_reads_reports_bucket_when_set() {
    // Arrange
    let text = "reports:\n  bucket: pubsite_prod_rev_1\n";
    // Act
    let config = UserConfig::parse(text, "/c/config.yml").unwrap();
    // Assert
    assert_eq!(config.reports_bucket.as_deref(), Some("pubsite_prod_rev_1"));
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
        "reports: { folder: x }",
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
fn parse_yaml_does_not_echo_the_value_when_serde_quotes_it() {
    // Arrange
    struct Count;
    impl<'de> serde::Deserialize<'de> for Count {
        fn deserialize<D: serde::Deserializer<'de>>(
            deserializer: D,
        ) -> core::result::Result<Self, D::Error> {
            struct Visitor;
            impl serde::de::Visitor<'_> for Visitor {
                type Value = Count;
                fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    f.write_str("an integer")
                }
                fn visit_u64<E: serde::de::Error>(self, _: u64) -> core::result::Result<Count, E> {
                    Ok(Count)
                }
            }
            deserializer.deserialize_any(Visitor)
        }
    }
    let long = "x".repeat(2000);
    let text = format!("{long}\n");
    // Act
    let error = parse_yaml::<Count>(&text, "droidless.yml", "fix it")
        .map(|_| ())
        .unwrap_err();
    // Assert
    assert!(!error.cause().contains("xxxx"), "{}", error.cause());
    assert!(
        error
            .cause()
            .starts_with("droidless.yml: invalid type: string, expected an integer"),
        "{}",
        error.cause()
    );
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

fn written(dir: &tempfile::TempDir, text: &str) -> Dirs {
    std::fs::write(dir.path().join("config.yml"), text).unwrap();
    dirs(dir.path().to_str().unwrap())
}

fn config_text(dir: &tempfile::TempDir) -> String {
    std::fs::read_to_string(dir.path().join("config.yml")).unwrap()
}

#[test]
fn set_developer_keeps_every_other_line_and_comment_when_the_file_has_them() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let before = "# mine\nsecrets:\n  backend: vault  # here\n";
    let dirs = written(&dir, before);
    // Act
    UserConfig::set_developer(&dirs, "123", &OsRandom).unwrap();
    // Assert
    assert_eq!(config_text(&dir), format!("{before}developer: \"123\"\n"));
}

#[test]
fn set_developer_adds_a_newline_first_when_the_file_does_not_end_with_one() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let dirs = written(&dir, "unlock: {}");
    // Act
    UserConfig::set_developer(&dirs, "123", &OsRandom).unwrap();
    // Assert
    assert_eq!(config_text(&dir), "unlock: {}\ndeveloper: \"123\"\n");
}

#[test]
fn set_developer_replaces_the_one_line_when_it_exists() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let dirs = written(&dir, "developer: \"1\" # old\nunlock: {}\n");
    // Act
    UserConfig::set_developer(&dirs, "123", &OsRandom).unwrap();
    // Assert
    assert_eq!(config_text(&dir), "developer: \"123\" # old\nunlock: {}\n");
}

#[test]
fn set_developer_replaces_an_unquoted_value_when_the_line_has_no_comment() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let dirs = written(&dir, "unlock: {}\r\ndeveloper: 1\r\n");
    // Act
    UserConfig::set_developer(&dirs, "123", &OsRandom).unwrap();
    // Assert
    assert_eq!(config_text(&dir), "unlock: {}\r\ndeveloper: \"123\"\r\n");
}

#[test]
fn set_developer_creates_the_file_when_there_is_none() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let dirs = dirs(dir.path().join("new").to_str().unwrap());
    // Act
    UserConfig::set_developer(&dirs, "123", &OsRandom).unwrap();
    // Assert
    let text = std::fs::read_to_string(dir.path().join("new/config.yml")).unwrap();
    assert_eq!(text, "developer: \"123\"\n");
}

#[test]
fn set_developer_writes_nothing_and_names_the_line_when_the_file_cannot_take_it() {
    // Arrange
    let cannot = [
        "{developer: \"1\"}",
        "developer: \"1\"\ndeveloper: \"2\"\n",
        "unlock: {}\n  developer: \"1\"\n",
    ];
    let dirs_and_texts: Vec<_> = cannot
        .iter()
        .map(|before| {
            let dir = tempfile::tempdir().unwrap();
            let dirs = written(&dir, before);
            (dir, dirs)
        })
        .collect();
    // Act
    let errors: Vec<_> = dirs_and_texts
        .iter()
        .map(|(_, dirs)| UserConfig::set_developer(dirs, "123", &OsRandom).unwrap_err())
        .collect();
    // Assert
    for ((before, (dir, _)), error) in cannot.iter().zip(&dirs_and_texts).zip(&errors) {
        assert_eq!(error.stage(), Stage::Config, "{before}");
        assert_eq!(&config_text(dir), before);
        assert!(error.to_string().contains("developer: \"123\""), "{error}");
        let shown = dir.path().join("config.yml").display().to_string();
        assert!(
            error.to_string().starts_with(&format!("[config] {shown}")),
            "{error}"
        );
    }
}

#[test]
fn parse_reads_sdk_and_jdk_paths_when_set() {
    // Arrange
    let text = "sdk:\n  path: /opt/sdk\njdk:\n  path: /opt/jdk\n";
    // Act
    let config = UserConfig::parse(text, "/c/config.yml").unwrap();
    // Assert
    assert_eq!(config.sdk_path, Some(PathBuf::from("/opt/sdk")));
    assert_eq!(config.jdk_path, Some(PathBuf::from("/opt/jdk")));
}

#[test]
fn parse_is_a_config_error_when_sdk_path_is_relative() {
    // Arrange
    let text = "sdk:\n  path: sdk\n";
    // Act
    let error = UserConfig::parse(text, "/c/config.yml").unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(
        error.to_string(),
        "[config] sdk.path in /c/config.yml is not an absolute path — write an absolute path, \
         or run droidless setup --sdk <path>"
    );
}

#[test]
fn parse_is_a_config_error_when_jdk_path_is_relative() {
    // Arrange
    let text = "jdk: { path: ../jdk }";
    // Act
    let error = UserConfig::parse(text, "/c/config.yml").unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[config] jdk.path in /c/config.yml is not an absolute path — write an absolute path, \
         or run droidless setup --jdk <path>"
    );
}

#[test]
fn set_sdk_path_keeps_the_other_keys_when_written() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let before = "# mine\ndeveloper: \"1\"\nunlock:\n  idle: 1h\n";
    let dirs = written(&dir, before);
    // Act
    UserConfig::set_sdk_path(&dirs, Path::new("/opt/sdk"), &OsRandom).unwrap();
    // Assert
    assert_eq!(
        config_text(&dir),
        format!("{before}sdk:\n  path: \"/opt/sdk\"\n")
    );
    let config = UserConfig::load(&dirs).unwrap();
    assert_eq!(config.sdk_path, Some(PathBuf::from("/opt/sdk")));
    assert_eq!(config.developer.as_deref(), Some("1"));
}

#[test]
fn set_jdk_path_replaces_the_path_line_when_the_block_has_one() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let dirs = written(&dir, "jdk:\n  path: /old\nsdk:\n  path: /s\n");
    // Act
    UserConfig::set_jdk_path(&dirs, Path::new("/new"), &OsRandom).unwrap();
    // Assert
    assert_eq!(
        config_text(&dir),
        "jdk:\n  path: \"/new\"\nsdk:\n  path: /s\n"
    );
}

#[test]
fn set_sdk_path_adds_a_path_line_when_the_block_has_none() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let dirs = written(&dir, "sdk:\nunlock: {}\n");
    // Act
    UserConfig::set_sdk_path(&dirs, Path::new("/opt/sdk"), &OsRandom).unwrap();
    // Assert
    assert_eq!(
        config_text(&dir),
        "sdk:\n  path: \"/opt/sdk\"\nunlock: {}\n"
    );
}

#[test]
fn set_sdk_path_creates_the_file_when_there_is_none() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let dirs = dirs(dir.path().join("new").to_str().unwrap());
    // Act
    UserConfig::set_sdk_path(&dirs, Path::new("/opt/sdk"), &OsRandom).unwrap();
    // Assert
    let text = std::fs::read_to_string(dir.path().join("new/config.yml")).unwrap();
    assert_eq!(text, "sdk:\n  path: \"/opt/sdk\"\n");
}

#[test]
fn set_sdk_path_is_a_config_error_and_writes_nothing_when_the_section_is_inline() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let before = "sdk: { path: /a }\n";
    let dirs = written(&dir, before);
    // Act
    let error = UserConfig::set_sdk_path(&dirs, Path::new("/opt/sdk"), &OsRandom).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(config_text(&dir), before);
}

#[test]
fn set_sdk_path_is_a_config_error_when_the_path_is_relative() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let dirs = written(&dir, "");
    // Act
    let error = UserConfig::set_sdk_path(&dirs, Path::new("sdk"), &OsRandom).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(config_text(&dir), "");
}

#[test]
fn parse_reads_a_windows_style_path_when_the_host_is_any() {
    // Arrange
    let text = "sdk:\n  path: 'C:\\Android\\Sdk'\njdk:\n  path: /opt/jdk\n";
    // Act
    let config = UserConfig::parse(text, "/c/config.yml").unwrap();
    // Assert
    assert_eq!(config.sdk_path, Some(PathBuf::from("C:\\Android\\Sdk")));
    assert_eq!(config.jdk_path, Some(PathBuf::from("/opt/jdk")));
}

#[test]
fn parse_is_a_config_error_when_a_drive_path_has_no_separator() {
    // Arrange
    let text = "sdk:\n  path: 'C:Android'\n";
    // Act
    let error = UserConfig::parse(text, "/c/config.yml").unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
}

#[test]
fn set_sdk_path_writes_a_windows_style_path_escaped_when_it_is_absolute() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let dirs = written(&dir, "");
    // Act
    UserConfig::set_sdk_path(&dirs, Path::new("C:\\Android\\Sdk"), &OsRandom).unwrap();
    // Assert
    assert_eq!(
        config_text(&dir),
        "sdk:\n  path: \"C:\\\\Android\\\\Sdk\"\n"
    );
}

#[test]
fn parse_yaml_value_keeps_no_as_text_when_the_value_is_untyped() {
    // Arrange
    let text = "region: NO\nanswer: yes\nswitch: on\nflag: true\n";
    // Act
    let value = parse_yaml_value(text, "/c/f.yml").unwrap();
    // Assert
    assert_eq!(value["region"], serde_json::json!("NO"));
    assert_eq!(value["answer"], serde_json::json!("yes"));
    assert_eq!(value["switch"], serde_json::json!("on"));
    assert_eq!(value["flag"], serde_json::json!(true));
}

#[test]
fn parse_yaml_value_names_the_file_when_the_yaml_is_broken() {
    // Arrange
    let text = "a: [1, 2\n";
    // Act
    let error = parse_yaml_value(text, "/c/f.yml").unwrap_err();
    // Assert
    assert!(error.to_string().starts_with("[config] /c/f.yml: "));
}

#[test]
fn unquoted_reason_drops_the_value_when_serde_quotes_it() {
    // Arrange
    let reason = "invalid type: string \"yes\", expected a boolean";
    // Act
    let unquoted = unquoted_reason(reason);
    // Assert
    assert_eq!(unquoted, "invalid type: string, expected a boolean");
}
