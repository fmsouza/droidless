use std::path::{Path, PathBuf};

use droidless_core::Output;
#[cfg(unix)]
use droidless_core::{child_env, fs};
#[cfg(unix)]
use droidless_testkit::sha256_hex;
use droidless_testkit::{BundleFixture, ManifestFixture, ScriptedProcessRunner};
#[cfg(unix)]
use serde_json::Value;
use serde_json::json;

use crate::home::{Home, Ran};

// The tests that run Gradle, and what only they use, are `#[cfg(unix)]`: droidless builds on
// Linux and macOS only (D11), and on Windows the wrapper would be `gradlew.bat`.

#[cfg(unix)]
const APP: &str = "com.example.app";
const EDITS: &str = "/androidpublisher/v3/applications/com.example.app/edits";
/// Where Gradle writes the release bundle of the `app` module.
const OUTPUT: &str = "app/build/outputs/bundle/release/app-release.aab";
const GRADLEW: &[u8] = b"#!/bin/sh\n";
const BUILD_FILE: &[u8] = b"android {\n    compileSdk = 36\n}\n";

/// The project `<home>/project`: `droidless.yml` holding `yml`, a Gradle wrapper and the `app`
/// module's build file.
fn project(home: &Home, yml: &str) -> PathBuf {
    home.project(&[
        ("droidless.yml", yml.as_bytes()),
        ("gradlew", GRADLEW),
        ("app/build.gradle.kts", BUILD_FILE),
    ])
}

/// An unsigned bundle of the app with version code `code` and version name 1.2.3.
fn unsigned(code: u32) -> Vec<u8> {
    let manifest = ManifestFixture {
        version_code: code,
        ..ManifestFixture::default()
    };
    BundleFixture::new().manifest("base", &manifest).bytes()
}

fn status(status: i32) -> Output {
    Output {
        status,
        stdout: Default::default(),
        stderr: Default::default(),
    }
}

/// `runner`, with a Gradle run queued that exits 0 and writes an unsigned bundle with version
/// code `code` where Gradle writes the release bundle of `app`.
fn gradle_writing(runner: ScriptedProcessRunner, code: u32) -> ScriptedProcessRunner {
    runner.then_doing(
        status(0),
        Box::new(move |command| {
            let cwd = command.cwd.clone().unwrap_or_default();
            let file = cwd.join(OUTPUT);
            std::fs::create_dir_all(file.parent().unwrap_or(&cwd))?;
            std::fs::write(file, unsigned(code))
        }),
    )
}

/// A home with an SDK and a JDK whose next Gradle run writes a bundle with code `code`.
fn home_building(code: u32) -> Home {
    Home::new(&[])
        .with_tools()
        .with_runner(gradle_writing(ScriptedProcessRunner::new(), code))
}

/// Scripts the read of the codes Play holds: an edit `e1` holding bundle 42, then its deletion.
fn holding_42(home: &Home) {
    home.edit("e1");
    home.answer(200, json!({"bundles": [{"versionCode": 42}]}));
    home.answer(200, json!({"apks": []}));
    home.answer(200, json!({"tracks": []}));
    home.empty(204);
}

fn shown(path: &Path) -> String {
    path.display().to_string()
}

fn build(home: &Home, project: &Path, extra: &[&str]) -> Ran {
    let path = shown(project);
    let mut args = vec!["build", "--project", &path];
    args.extend_from_slice(extra);
    home.run(&args, false)
}

#[cfg(unix)]
fn stage_dir(project: &Path, stage: &str) -> PathBuf {
    project.join(".droidless").join("build").join(stage)
}

#[cfg(unix)]
fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
#[cfg(unix)]
fn build_runs_gradle_with_the_init_script_and_keeps_the_bundle_when_gradle_succeeds() {
    // Arrange
    let home = home_building(43);
    let project = project(
        &home,
        "package: com.example.app\nbuild: 43\nversion: 1.2.3\n",
    );
    let canonical = fs::canonicalize(&project).unwrap();
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        "Built com.example.app 1.2.3 (43) into .droidless/build/build/app.aab.\n"
    );
    let ran_commands = home.runner.ran();
    assert_eq!(ran_commands.len(), 1);
    let gradle = &ran_commands[0];
    assert_eq!(gradle.program, shown(&canonical.join("gradlew")));
    let script = stage_dir(&canonical, "build.partial").join("droidless.init.gradle");
    assert_eq!(
        gradle.args,
        [
            "--init-script".to_owned(),
            shown(&script),
            "--console=plain".to_owned(),
            "-Pandroid.builder.sdkDownload=false".to_owned(),
            ":app:bundleRelease".to_owned(),
        ]
    );
    let done = stage_dir(&project, "build");
    let kept = std::fs::read_to_string(done.join("droidless.init.gradle")).unwrap();
    assert!(kept.contains("o.versionCode.set(43)"), "{kept}");
    assert!(kept.contains("o.versionName.set('1.2.3')"), "{kept}");
    let bundle = std::fs::read(done.join("app.aab")).unwrap();
    assert_eq!(bundle, unsigned(43));
    let record = read_json(&done.join("build.json"));
    assert_eq!(record["versionCode"], 43);
    assert_eq!(record["versionName"], "1.2.3");
    assert_eq!(record["module"], "app");
    assert_eq!(record["variant"], "release");
    assert_eq!(record["task"], ":app:bundleRelease");
    assert_eq!(record["sdk"]["path"], shown(&home.sdk_dir()));
    assert_eq!(record["jdk"]["major"], 17);
    let stage = read_json(&done.join("stage.json"));
    assert_eq!(stage["stage"], "build");
    assert_eq!(
        stage["output"],
        json!({"file": "app.aab", "sha256": sha256_hex(&bundle)})
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
#[cfg(unix)]
fn build_reads_next_from_play_and_deletes_the_edit_when_build_is_next() {
    // Arrange
    let home = home_building(43).with_play();
    holding_42(&home);
    let project = project(&home, "package: com.example.app\nbuild: next\n");
    // Act
    let ran = build(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/bundles"),
            format!("GET {EDITS}/e1/apks"),
            format!("GET {EDITS}/e1/tracks"),
            format!("DELETE {EDITS}/e1"),
        ]
    );
    assert_eq!(home.runner.ran().len(), 1);
    let record = read_json(&stage_dir(&project, "build").join("build.json"));
    assert_eq!(record["versionCode"], 43);
    let json = ran.json();
    assert_eq!(json["packageName"], APP);
    assert_eq!(json["versionCode"], 43);
    assert_eq!(json["versionName"], "1.2.3");
    assert_eq!(json["bundle"], ".droidless/build/build/app.aab");
    assert_eq!(json["dryRun"], false);
}

#[test]
#[cfg(unix)]
fn build_takes_the_flag_code_without_reading_play_when_version_code_is_given() {
    // Arrange
    let home = home_building(50).with_play();
    let project = project(&home, "package: com.example.app\nbuild: next\n");
    // Act
    let ran = build(&home, &project, &["--version-code", "50"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.calls().is_empty(), "{:?}", home.calls());
    assert_eq!(home.runner.ran().len(), 1);
    let record = read_json(&stage_dir(&project, "build").join("build.json"));
    assert_eq!(record["versionCode"], 50);
}

#[test]
#[cfg(unix)]
fn build_is_exit_12_naming_chmod_when_gradlew_cannot_be_started() {
    // Arrange: nothing scripted, so the run cannot start, as when gradlew lost its execute bit.
    let home = Home::new(&[])
        .with_tools()
        .with_runner(ScriptedProcessRunner::new());
    let project = project(&home, "build: 43\n");
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages.contains("[build] could not run "),
        "{}",
        ran.messages
    );
    assert!(
        ran.messages.contains("chmod +x gradlew"),
        "{}",
        ran.messages
    );
    assert!(!stage_dir(&project, "build.partial").exists());
}

#[test]
#[cfg(unix)]
fn build_is_exit_12_when_gradle_fails() {
    // Arrange
    let home = Home::new(&[])
        .with_tools()
        .with_runner(ScriptedProcessRunner::new().then(status(1)));
    let project = project(&home, "build: 43\n");
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[build] gradle failed with exit 1 — read its output above, fix the build, then run \
             droidless run --from build"
        ),
        "{}",
        ran.messages
    );
    assert_eq!(home.runner.ran().len(), 1);
    assert!(!stage_dir(&project, "build").exists());
    assert!(!stage_dir(&project, "build.partial").exists());
}

#[test]
#[cfg(unix)]
fn build_is_exit_12_when_the_code_gradle_wrote_differs() {
    // Arrange
    let home = home_building(41);
    let project = project(&home, "build: 43\n");
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("the bundle Gradle wrote has version code 41, not 43"),
        "{}",
        ran.messages
    );
    assert!(!stage_dir(&project, "build").exists());
    assert!(!stage_dir(&project, "build.partial").exists());
}

#[test]
fn build_is_exit_11_when_local_properties_names_another_sdk() {
    // Arrange
    let home = home_building(43);
    let other = home.dir.path().join("other-sdk");
    droidless_testkit::fake_sdk(&other, &["platforms;android-36"]).unwrap();
    let property = shown(&other).replace('\\', "\\\\").replace(':', "\\:");
    let project = project(&home, "build: 43\n");
    std::fs::write(
        project.join("local.properties"),
        format!("sdk.dir={property}\n"),
    )
    .unwrap();
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 11, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[sdk] local.properties names the SDK {}",
            shown(&other)
        )),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
}

#[test]
#[cfg(unix)]
fn build_passes_no_credential_or_upload_key_to_gradle_when_both_are_in_the_environment() {
    // Arrange
    let home = home_building(43)
        .with_play()
        .with_env("MY_KEY", "a2V5c3RvcmUgYnl0ZXM=")
        .with_env("MY_KEY_PASSWORD", "hunter2-upload");
    holding_42(&home);
    let project = project(
        &home,
        "package: com.example.app\nbuild: next\nsigning:\n  uploadKey: MY_KEY\n",
    );
    let account = home
        .env
        .get("DROIDLESS_SERVICE_ACCOUNT")
        .unwrap()
        .to_owned();
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let ran_commands = home.runner.ran();
    assert_eq!(ran_commands.len(), 1);
    let gradle = &ran_commands[0];
    let env = child_env(&home.env, gradle);
    let names: Vec<&str> = env
        .iter()
        .map(|(name, _)| name.as_str())
        .chain(gradle.secret_env.iter().map(|(name, _)| name.as_str()))
        .collect();
    let values: Vec<&str> = env
        .iter()
        .map(|(_, value)| value.as_str())
        .chain(gradle.secret_env.iter().map(|(_, value)| value.as_str()))
        .chain(gradle.args.iter().map(String::as_str))
        .collect();
    for name in ["DROIDLESS_SERVICE_ACCOUNT", "MY_KEY", "MY_KEY_PASSWORD"] {
        assert!(!names.contains(&name), "{name} reached Gradle");
    }
    for secret in [account.as_str(), "a2V5c3RvcmUgYnl0ZXM=", "hunter2-upload"] {
        assert!(
            !values.iter().any(|value| value.contains(secret)),
            "a secret reached Gradle"
        );
    }
    assert!(
        env.iter()
            .any(|(name, value)| name == "ANDROID_HOME" && *value == shown(&home.sdk_dir()))
    );
}

#[test]
#[cfg(unix)]
fn build_runs_gradle_again_when_the_build_stage_finished_before() {
    // Arrange
    let runner = gradle_writing(gradle_writing(ScriptedProcessRunner::new(), 43), 44);
    let home = Home::new(&[]).with_tools().with_runner(runner);
    let project = project(&home, "package: com.example.app\n");
    let first = build(&home, &project, &["--version-code", "43"]);
    // Act
    let second = build(&home, &project, &["--version-code", "44"]);
    // Assert
    assert_eq!(first.code, 0, "{}", first.messages);
    assert_eq!(second.code, 0, "{}", second.messages);
    assert_eq!(home.runner.ran().len(), 2);
    let done = stage_dir(&project, "build");
    assert_eq!(read_json(&done.join("build.json"))["versionCode"], 44);
    assert_eq!(std::fs::read(done.join("app.aab")).unwrap(), unsigned(44));
}

#[test]
#[cfg(unix)]
fn build_removes_the_old_sign_stage_when_it_starts() {
    // Arrange
    let home = home_building(43);
    let project = project(&home, "build: 43\n");
    let sign = stage_dir(&project, "sign");
    std::fs::create_dir_all(&sign).unwrap();
    std::fs::write(sign.join("app.aab"), b"an older signed bundle").unwrap();
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(stage_dir(&project, "build").join("app.aab").exists());
    assert!(!sign.exists());
}

#[test]
fn build_runs_nothing_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_tools().with_play();
    let project = project(&home, "package: com.example.app\nbuild: 43\n");
    // Act
    let ran = build(&home, &project, &["--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(ran.out.contains(":app:bundleRelease"), "{}", ran.out);
    assert!(ran.out.contains("version code 43"), "{}", ran.out);
    assert!(ran.out.contains(&shown(&home.sdk_dir())), "{}", ran.out);
    assert!(
        ran.out.contains(&shown(&home.dir.path().join("jdk"))),
        "{}",
        ran.out
    );
    assert!(home.runner.ran().is_empty());
    assert!(home.calls().is_empty());
    assert!(!project.join(".droidless").exists());
}

#[test]
fn build_reads_play_but_runs_nothing_when_dry_run_and_build_is_next() {
    // Arrange
    let home = Home::new(&[]).with_tools().with_play();
    holding_42(&home);
    let project = project(&home, "package: com.example.app\nbuild: next\n");
    // Act
    let ran = build(&home, &project, &["--dry-run", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["versionCode"], 43);
    assert_eq!(ran.json()["dryRun"], true);
    assert_eq!(
        home.calls().last().map(String::as_str),
        Some(format!("DELETE {EDITS}/e1").as_str())
    );
    assert!(home.runner.ran().is_empty());
    assert!(!project.join(".droidless").exists());
}

#[test]
fn build_is_exit_10_when_the_type_is_not_gradle() {
    // Arrange
    let home = home_building(43);
    let project = project(&home, "type: tauri\nbuild: 43\n");
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[config] droidless.yml's type tauri is not supported yet"),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
}
