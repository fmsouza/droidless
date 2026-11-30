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
