use super::*;
use crate::Stage;

#[test]
fn child_env_drops_droidless_and_google_secrets_when_the_parent_has_them() {
    // Arrange
    let parent = Env::from_pairs([
        ("PATH", "/bin"),
        ("DROIDLESS_UPLOAD_KEYSTORE_PASSWORD", "x"),
        ("GOOGLE_APPLICATION_CREDENTIALS", "/k.json"),
        ("JAVA_HOME", "/jdk"),
    ]);
    let command = Command::new("gradle").env("ANDROID_HOME", "/sdk");
    // Act
    let mut env = child_env(&parent, &command);
    env.sort();
    // Assert
    assert_eq!(
        env,
        [
            ("ANDROID_HOME", "/sdk"),
            ("DROIDLESS_NO_SECRET_STORE", "1"),
            ("JAVA_HOME", "/jdk"),
            ("PATH", "/bin")
        ]
        .map(|(k, v)| (k.to_string(), v.to_string()))
    );
}

#[test]
fn child_env_keeps_a_droidless_variable_when_the_command_sets_it() {
    // Arrange
    let parent = Env::from_pairs([("DROIDLESS_X", "parent")]);
    let command = Command::new("tool").env("DROIDLESS_X", "command");
    // Act
    let env = child_env(&parent, &command);
    // Assert
    assert!(env.contains(&("DROIDLESS_X".to_string(), "command".to_string())));
}

#[test]
fn run_is_a_run_error_when_the_program_does_not_exist() {
    // Arrange
    let runner = SystemProcessRunner::new(Env::from_pairs([("PATH", "")]));
    // Act
    let error = runner
        .run(&Command::new("droidless-no-such-program"))
        .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    assert!(error.to_string().contains("droidless-no-such-program"));
}

#[test]
fn debug_hides_env_values_and_stdin_when_command_holds_a_secret() {
    // Arrange
    let command = Command {
        cwd: Some(PathBuf::from("/work")),
        stdin: Some(b"s3cr3t-value".to_vec()),
        ..Command::new("gradle")
            .arg("bundleRelease")
            .env("STORE_PASSWORD", "s3cr3t-value")
    };
    // Act
    let shown = format!("{command:?}");
    // Assert
    assert!(!shown.contains("s3cr3t-value"), "{shown}");
    for part in [
        "gradle",
        "bundleRelease",
        "STORE_PASSWORD",
        "/work",
        "Some(<12 bytes>)",
    ] {
        assert!(shown.contains(part), "{part} missing from {shown}");
    }
}

#[test]
fn debug_hides_streams_when_output_holds_a_secret() {
    // Arrange
    let output = Output {
        status: 3,
        stdout: b"s3cr3t-value".to_vec(),
        stderr: b"s3cr3t-value!".to_vec(),
    };
    // Act
    let shown = format!("{output:?}");
    // Assert
    assert!(!shown.contains("s3cr3t-value"), "{shown}");
    for part in ["status: 3", "<12 bytes>", "<13 bytes>"] {
        assert!(shown.contains(part), "{part} missing from {shown}");
    }
}

#[test]
fn debug_hides_values_when_system_process_runner_holds_a_secret() {
    // Arrange
    let runner = SystemProcessRunner::new(Env::from_pairs([("API_TOKEN", "s3cr3t-value")]));
    // Act
    let shown = format!("{runner:?}");
    // Assert
    assert!(!shown.contains("s3cr3t-value"), "{shown}");
    assert!(shown.contains("API_TOKEN"), "{shown}");
}
