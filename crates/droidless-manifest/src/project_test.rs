use droidless_core::Stage;

use super::*;

const SPEC_EXAMPLE: &str = r#"package: com.example.app
developer: "1234567890123456789"
type: gradle                 # gradle | react-native | tauri | cargo
version: 1.4.0               # versionName; left out, the project's own
build: next                  # versionCode: next | dated | an integer
gradle:
  module: app
  variant: release
jdk: 17
image: droidless:latest
signing:
  uploadKey: DROIDLESS_UPLOAD_KEYSTORE
  alias: upload
release:
  track: internal
  status: completed          # draft | inProgress | halted | completed
  userFraction: 0.1          # only with inProgress
testing:
  internal:
    testers: [a@example.com]
    groups: [testers@example.com]
  closed:
    - track: alpha
      groups: [alpha@example.com]
"#;

fn project_with(text: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(PROJECT_FILE), text).unwrap();
    dir
}

fn build_of(text: &str) -> droidless_core::Result<Option<BuildNumber>> {
    let dir = project_with(&format!("build: {text}\n"));
    Ok(load_project(dir.path())?.and_then(|file| file.build))
}

#[test]
fn load_project_reads_the_specs_example_when_every_key_is_given() {
    // Arrange
    let dir = project_with(SPEC_EXAMPLE);
    // Act
    let file = load_project(dir.path()).unwrap().unwrap();
    // Assert
    assert_eq!(file.package.as_deref(), Some("com.example.app"));
    assert_eq!(file.kind, Some(ProjectType::Gradle));
    assert_eq!(file.build, Some(BuildNumber::Next));
    assert_eq!(
        file.release.as_ref().unwrap().status,
        Some(ReleaseStatus::Completed)
    );
    assert_eq!(file.release.as_ref().unwrap().user_fraction, Some(0.1));
    assert_eq!(
        file.signing.unwrap().upload_key.as_deref(),
        Some("DROIDLESS_UPLOAD_KEYSTORE")
    );
    let closed = file.testing.unwrap().closed.unwrap();
    assert_eq!(closed[0].track, "alpha");
}

#[test]
fn load_project_is_none_when_there_is_no_droidless_yml() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    // Act
    let file = load_project(dir.path()).unwrap();
    // Assert
    assert_eq!(file, None);
}

#[test]
fn load_project_is_a_config_error_naming_the_file_when_a_key_is_unknown() {
    // Arrange
    let dir = project_with("packages: x\n");
    // Act
    let error = load_project(dir.path()).unwrap_err();
    // Assert
    let text = error.to_string();
    assert_eq!(error.exit_code(), 10);
    assert!(text.starts_with("[config] droidless.yml:"), "{text}");
    assert_eq!(text.matches(" — ").count(), 1, "{text}");
    assert!(!text.contains('\n'), "{text}");
}

#[test]
fn load_project_is_a_config_error_when_the_file_is_not_utf8() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(PROJECT_FILE), [0xff, 0xfe, 0x00]).unwrap();
    // Act
    let error = load_project(dir.path()).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert_eq!(
        error.to_string(),
        "[config] droidless.yml is not UTF-8 — save it as UTF-8"
    );
}

#[test]
fn build_number_reads_next_dated_and_a_code_when_each_is_given() {
    // Arrange / Act
    let next = build_of("next").unwrap();
    let dated = build_of("dated").unwrap();
    let code = build_of("42").unwrap();
    // Assert
    assert_eq!(next, Some(BuildNumber::Next));
    assert_eq!(dated, Some(BuildNumber::Dated));
    assert_eq!(code, Some(BuildNumber::Code(42)));
}

#[test]
fn build_number_is_refused_when_it_is_zero_or_a_word() {
    // Arrange / Act
    let zero = build_of("0").unwrap_err();
    let word = build_of("soon").unwrap_err();
    // Assert
    assert_eq!(zero.exit_code(), 10);
    assert_eq!(word.exit_code(), 10);
    assert!(zero.to_string().starts_with("[config] droidless.yml:"));
}

#[test]
fn build_is_code_42_when_written_as_a_quoted_string() {
    // Arrange / Act
    let code = build_of("\"42\"").unwrap();
    // Assert
    assert_eq!(code, Some(BuildNumber::Code(42)));
}

#[test]
fn build_names_the_three_forms_when_it_is_a_sequence() {
    // Arrange / Act
    let sequence = build_of("[1]").unwrap_err();
    let spaced = build_of("\"4 2\"").unwrap_err();
    let float = build_of("1.5").unwrap_err();
    // Assert
    let expected = "expected next, dated or an integer from 1 to 2100000000";
    assert!(sequence.cause().contains(expected), "{}", sequence.cause());
    assert!(
        !sequence.cause().contains("untagged"),
        "{}",
        sequence.cause()
    );
    assert!(spaced.cause().contains(expected), "{}", spaced.cause());
    assert!(float.cause().contains(expected), "{}", float.cause());
}

#[test]
fn build_is_refused_when_above_2100000000() {
    // Arrange / Act
    let above = build_of("2100000001").unwrap_err();
    let at = build_of("2100000000").unwrap();
    // Assert
    assert!(
        above.cause().contains("from 1 to 2100000000"),
        "{}",
        above.cause()
    );
    assert_eq!(at, Some(BuildNumber::Code(MAX_VERSION_CODE)));
}

#[test]
fn build_is_refused_when_0() {
    // Arrange / Act
    let zero = build_of("0").unwrap_err();
    let negative = build_of("-3").unwrap_err();
    // Assert
    assert!(
        zero.cause().contains("from 1 to 2100000000"),
        "{}",
        zero.cause()
    );
    assert!(
        negative.cause().contains("from 1 to 2100000000"),
        "{}",
        negative.cause()
    );
}

#[test]
fn load_project_is_empty_when_droidless_yml_has_only_a_comment() {
    // Arrange
    let dir = project_with("# nothing set yet\n");
    // Act
    let file = load_project(dir.path()).unwrap();
    // Assert
    assert_eq!(file, Some(ProjectFile::default()));
}
