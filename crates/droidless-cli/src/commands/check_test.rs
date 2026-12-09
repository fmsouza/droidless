use std::path::{Path, PathBuf};

use droidless_build::{BuildDir, FileRecord, StageName, StageRecord};
use droidless_testkit::{BundleFixture, ManifestFixture, fake_certificate, sha256_hex};
use serde_json::Value;

use crate::home::{Home, Ran, hint};

const YML: &[u8] = b"package: com.example.app\n";

fn bundle(manifest: &ManifestFixture, signed: bool) -> Vec<u8> {
    let mut fixture = BundleFixture::new().manifest("base", manifest);
    if signed {
        fixture = fixture.signed(&fake_certificate(b"upload key"));
    }
    fixture.bytes()
}

/// The build stage of `project`, finished with `bytes` as its bundle.
fn built(project: &Path, bytes: &[u8]) {
    let dir = BuildDir::new(project);
    let partial = dir.begin(StageName::Build).unwrap();
    let path = partial.path().join("app.aab");
    std::fs::write(&path, bytes).unwrap();
    let output = FileRecord::of("app.aab", &path).unwrap();
    partial
        .finish(&StageRecord {
            stage: StageName::Build,
            droidless: "0.0.0".to_owned(),
            started_at: "2026-12-01T10:00:00Z".to_owned(),
            finished_at: "2026-12-01T10:00:01Z".to_owned(),
            input: None,
            output: Some(output),
        })
        .unwrap();
}

fn check(home: &Home, project: &Path, extra: &[&str]) -> Ran {
    let path = project.display().to_string();
    let mut args = vec!["check", "--project", &path];
    args.extend_from_slice(extra);
    home.run(&args, false)
}

fn checked(project: &Path) -> PathBuf {
    project.join(".droidless/build/check")
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn check_is_exit_13_when_the_built_bundle_is_signed() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[("droidless.yml", YML)]);
    built(&project, &bundle(&ManifestFixture::default(), true));
    // Act
    let ran = check(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 13, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "is signed already — droidless signs it in the sign stage; build it with droidless \
             build"
        ),
        "{}",
        ran.messages
    );
    assert!(!checked(&project).exists());
}

#[test]
fn check_copies_the_bundle_and_records_warnings_when_the_target_is_below_the_floor() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[("droidless.yml", YML)]);
    let manifest = ManifestFixture {
        target_sdk: 34,
        ..ManifestFixture::default()
    };
    let bytes = bundle(&manifest, false);
    built(&project, &bytes);
    // Act
    let ran = check(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        "Checked com.example.app 1.2.3 (42): ready to sign.\n"
    );
    assert!(
        ran.messages
            .contains("warning: the bundle targets API 34; Play requires 36"),
        "{}",
        ran.messages
    );
    let done = checked(&project);
    assert_eq!(std::fs::read(done.join("app.aab")).unwrap(), bytes);
    let record = read_json(&done.join("check.json"));
    let warnings = record["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 1);
    assert!(
        warnings[0]
            .as_str()
            .unwrap()
            .starts_with("warning: the bundle targets API 34")
    );
    assert_eq!(record["bundle"]["manifest"]["versionCode"]["value"], 42);
    assert_eq!(record["bundle"]["sha256"], sha256_hex(&bytes));
    let stage = read_json(&done.join("stage.json"));
    assert_eq!(stage["stage"], "check");
    assert_eq!(stage["output"]["sha256"], sha256_hex(&bytes));
    assert_eq!(stage["input"]["sha256"], sha256_hex(&bytes));
}

#[test]
fn check_is_exit_13_and_keeps_nothing_when_strict_and_the_target_is_below_the_floor() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[("droidless.yml", YML)]);
    let manifest = ManifestFixture {
        target_sdk: 34,
        ..ManifestFixture::default()
    };
    built(&project, &bundle(&manifest, false));
    // Act
    let ran = check(&home, &project, &["--strict"]);
    // Assert
    assert_eq!(ran.code, 13, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[check] the bundle targets API 34; Play requires 36"),
        "{}",
        ran.messages
    );
    assert!(!checked(&project).exists());
}

#[test]
fn check_is_exit_13_when_checks_strict_is_set_in_droidless_yml() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[(
        "droidless.yml",
        b"package: com.example.app\nchecks:\n  strict: true\n",
    )]);
    let manifest = ManifestFixture {
        target_sdk: 34,
        ..ManifestFixture::default()
    };
    built(&project, &bundle(&manifest, false));
    // Act
    let ran = check(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 13, "{}", ran.messages);
    assert!(!checked(&project).exists());
}

#[test]
fn check_takes_the_given_bundle_when_bundle_is_passed() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[("droidless.yml", YML)]);
    let bytes = bundle(&ManifestFixture::default(), false);
    let file = home.dir.path().join("elsewhere.aab");
    std::fs::write(&file, &bytes).unwrap();
    // Act
    let ran = check(
        &home,
        &project,
        &["--bundle", &file.display().to_string(), "--json"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let done = checked(&project);
    assert_eq!(std::fs::read(done.join("app.aab")).unwrap(), bytes);
    let stage = read_json(&done.join("stage.json"));
    assert_eq!(stage["input"]["file"], file.display().to_string());
    let json = ran.json();
    assert_eq!(json["packageName"], "com.example.app");
    assert_eq!(json["versionCode"], 42);
    assert_eq!(json["warnings"], serde_json::json!([]));
    assert_eq!(json["bundle"], ".droidless/build/check/app.aab");
}

#[test]
fn check_is_exit_13_naming_droidless_build_when_there_is_no_built_bundle() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[("droidless.yml", YML)]);
    // Act
    let ran = check(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 13, "{}", ran.messages);
    assert!(
        ran.messages
            .contains(&format!(
            "[check] droidless build has not finished — run droidless run --project {} --from build",
            hint(&project)
        )),
        "{}",
        ran.messages
    );
    assert!(!checked(&project).exists());
}

#[test]
fn check_is_exit_64_when_the_bundle_is_of_another_app() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[("droidless.yml", b"package: com.other.app\n")]);
    built(&project, &bundle(&ManifestFixture::default(), false));
    // Act
    let ran = check(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("is a bundle of com.example.app, not com.other.app"),
        "{}",
        ran.messages
    );
    assert!(!checked(&project).exists());
}

#[test]
fn check_reads_the_staged_work_copy_when_config_is_given() {
    // Arrange
    let home = Home::new(&[]);
    home.project(&[]);
    let overlay = home.overlay(
        "shop",
        "type: gradle\npackage: com.example.app\nsource: ../project\ndir: mobile\n",
        &[],
    );
    let work = home.work_copy("shop").join("mobile");
    std::fs::create_dir_all(&work).unwrap();
    let bytes = bundle(&ManifestFixture::default(), false);
    built(&work, &bytes);
    // Act
    let ran = home.run(
        &["check", "--config", &overlay.display().to_string()],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        std::fs::read(checked(&work).join("app.aab")).unwrap(),
        bytes
    );
}
