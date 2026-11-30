use assert_cmd::Command;

#[test]
fn version_is_printed_on_stdout_when_asked() {
    // Arrange
    let mut droidless = Command::new(assert_cmd::cargo::cargo_bin!("droidless"));
    // Act
    let output = droidless.arg("--version").output().unwrap();
    // Assert
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "droidless 0.0.0\n"
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn exit_is_64_and_stdout_is_empty_when_an_option_is_unknown_under_json() {
    // Arrange
    let mut droidless = Command::new(assert_cmd::cargo::cargo_bin!("droidless"));
    // Act
    let output = droidless
        .args(["--json", "--no-such-option"])
        .output()
        .unwrap();
    // Assert
    assert_eq!(output.status.code(), Some(64));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.starts_with("[usage] "));
    assert!(stderr.trim_end().ends_with("— run droidless --help"));
}

#[test]
fn exit_is_64_when_no_command_is_given() {
    // Arrange
    let mut droidless = Command::new(assert_cmd::cargo::cargo_bin!("droidless"));
    // Act
    let output = droidless.output().unwrap();
    // Assert
    assert_eq!(output.status.code(), Some(64));
    assert!(output.stdout.is_empty());
}

#[test]
fn exit_is_64_and_stdout_is_empty_when_json_is_given_without_a_command() {
    // Arrange
    let mut droidless = Command::new(assert_cmd::cargo::cargo_bin!("droidless"));
    // Act
    let output = droidless.arg("--json").output().unwrap();
    // Assert
    assert_eq!(output.status.code(), Some(64));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.starts_with("[usage] "));
    assert!(stderr.trim_end().ends_with("— run droidless --help"));
}

#[test]
fn exit_is_10_when_the_no_input_variable_is_not_a_boolean() {
    // Arrange
    let mut droidless = Command::new(assert_cmd::cargo::cargo_bin!("droidless"));
    // Act
    let output = droidless
        .env("DROIDLESS_NO_INPUT", "maybe")
        .args(["--json", "lock"])
        .output()
        .unwrap();
    // Assert
    assert_eq!(output.status.code(), Some(10));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.starts_with("[config] "));
    assert!(stderr.contains("DROIDLESS_NO_INPUT"));
    assert!(stderr.contains("maybe"));
}

#[test]
fn help_names_the_secrets_commands_when_asked() {
    // Arrange
    let mut droidless = Command::new(assert_cmd::cargo::cargo_bin!("droidless"));
    // Act
    let output = droidless.args(["secrets", "--help"]).output().unwrap();
    // Assert
    assert_eq!(output.status.code(), Some(0));
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("migrate")
    );
}
