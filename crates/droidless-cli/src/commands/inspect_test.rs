use std::path::{Path, PathBuf};

use droidless_build::{BuildDir, FileRecord, StageName, StageRecord};
use droidless_core::Os;
use droidless_secrets::system_adapter;
use droidless_testkit::{
    ApkFixture, BundleFixture, ManifestFixture, fake_certificate, fake_jdk, fake_sdk,
};

use crate::home::{Home, Ran};

const YML: &[u8] = b"package: com.example.app\n";

fn manifest() -> ManifestFixture {
    ManifestFixture {
        package: "com.example.app".to_owned(),
        version_code: 7,
        version_name: "1.2.3".to_owned(),
        ..ManifestFixture::default()
    }
}

fn inspect(home: &Home, args: &[&str]) -> Ran {
    let mut all = vec!["inspect", "--json"];
    all.extend_from_slice(args);
    home.run(&all, false)
}

/// The check stage of `project`, finished.
fn checked(project: &Path) {
    let partial = BuildDir::new(project).begin(StageName::Check).unwrap();
    let path = partial.path().join("app.aab");
    std::fs::write(&path, b"bundle").unwrap();
    let output = FileRecord::of("app.aab", &path).unwrap();
    partial
        .finish(&StageRecord {
            stage: StageName::Check,
            droidless: "0.0.0".to_owned(),
            started_at: "2026-12-01T10:00:00Z".to_owned(),
            finished_at: "2026-12-01T10:00:01Z".to_owned(),
            input: None,
            output: Some(output),
        })
        .unwrap();
}

#[test]
fn inspect_prints_bundle_info_when_given_an_aab() {
    // Arrange
    let home = Home::new(&[]);
    let file = home.dir.path().join("app.aab");
    BundleFixture::new()
        .manifest("base", &manifest())
        .signed(&fake_certificate(b"upload key"))
        .write(&file)
        .unwrap();
    // Act
    let ran = inspect(&home, &[&file.display().to_string()]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["kind"], "bundle");
    assert_eq!(json["manifest"]["package"], "com.example.app");
    assert_eq!(json["manifest"]["versionCode"]["value"], 7);
    assert!(json["signer"]["certificateSha256"].is_string());
    assert!(ran.out.contains("com.example.app"), "{}", ran.out);
}

#[test]
fn inspect_prints_apk_info_when_given_an_apk() {
    // Arrange
    let home = Home::new(&[]);
    let file = home.dir.path().join("app.apk");
    ApkFixture::new()
        .manifest(manifest())
        .v2_signed(&fake_certificate(b"apk key"))
        .write(&file)
        .unwrap();
    // Act
    let ran = inspect(&home, &[&file.display().to_string()]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["kind"], "apk");
    assert_eq!(json["manifest"]["package"], "com.example.app");
    assert_eq!(json["schemes"], serde_json::json!([2]));
}

#[test]
fn inspect_is_exit_13_naming_the_file_when_it_is_neither_an_aab_nor_an_apk() {
    // Arrange
    let home = Home::new(&[]);
    let file = home.file("notes.txt", "not a zip");
    // Act
    let ran = inspect(&home, &[&file.display().to_string()]);
    // Assert
    assert_eq!(ran.code, 13, "{}", ran.messages);
}

#[test]
fn inspect_reports_sdk_jdk_and_stages_when_given_no_file() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    home.system_with(&[
        "DROIDLESS_UPLOAD_KEYSTORE",
        "DROIDLESS_UPLOAD_KEYSTORE_PASSWORD",
    ]);
    let (sdk, jdk) = (home.sdk_dir(), home.dir.path().join("jdk"));
    fake_sdk(&sdk, &["platforms;android-36"]).unwrap();
    fake_jdk(&jdk, "17.0.9").unwrap();
    let home = home
        .with_env("ANDROID_HOME", &sdk.display().to_string())
        .with_env("JAVA_HOME", &jdk.display().to_string());
    let project = home.project(&[(
        "droidless.yml",
        b"package: com.example.app\ngradle:\n  module: app\n  variant: release\nbuild: dated\n",
    )]);
    checked(&project);
    // Act
    let ran = inspect(&home, &["--project", &project.display().to_string()]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["kind"], "project");
    assert_eq!(json["sdk"]["path"], sdk.display().to_string());
    assert_eq!(json["jdk"]["major"], 17);
    assert_eq!(json["type"], "gradle");
    assert_eq!(json["module"], "app");
    assert_eq!(json["variant"], "release");
    assert_eq!(json["task"], ":app:bundleRelease");
    assert_eq!(json["versionScheme"], "dated");
    assert_eq!(json["uploadKey"]["found"], true);
    assert_eq!(json["uploadKey"]["entry"], "DROIDLESS_UPLOAD_KEYSTORE");
    assert_eq!(json["stages"], serde_json::json!(["check"]));
    assert_eq!(home.system.gets(), 0);
}

#[test]
fn inspect_finds_the_key_without_asking_when_it_is_in_a_locked_vault() {
    // Arrange
    let home = Home::new(&[crate::home::PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&[
        "DROIDLESS_UPLOAD_KEYSTORE",
        "DROIDLESS_UPLOAD_KEYSTORE_PASSWORD",
    ]);
    let project = home.project(&[("droidless.yml", YML)]);
    // Act
    let ran = home.run(
        &[
            "inspect",
            "--json",
            "--project",
            &project.display().to_string(),
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.asker.asked().is_empty());
    assert_eq!(ran.json()["uploadKey"]["found"], true);
}

#[test]
fn inspect_reports_what_is_missing_when_there_is_no_sdk_jdk_or_key() {
    // Arrange
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    let project = home.project(&[("droidless.yml", YML)]);
    // Act
    let ran = inspect(&home, &["--project", &project.display().to_string()]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert!(json["sdk"].is_null());
    assert!(json["sdkProblem"].is_string());
    assert!(json["jdk"].is_null());
    assert_eq!(json["uploadKey"]["found"], false);
    assert_eq!(json["versionScheme"], "next");
    assert_eq!(json["stages"], serde_json::json!([]));
}

#[test]
fn inspect_is_exit_64_naming_the_fix_when_there_is_no_file_and_no_project() {
    // Arrange
    let home = Home::new(&[]);
    let empty: PathBuf = home.dir.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    // Act
    let ran = inspect(&home, &["--project", &empty.display().to_string()]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains("droidless inspect <file>"),
        "{}",
        ran.messages
    );
}

#[test]
fn to_json_is_a_run_error_with_one_fix_when_the_value_cannot_be_shown() {
    // Arrange: JSON object keys must be strings.
    let value = std::collections::BTreeMap::from([((1u8, 2u8), 3u8)]);
    // Act
    let error = super::to_json(&value).unwrap_err();
    // Assert
    let shown = error.to_string();
    assert!(shown.starts_with("[run] cannot show it: "), "{shown}");
    assert_eq!(shown.matches(" — ").count(), 1, "{shown}");
}

#[test]
fn inspect_lists_env_names_without_values_when_the_overlay_has_env() {
    // Arrange
    let home = Home::new(&[]).with_tools();
    home.project(&[]);
    let overlay = home.overlay(
        "shop",
        "type: gradle\npackage: com.example.app\nsource: ../project\nenv:\n  API_URL: https://hidden.example\n  FLAVOR: free\n",
        &[],
    );
    let file = overlay.display().to_string();
    // Act
    let ran = inspect(&home, &["--config", &file]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["type"], "gradle");
    assert_eq!(json["env"], serde_json::json!(["API_URL", "FLAVOR"]));
    assert_eq!(json["overlay"]["file"], file);
    assert_eq!(
        json["overlay"]["source"],
        home.dir
            .path()
            .join("overlays")
            .join("../project")
            .display()
            .to_string()
    );
    assert_eq!(
        json["overlay"]["workCopy"],
        home.work_copy("shop").display().to_string()
    );
    assert!(!ran.out.contains("hidden.example"), "{}", ran.out);
    assert!(!ran.messages.contains("hidden.example"), "{}", ran.messages);
}

#[test]
fn inspect_reports_the_gradle_dir_when_the_type_is_tauri() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[("droidless.yml", b"type: tauri\npackage: com.example.app\n")]);
    // Act
    let ran = inspect(&home, &["--project", &project.display().to_string()]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["type"], "tauri");
    assert_eq!(
        json["gradleDir"],
        project
            .join("src-tauri")
            .join("gen")
            .join("android")
            .display()
            .to_string()
    );
    assert_eq!(json["module"], "app");
    assert_eq!(json["variant"], "universalRelease");
    assert_eq!(json["task"], ":app:bundleUniversalRelease");
}
