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
fn load_project_reads_checks_strict_when_it_is_given() {
    // Arrange
    let dir = project_with("checks:\n  strict: true\n");
    // Act
    let file = load_project(dir.path()).unwrap().unwrap();
    // Assert
    assert_eq!(file.checks.unwrap().strict, Some(true));
}

#[test]
fn load_project_is_a_config_error_when_a_checks_key_is_unknown() {
    // Arrange
    let dir = project_with("checks:\n  loose: true\n");
    // Act
    let error = load_project(dir.path()).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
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

fn refusal_of(text: &str) -> droidless_core::Error {
    let dir = project_with(text);
    load_project(dir.path()).unwrap_err()
}

#[test]
fn load_project_reads_env_prepare_and_cargo_when_the_file_has_them() {
    // Arrange
    let dir = project_with(
        "type: cargo\n\
         env:\n  RUST_LOG: info\n  FEATURE_X: \"1\"\n\
         prepare:\n  run: [\"npm run icons\", \"make assets\"]\n\
         cargo:\n  package: hello\n  abis: [arm64-v8a, x86_64]\n  minSdk: 26\n  label: Hello\n  \
         permissions: [android.permission.INTERNET]\n  res: res\n",
    );
    // Act
    let file = load_project(dir.path()).unwrap().unwrap();
    // Assert
    let env = file.env.unwrap();
    assert_eq!(env.get("RUST_LOG").map(String::as_str), Some("info"));
    assert_eq!(env.get("FEATURE_X").map(String::as_str), Some("1"));
    assert_eq!(file.prepare.unwrap().run, ["npm run icons", "make assets"]);
    let cargo = file.cargo.unwrap();
    assert_eq!(cargo.package.as_deref(), Some("hello"));
    assert_eq!(
        cargo.abis.unwrap(),
        [String::from("arm64-v8a"), String::from("x86_64")]
    );
    assert_eq!(cargo.min_sdk, Some(26));
    assert_eq!(cargo.label.as_deref(), Some("Hello"));
    assert_eq!(
        cargo.permissions.unwrap(),
        [String::from("android.permission.INTERNET")]
    );
    assert_eq!(cargo.res.as_deref(), Some("res"));
}

#[test]
fn load_project_reads_gradle_dir_when_it_is_relative() {
    // Arrange
    let dir = project_with("gradle:\n  dir: android\n");
    // Act
    let file = load_project(dir.path()).unwrap().unwrap();
    // Assert
    assert_eq!(file.gradle.unwrap().dir.as_deref(), Some("android"));
}

#[test]
fn load_project_is_exit_10_when_droidless_yml_names_source() {
    // Arrange / Act
    let source = refusal_of("source: ../app\n");
    let dir = refusal_of("dir: app\n");
    // Assert
    let expected = "[config] source and dir belong to an overlay — remove them from droidless.yml, \
                    or pass the file with --config";
    assert_eq!(source.exit_code(), 10);
    assert_eq!(source.to_string(), expected);
    assert_eq!(dir.to_string(), expected);
}

#[test]
fn load_project_is_exit_10_naming_the_variable_when_env_holds_a_secret_name() {
    // Arrange / Act
    let error = refusal_of("env:\n  GITHUB_TOKEN: abc123\n");
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(
        error.to_string(),
        "[config] env in droidless.yml names GITHUB_TOKEN, which looks like a secret; droidless \
         gives a build no secret — remove it"
    );
    assert!(!error.to_string().contains("abc123"));
}

#[test]
fn load_project_is_exit_10_when_env_names_android_home() {
    // Arrange / Act
    let home = refusal_of("env:\n  ANDROID_HOME: /opt/sdk\n");
    let ours = refusal_of("env:\n  DROIDLESS_HOME: /x\n");
    let lower = refusal_of("env:\n  Path: /bin\n");
    let invalid = refusal_of("env:\n  1ST: x\n");
    // Assert
    assert_eq!(home.exit_code(), 10);
    assert_eq!(
        home.to_string(),
        "[config] env in droidless.yml names ANDROID_HOME, which droidless sets itself — remove it"
    );
    assert!(ours.to_string().contains("DROIDLESS_HOME"), "{ours}");
    assert!(
        lower.to_string().contains("which droidless sets"),
        "{lower}"
    );
    assert_eq!(invalid.exit_code(), 10);
    assert!(
        invalid.to_string().contains("which is not a variable name"),
        "{invalid}"
    );
    assert!(!home.to_string().contains("/opt/sdk"));
}

#[test]
fn load_project_is_exit_10_when_gradle_dir_climbs_out_with_dotdot() {
    // Arrange / Act
    let error = refusal_of("gradle:\n  dir: android/../../elsewhere\n");
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(
        error.to_string(),
        "[config] gradle.dir in droidless.yml must be a relative path inside the project — fix \
         gradle.dir"
    );
}

#[test]
fn load_project_is_exit_10_when_a_cargo_project_has_a_gradle_section() {
    // Arrange / Act
    let error = refusal_of("type: cargo\ngradle:\n  module: app\n");
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(
        error.to_string(),
        "[config] gradle in droidless.yml does not apply to a cargo project — remove it"
    );
}

#[test]
fn load_project_is_exit_10_when_cargo_abis_names_mips() {
    // Arrange / Act
    let error = refusal_of("type: cargo\ncargo:\n  abis: [arm64-v8a, mips]\n");
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(
        error.to_string(),
        "[config] cargo.abis in droidless.yml names mips, which droidless does not build — use \
         arm64-v8a, armeabi-v7a, x86_64 or x86"
    );
}

#[test]
fn load_project_is_exit_10_when_cargo_res_is_outside_the_project() {
    // Arrange / Act
    let climbs = refusal_of("type: cargo\ncargo:\n  res: ../icons\n");
    let rooted = refusal_of("type: cargo\ncargo:\n  res: /etc\n");
    let inside = project_with("type: cargo\ncargo:\n  res: assets/res\n");
    // Assert
    for error in [climbs, rooted] {
        assert_eq!(error.exit_code(), 10);
        assert_eq!(
            error.to_string(),
            "[config] cargo.res in droidless.yml must be a relative path inside the project — \
             fix cargo.res"
        );
    }
    assert!(load_project(inside.path()).is_ok());
}

#[test]
fn load_project_is_exit_10_when_cargo_min_sdk_is_below_21() {
    // Arrange / Act
    let low = refusal_of("type: cargo\ncargo:\n  minSdk: 19\n");
    let floor = project_with("type: cargo\ncargo:\n  minSdk: 21\n");
    // Assert
    assert_eq!(low.exit_code(), 10);
    assert_eq!(
        low.to_string(),
        "[config] cargo.minSdk in droidless.yml is 19; the NDK builds for 21 or later — raise it"
    );
    assert!(load_project(floor.path()).is_ok());
}

#[test]
fn relative_dir_is_the_path_when_it_stays_inside() {
    // Arrange / Act
    let nested = relative_dir("android/app", "gradle.dir", PROJECT_FILE).unwrap();
    let here = relative_dir(".", "dir", "x.yml").unwrap();
    // Assert
    assert_eq!(nested, Path::new("android").join("app"));
    assert_eq!(here, PathBuf::from("."));
}

#[test]
fn relative_dir_is_exit_10_when_the_path_is_rooted_or_empty() {
    // Arrange
    let rooted = if cfg!(windows) { r"C:\x" } else { "/x" };
    // Act
    let errors = [rooted, "", "../x"].map(|value| relative_dir(value, "dir", "o.yml").unwrap_err());
    // Assert
    for error in errors {
        assert_eq!(error.exit_code(), 10);
        assert_eq!(
            error.to_string(),
            "[config] dir in o.yml must be a relative path inside the project — fix dir"
        );
    }
}
