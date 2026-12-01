use std::collections::BTreeMap;

use super::*;

const APP_YML: &str = "package: com.example.app\ndefaultLanguage: en-US\ncontact:\n  email: a@example.com\n  website: https://example.com\n  phone: \"+1 555 0100\"\ncategory: TOOLS\nmanagedPublishing: true\n";

fn play_with(text: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(APP_FILE), text).unwrap();
    dir
}

#[test]
fn app_file_reads_contact_and_web_keys_when_given() {
    // Arrange
    let dir = play_with(APP_YML);
    // Act
    let file = load_app(dir.path()).unwrap().unwrap();
    // Assert
    assert_eq!(file.default_language.as_deref(), Some("en-US"));
    assert_eq!(
        file.contact.unwrap().email.as_deref(),
        Some("a@example.com")
    );
    assert_eq!(file.category.as_deref(), Some("TOOLS"));
    assert_eq!(file.managed_publishing, Some(true));
}

#[test]
fn load_app_is_none_when_there_is_no_app_yml() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    // Act
    let file = load_app(dir.path()).unwrap();
    // Assert
    assert_eq!(file, None);
}

#[test]
fn app_file_is_a_config_error_naming_play_app_yml_when_a_key_is_unknown() {
    // Arrange / Act
    let error = AppFile::parse("colour: red\n", "play/app.yml").unwrap_err();
    // Assert
    let text = error.to_string();
    assert_eq!(error.exit_code(), 10);
    assert!(text.starts_with("[config] play/app.yml:"), "{text}");
    assert_eq!(text.matches(" — ").count(), 1, "{text}");
}

#[test]
fn load_app_names_play_app_yml_when_a_key_is_unknown() {
    // Arrange
    let dir = play_with("colour: red\n");
    // Act
    let error = load_app(dir.path()).unwrap_err();
    // Assert
    assert!(error.to_string().starts_with("[config] play/app.yml:"));
}

#[test]
fn app_file_reads_back_what_it_writes_when_web_keys_are_set() {
    // Arrange
    let nested: serde_json::Value =
        serde_json::json!({"ads": {"contains": false}, "target": [13, 18]});
    let original = AppFile {
        package: Some("com.example.app".into()),
        pricing: Some(serde_json::json!(4)),
        tags: Some(vec!["a".into(), "b".into()]),
        availability: Some(Availability {
            countries: Some(vec!["US".into()]),
            rest_of_world: Some(false),
        }),
        declarations: Some(BTreeMap::from([("content".to_string(), nested)])),
        ..AppFile::default()
    };
    // Act
    let yaml = original.to_yaml().unwrap();
    let back = AppFile::parse(&yaml, "play/app.yml").unwrap();
    // Assert
    assert_eq!(back, original);
    assert!(!yaml.contains("null"), "{yaml}");
}

#[test]
fn package_conflict_names_both_packages_when_the_files_differ() {
    // Arrange
    let project = ProjectFile {
        package: Some("com.a".into()),
        ..ProjectFile::default()
    };
    let app = AppFile {
        package: Some("com.b".into()),
        ..AppFile::default()
    };
    let same = AppFile {
        package: Some("com.a".into()),
        ..AppFile::default()
    };
    // Act
    let differ = package_conflict(Some(&project), Some(&app));
    let agree = package_conflict(Some(&project), Some(&same));
    let no_app = package_conflict(Some(&project), None);
    let no_project = package_conflict(None, Some(&app));
    // Assert
    assert_eq!(differ, Some(("com.a".to_string(), "com.b".to_string())));
    assert_eq!(agree, None);
    assert_eq!(no_app, None);
    assert_eq!(no_project, None);
}

#[test]
fn load_app_is_empty_when_app_yml_is_empty() {
    // Arrange
    let dir = play_with("");
    let commented = play_with("# nothing\n");
    // Act
    let file = load_app(dir.path()).unwrap();
    let from_comment = load_app(commented.path()).unwrap();
    // Assert
    assert_eq!(file, Some(AppFile::default()));
    assert_eq!(from_comment, Some(AppFile::default()));
}
