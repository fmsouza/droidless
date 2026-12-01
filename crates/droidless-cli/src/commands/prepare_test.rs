use std::path::Path;

use crate::home::{Home, Ran};

fn prepare(home: &Home, project: &Path, extra: &[&str]) -> Ran {
    let path = project.display().to_string();
    let mut args = vec!["prepare", "--project", &path];
    args.extend_from_slice(extra);
    home.run(&args, false)
}

#[test]
fn prepare_marks_the_stage_done_when_the_type_is_gradle() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[("droidless.yml", b"type: gradle\n")]);
    // Act
    let ran = prepare(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "Nothing to prepare for a gradle project.\n");
    let record = project.join(".droidless/build/prepare/stage.json");
    let stage: serde_json::Value = serde_json::from_slice(&std::fs::read(record).unwrap()).unwrap();
    assert_eq!(stage["stage"], "prepare");
    assert_eq!(stage["output"], serde_json::Value::Null);
}

#[test]
fn prepare_is_exit_10_when_the_type_is_react_native() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[("droidless.yml", b"type: react-native\n")]);
    // Act
    let ran = prepare(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[config] droidless.yml's type react-native is not supported yet — use type: gradle \
             and point gradle.module at the Android project"
        ),
        "{}",
        ran.messages
    );
    assert!(!project.join(".droidless").exists());
}

#[test]
fn prepare_writes_nothing_when_dry_run() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[]);
    // Act
    let ran = prepare(&home, &project, &["--dry-run", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["dryRun"], true);
    assert_eq!(ran.json()["type"], "gradle");
    assert!(!project.join(".droidless").exists());
}
