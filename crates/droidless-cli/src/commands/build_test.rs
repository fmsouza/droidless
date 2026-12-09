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

use crate::home::{Home, Ran, hint};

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
        ran.messages.contains(&format!(
            "[build] gradle failed with exit 1 — read its output above, fix the build, then run \
             droidless run --project {} --from build",
            hint(&project)
        )),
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

/// Leaves a bundle named `other.aab` where Gradle writes the release bundle of `app`, as a
/// prepare step would.
fn stale_bundle(project: &Path) {
    let dir = project.join("app/build/outputs/bundle/release");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("other.aab"), b"a stale bundle").unwrap();
}

#[cfg(unix)]
const MAPPING: &str = "app/build/outputs/mapping/release/mapping.txt";
#[cfg(unix)]
const SYMBOLS: &str = "app/build/outputs/native-debug-symbols/release/native-debug-symbols.zip";

/// A home whose Gradle run writes a bundle with code `code` and, beside it, the files named.
#[cfg(unix)]
fn home_building_with(code: u32, files: &'static [(&'static str, &'static [u8])]) -> Home {
    let runner = ScriptedProcessRunner::new().then_doing(
        status(0),
        Box::new(move |command| {
            let cwd = command.cwd.clone().unwrap_or_default();
            let file = cwd.join(OUTPUT);
            std::fs::create_dir_all(file.parent().unwrap_or(&cwd))?;
            std::fs::write(file, unsigned(code))?;
            for (name, bytes) in files {
                let path = cwd.join(name);
                std::fs::create_dir_all(path.parent().unwrap_or(&cwd))?;
                std::fs::write(path, bytes)?;
            }
            Ok(())
        }),
    );
    Home::new(&[]).with_tools().with_runner(runner)
}

#[test]
#[cfg(unix)]
fn build_keeps_the_mapping_and_the_native_symbols_beside_the_bundle_when_gradle_wrote_them() {
    // Arrange
    let home = home_building_with(43, &[(MAPPING, b"a -> b:"), (SYMBOLS, b"PK symbols")]);
    let project = project(&home, "build: 43\n");
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let done = stage_dir(&project, "build");
    assert_eq!(std::fs::read(done.join("mapping.txt")).unwrap(), b"a -> b:");
    assert_eq!(
        std::fs::read(done.join("native-debug-symbols.zip")).unwrap(),
        b"PK symbols"
    );
    let record = read_json(&done.join("build.json"));
    assert_eq!(
        record["debugFiles"],
        json!([
            {"file": "mapping.txt", "sha256": sha256_hex(b"a -> b:")},
            {"file": "native-debug-symbols.zip", "sha256": sha256_hex(b"PK symbols")},
        ])
    );
}

#[test]
#[cfg(unix)]
fn build_keeps_no_debug_files_when_gradle_wrote_none() {
    // Arrange
    let home = home_building(43);
    let project = project(&home, "build: 43\n");
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let done = stage_dir(&project, "build");
    assert!(!done.join("mapping.txt").exists());
    assert_eq!(read_json(&done.join("build.json"))["debugFiles"], json!([]));
}

#[test]
#[cfg(unix)]
fn build_drops_a_mapping_an_earlier_build_left_when_gradle_wrote_none() {
    // Arrange
    let home = home_building(43);
    let project = project(&home, "build: 43\n");
    let stale = project.join(MAPPING);
    std::fs::create_dir_all(stale.parent().unwrap()).unwrap();
    std::fs::write(&stale, b"stale").unwrap();
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let done = stage_dir(&project, "build");
    assert!(!done.join("mapping.txt").exists());
    assert!(!stale.exists());
}

#[test]
#[cfg(unix)]
fn keeps_gradles_bundle_when_an_earlier_bundle_was_left_in_outputs() {
    // Arrange
    let home = home_building(43);
    let project = project(&home, "build: 43\n");
    stale_bundle(&project);
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let kept = std::fs::read(stage_dir(&project, "build").join("app.aab")).unwrap();
    assert_eq!(kept, unsigned(43));
    assert!(
        !project
            .join("app/build/outputs/bundle/release/other.aab")
            .exists()
    );
}

#[test]
#[cfg(unix)]
fn refuses_when_gradle_itself_writes_two_bundles() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then_doing(
        status(0),
        Box::new(|command| {
            let dir = command
                .cwd
                .clone()
                .unwrap_or_default()
                .join("app/build/outputs/bundle/release");
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join("one.aab"), unsigned(43))?;
            std::fs::write(dir.join("two.aab"), unsigned(43))
        }),
    );
    let home = Home::new(&[]).with_tools().with_runner(runner);
    let project = project(&home, "build: 43\n");
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages.contains("gradle wrote 2 bundles in"),
        "{}",
        ran.messages
    );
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
fn build_hands_env_to_gradle_when_droidless_yml_sets_env() {
    // Arrange
    let home = home_building(43);
    let project = project(
        &home,
        "package: com.example.app\nbuild: 43\nenv:\n  SENTRY_DISABLE_AUTO_UPLOAD: \"true\"\n",
    );
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let ran_commands = home.runner.ran();
    assert_eq!(ran_commands.len(), 1);
    let env = child_env(&home.env, &ran_commands[0]);
    assert_eq!(
        env.iter()
            .find(|(name, _)| name == "SENTRY_DISABLE_AUTO_UPLOAD")
            .map(|(_, value)| value.as_str()),
        Some("true")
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

/// The prepare stage of `project`, finished for a project of type `kind`, as `prepare` records it.
fn prepared(project: &Path, kind: &str) {
    prepared_as(project, kind, false);
}

/// As [`prepared`], natively or, when `docker`, in Docker (M8 D13).
fn prepared_as(project: &Path, kind: &str, docker: bool) {
    let partial = droidless_build::BuildDir::new(project)
        .begin(droidless_build::StageName::Prepare)
        .unwrap();
    partial
        .finish(&json!({
            "stage": "prepare",
            "droidless": "0.0.0",
            "startedAt": "2026-12-02T10:00:00Z",
            "finishedAt": "2026-12-02T10:00:01Z",
            "input": null,
            "output": null,
            "type": kind,
            "docker": docker,
        }))
        .unwrap();
}

/// A React Native project whose Gradle project is `android/`.
fn react_native(home: &Home) -> PathBuf {
    home.project(&[
        (
            "droidless.yml",
            b"type: react-native\npackage: com.example.app\nbuild: 43\n",
        ),
        ("android/gradlew", GRADLEW),
        ("android/app/build.gradle", BUILD_FILE),
    ])
}

#[test]
fn build_is_exit_12_naming_prepare_when_a_react_native_project_was_not_prepared() {
    // Arrange
    let home = home_building(43);
    let project = react_native(&home);
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[build] droidless prepare has not finished for this react-native project — run \
             droidless run --project {} --from prepare",
            hint(&project)
        )),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
}

#[test]
fn build_is_exit_12_when_the_prepare_record_is_of_another_type() {
    // Arrange
    let home = home_building(43);
    let project = project(&home, "type: tauri\nbuild: 43\n");
    prepared(&project, "react-native");
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[build] droidless prepare has not finished for this tauri project — run droidless \
             run --project {} --from prepare",
            hint(&project)
        )),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
}

#[test]
#[cfg(unix)]
fn build_runs_gradle_in_android_when_the_type_is_react_native() {
    // Arrange
    let home = home_building(43);
    let project = react_native(&home);
    prepared(&project, "react-native");
    let canonical = fs::canonicalize(&project).unwrap();
    let android = canonical.join("android");
    // Act
    let ran = build(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let ran_commands = home.runner.ran();
    assert_eq!(ran_commands.len(), 1);
    let gradle = &ran_commands[0];
    assert_eq!(gradle.program, shown(&android.join("gradlew")));
    assert_eq!(gradle.cwd.as_deref(), Some(android.as_path()));
    let script = stage_dir(&canonical, "build.partial").join("droidless.init.gradle");
    assert_eq!(gradle.args[1], shown(&script));
    assert_eq!(gradle.args[4], ":app:bundleRelease");
    let kept = std::fs::read(stage_dir(&project, "build").join("app.aab")).unwrap();
    assert_eq!(kept, unsigned(43));
    assert_eq!(ran.json()["bundle"], ".droidless/build/build/app.aab");
}

#[test]
#[cfg(unix)]
fn build_is_exit_19_when_another_droidless_holds_the_work_copy_lock() {
    // Arrange
    let home = home_building(43);
    home.project(&[]);
    let overlay = home.overlay(
        "shop",
        "type: gradle\npackage: com.example.app\nsource: ../project\nbuild: 43\n",
        &[],
    );
    let work = home.work_copy("shop");
    std::fs::create_dir_all(work.join("app")).unwrap();
    std::fs::write(work.join("gradlew"), GRADLEW).unwrap();
    std::fs::write(work.join("app").join("build.gradle.kts"), BUILD_FILE).unwrap();
    prepared(&work, "gradle");
    let lock = work.join(".droidless").join("lock");
    std::fs::write(&lock, b"").unwrap();
    let path = overlay.display().to_string();
    // Act
    let ran = home.run(&["build", "--config", &path], false);
    // Assert
    assert_eq!(ran.code, 19, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[prepare] another droidless is using {}",
            work.display()
        )),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
    assert!(lock.exists());
}

#[test]
#[cfg(unix)]
fn build_holds_the_work_copy_lock_while_gradle_runs_when_config_names_an_overlay() {
    // Arrange
    let home = Home::new(&[]).with_tools();
    let work = home.work_copy("shop");
    let lock = work.join(".droidless").join("lock");
    let seen = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (watched, observed) = (lock.clone(), std::sync::Arc::clone(&seen));
    let home = home.with_runner(ScriptedProcessRunner::new().then_doing(
        status(0),
        Box::new(move |command| {
            observed.store(watched.exists(), std::sync::atomic::Ordering::SeqCst);
            let cwd = command.cwd.clone().unwrap_or_default();
            let file = cwd.join(OUTPUT);
            std::fs::create_dir_all(file.parent().unwrap_or(&cwd))?;
            std::fs::write(file, unsigned(43))
        }),
    ));
    home.project(&[]);
    let overlay = home.overlay(
        "shop",
        "type: gradle\npackage: com.example.app\nsource: ../project\nbuild: 43\n",
        &[],
    );
    std::fs::create_dir_all(work.join("app")).unwrap();
    std::fs::write(work.join("gradlew"), GRADLEW).unwrap();
    std::fs::write(work.join("app").join("build.gradle.kts"), BUILD_FILE).unwrap();
    prepared(&work, "gradle");
    let path = overlay.display().to_string();
    // Act
    let ran = home.run(&["build", "--config", &path], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        seen.load(std::sync::atomic::Ordering::SeqCst),
        "the lock was not held while gradle ran"
    );
    assert!(!lock.exists());
}

#[test]
fn build_names_config_in_the_fix_when_an_overlay_has_not_been_prepared() {
    // Arrange
    let home = Home::new(&[]);
    home.project(&[]);
    let overlay = home.overlay(
        "shop",
        "type: react-native\npackage: com.example.app\nsource: ../project\nbuild: 43\n",
        &[],
    );
    std::fs::create_dir_all(home.work_copy("shop").join("android")).unwrap();
    let path = overlay.display().to_string();
    // Act
    let ran = home.run(&["build", "--config", &path], false);
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[build] droidless prepare has not finished for this react-native project — run \
             droidless run --config {} --from prepare",
            hint(Path::new(&path))
        )),
        "{}",
        ran.messages
    );
}

#[test]
fn build_is_exit_12_telling_to_prepare_when_config_is_given_and_no_work_copy_exists() {
    // Arrange
    let home = Home::new(&[]);
    home.project(&[("mobile/gradlew", GRADLEW)]);
    let overlay = home.overlay(
        "shop",
        "type: gradle\npackage: com.example.app\nsource: ../project\ndir: mobile\nbuild: 43\n",
        &[],
    );
    let path = overlay.display().to_string();
    // Act
    let ran = home.run(&["build", "--config", &path], false);
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[build] {} does not exist yet; droidless prepare makes the work copy — run \
             droidless prepare --config {path}",
            home.work_copy("shop").join("mobile").display()
        )),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
    assert!(!home.work_copy("shop").exists());
}

// `build --docker` (M7b Task 3): every `docker` command is answered by the scripted runner.

const PACK_VOLUME: &str = "droidless-sdk";
/// What `docker info --format '{{.SecurityOptions}}'` prints for a daemon run as root.
const ROOTFUL: &str = "[name=seccomp,profile=builtin name=cgroupns]\n";
/// What it prints for a rootless daemon.
const ROOTLESS: &str = "[name=seccomp,profile=builtin name=rootless name=cgroupns]\n";

/// The tag of droidless's own JDK 17 image.
fn own_tag() -> String {
    let recipe = droidless_sdk::image_recipe(17, droidless_sdk::Kit::Base).unwrap();
    droidless_sdk::Docker::image_tag(
        env!("CARGO_PKG_VERSION"),
        17,
        droidless_sdk::Kit::Base,
        &recipe,
    )
}

/// The recipe label `docker image inspect` prints for droidless's own JDK 17 image.
fn recipe() -> String {
    own_tag().rsplit('-').next().unwrap().to_owned()
}

fn answered(status: i32, stdout: &str) -> Output {
    Output {
        status,
        stdout: stdout.as_bytes().to_vec().into(),
        stderr: Default::default(),
    }
}

/// The packages the sample project needs: `compileSdk = 36` and the pinned build tools.
fn needed() -> Vec<String> {
    let pins = droidless_testkit::tools_pins().unwrap();
    vec![
        "platforms;android-36".to_owned(),
        format!("build-tools;{}", pins.build_tools),
    ]
}

/// The pack's manifest listing `packages`.
fn pack_manifest(packages: &[String]) -> String {
    json!({
        "packages": packages,
        "source": "download",
        "createdAt": "2023-01-01T00:00:00Z",
        "droidless": "0.0.0",
    })
    .to_string()
}

/// A runner whose daemon answers, whose image is built and whose pack holds `packages`.
fn docker_ready(packages: &[String]) -> ScriptedProcessRunner {
    ScriptedProcessRunner::new()
        .then(answered(0, "linux\n"))
        .then(answered(0, &format!("{}\n", recipe())))
        .then(answered(0, "[]"))
        .then(answered(0, &pack_manifest(packages)))
}

/// The project a build container binds at `/work`.
fn bound_project(command: &droidless_core::Command) -> PathBuf {
    command
        .args
        .iter()
        .find_map(|arg| arg.strip_prefix("type=bind,source="))
        .and_then(|rest| rest.strip_suffix(",target=/work"))
        .map(PathBuf::from)
        .expect("a build container binds the project at /work")
}

/// `runner`, with a build container queued that exits 0 and writes an unsigned bundle with
/// version code `code` where Gradle writes the release bundle of `app` in the bound project.
fn container_writing(runner: ScriptedProcessRunner, code: u32) -> ScriptedProcessRunner {
    runner.then_doing(
        status(0),
        Box::new(move |command| {
            let file = bound_project(command).join(OUTPUT);
            std::fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))?;
            std::fs::write(file, unsigned(code))
        }),
    )
}

/// A home with no SDK and no JDK whose Docker builds a bundle with code `code` on Linux.
fn home_in_docker(code: u32) -> Home {
    let runner = docker_ready(&needed()).then(answered(0, ROOTFUL));
    Home::new(&[]).with_runner(container_writing(runner, code))
}

fn build_in_docker(home: &Home, project: &Path, extra: &[&str]) -> Ran {
    build(home, project, &[&["--docker"], extra].concat())
}

/// A run of `build --docker` on `platform`, as the user 1234 of group 5678.
fn build_on(home: &Home, project: &Path, platform: droidless_core::Platform) -> Ran {
    let path = shown(project);
    let mut seams = home.seams();
    seams.platform = platform;
    seams.user_id = 1234;
    seams.group_id = 5678;
    home.run_seams(&["build", "--docker", "--project", &path], false, "", seams)
}

/// The build container among what ran: the `docker run` that runs the wrapper.
fn gradle_container(home: &Home) -> droidless_core::Command {
    home.runner
        .ran()
        .into_iter()
        .find(|command| command.args.iter().any(|arg| arg == "./gradlew"))
        .unwrap()
}

/// The first argument of each `docker` command that ran.
fn docker_steps(home: &Home) -> Vec<String> {
    home.runner
        .ran()
        .iter()
        .map(|command| command.args[0].clone())
        .collect()
}

#[test]
fn build_docker_names_docker_in_the_prepare_fix_when_an_overlay_has_no_work_copy() {
    // Arrange
    let home =
        Home::new(&[]).with_runner(ScriptedProcessRunner::new().then(answered(0, "linux\n")));
    home.project(&[]);
    let overlay = home.overlay(
        "shop",
        "type: gradle\npackage: com.example.app\nsource: ../project\nbuild: 43\n",
        &[],
    );
    let path = overlay.display().to_string();
    // Act
    let ran = home.run(&["build", "--docker", "--config", &path], false);
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "droidless prepare makes the work copy — run droidless prepare --config {path} \
             --docker"
        )),
        "{}",
        ran.messages
    );
}

#[test]
fn build_docker_keeps_the_bundle_and_verifies_its_code_when_gradle_succeeds() {
    // Arrange
    let home = home_in_docker(43);
    let project = project(
        &home,
        "package: com.example.app\nbuild: 43\nversion: 1.2.3\n",
    );
    let canonical = droidless_core::fs::canonicalize(&project).unwrap();
    // Act
    let ran = build_in_docker(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        "Built com.example.app 1.2.3 (43) into .droidless/build/build/app.aab.\n"
    );
    assert_eq!(
        docker_steps(&home),
        ["version", "image", "volume", "run", "info", "run"]
    );
    // droidless's own image is read as it is here: never pulled.
    let read = &home.runner.ran()[3];
    assert_eq!(read.args[2..4], ["--pull".to_owned(), "never".to_owned()]);
    let gradle = gradle_container(&home);
    assert_eq!(gradle.program, "docker");
    assert_eq!(bound_project(&gradle), canonical);
    assert!(
        gradle
            .args
            .contains(&"/work/.droidless/build/build.partial/droidless.init.gradle".to_owned()),
        "{:?}",
        gradle.args
    );
    assert!(gradle.args.contains(&own_tag()), "{:?}", gradle.args);
    let done = project.join(".droidless").join("build").join("build");
    let kept = std::fs::read_to_string(done.join("droidless.init.gradle")).unwrap();
    assert!(kept.contains("o.versionCode.set(43)"), "{kept}");
    assert_eq!(std::fs::read(done.join("app.aab")).unwrap(), unsigned(43));
    assert!(home.transport.sent().is_empty());
}

#[test]
fn build_docker_keeps_gradles_bundle_when_an_earlier_bundle_was_left_in_outputs() {
    // Arrange
    let home = home_in_docker(43);
    let project = project(&home, "build: 43\n");
    stale_bundle(&project);
    // Act
    let ran = build_in_docker(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let done = project.join(".droidless").join("build").join("build");
    let kept = std::fs::read(done.join("app.aab")).unwrap();
    assert_eq!(kept, unsigned(43));
}

#[test]
fn build_docker_is_exit_12_when_the_code_gradle_wrote_in_the_container_differs() {
    // Arrange
    let home = home_in_docker(41);
    let project = project(&home, "build: 43\n");
    // Act
    let ran = build_in_docker(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("the bundle Gradle wrote has version code 41, not 43"),
        "{}",
        ran.messages
    );
    assert!(
        !project
            .join(".droidless")
            .join("build")
            .join("build")
            .exists()
    );
}

#[test]
fn build_json_holds_docker_image_and_pack_when_built_in_docker() {
    // Arrange
    let home = home_in_docker(43);
    let project = project(&home, "package: com.example.app\nbuild: 43\n");
    // Act
    let ran = build_in_docker(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let want = json!({
        "image": own_tag(),
        "pack": {"volume": PACK_VOLUME, "packages": needed()},
    });
    let json = ran.json();
    assert_eq!(json["sdk"], json!(null));
    assert_eq!(json["jdk"], json!(null));
    assert_eq!(json["docker"], want);
    assert_eq!(json["dryRun"], false);
    let done = project.join(".droidless").join("build").join("build");
    let record: serde_json::Value =
        serde_json::from_slice(&std::fs::read(done.join("build.json")).unwrap()).unwrap();
    assert_eq!(record["sdk"], json!(null));
    assert_eq!(record["jdk"], json!(null));
    assert_eq!(record["docker"], want);
}

#[test]
fn build_container_passes_no_secret_or_credential_when_both_are_in_the_environment() {
    // Arrange
    let home = home_in_docker(43)
        .with_play()
        .with_env("MY_KEY", "a2V5c3RvcmUgYnl0ZXM=")
        .with_env("MY_KEY_PASSWORD", "hunter2-upload")
        .with_env("DROIDLESS_UPLOAD_KEYSTORE", "ZHJvaWRsZXNzIGtleQ==")
        .with_env("DROIDLESS_UPLOAD_KEY_PASSWORD", "hunter2-default");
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
    let ran = build_in_docker(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let secrets = [
        account.as_str(),
        "a2V5c3RvcmUgYnl0ZXM=",
        "hunter2-upload",
        "ZHJvaWRsZXNzIGtleQ==",
        "hunter2-default",
    ];
    for command in home.runner.ran() {
        let env = droidless_core::child_env(&home.env, &command);
        let names: Vec<&str> = env
            .iter()
            .map(|(name, _)| name.as_str())
            .chain(command.secret_env.iter().map(|(name, _)| name.as_str()))
            .collect();
        for name in [
            "DROIDLESS_SERVICE_ACCOUNT",
            "MY_KEY",
            "MY_KEY_PASSWORD",
            "DROIDLESS_UPLOAD_KEYSTORE",
            "DROIDLESS_UPLOAD_KEY_PASSWORD",
        ] {
            assert!(!names.contains(&name), "{name} reached docker");
            assert!(
                !command.args.iter().any(|arg| arg.contains(name)),
                "{name} reached docker's arguments"
            );
        }
        let values: Vec<&str> = env
            .iter()
            .map(|(_, value)| value.as_str())
            .chain(command.secret_env.iter().map(|(_, value)| value.as_str()))
            .chain(command.args.iter().map(String::as_str))
            .collect();
        for secret in secrets {
            assert!(
                !values.iter().any(|value| value.contains(secret)),
                "a secret reached docker"
            );
        }
        assert!(command.stdin.is_none());
    }
}

#[test]
fn build_docker_hands_env_to_gradle_by_name_when_droidless_yml_sets_env() {
    // Arrange
    let home = home_in_docker(43);
    let project = project(
        &home,
        "package: com.example.app\nbuild: 43\nenv:\n  SENTRY_DISABLE_AUTO_UPLOAD: \"true\"\n",
    );
    // Act
    let ran = build_in_docker(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let gradle = gradle_container(&home);
    let at = gradle
        .args
        .iter()
        .position(|arg| arg == "SENTRY_DISABLE_AUTO_UPLOAD")
        .expect("the name is an argument");
    assert_eq!(gradle.args[at - 1], "-e");
    assert!(gradle.args.iter().all(|arg| !arg.contains("true")));
    assert!(
        gradle
            .env
            .iter()
            .any(|(name, value)| name == "SENTRY_DISABLE_AUTO_UPLOAD" && value == "true"),
        "{:?}",
        gradle.env
    );
}

#[test]
fn build_container_runs_as_the_user_when_on_linux() {
    // Arrange
    let home = home_in_docker(43);
    let project = project(&home, "build: 43\n");
    let linux = droidless_core::Platform {
        os: droidless_core::Os::Linux,
        arch: droidless_core::Arch::X86_64,
    };
    // Act
    let ran = build_on(&home, &project, linux);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let info = &home.runner.ran()[4];
    assert_eq!(info.args, ["info", "--format", "{{.SecurityOptions}}"]);
    let gradle = gradle_container(&home);
    let at = gradle.args.iter().position(|arg| arg == "--user").unwrap();
    assert_eq!(gradle.args[at + 1], "1234:5678");
    assert_eq!(gradle.args[at + 2], own_tag());
}

#[test]
fn build_container_has_no_user_flag_when_on_macos() {
    // Arrange
    let runner = container_writing(docker_ready(&needed()), 43);
    let home = Home::new(&[]).with_runner(runner);
    let project = project(&home, "build: 43\n");
    let macos = droidless_core::Platform {
        os: droidless_core::Os::Macos,
        arch: droidless_core::Arch::Aarch64,
    };
    // Act
    let ran = build_on(&home, &project, macos);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        docker_steps(&home),
        ["version", "image", "volume", "run", "run"]
    );
    let gradle = gradle_container(&home);
    assert!(
        !gradle.args.contains(&"--user".to_owned()),
        "{:?}",
        gradle.args
    );
}

#[test]
fn build_container_has_no_user_flag_when_docker_is_rootless() {
    // Arrange
    let runner = docker_ready(&needed()).then(answered(0, ROOTLESS));
    let home = Home::new(&[]).with_runner(container_writing(runner, 43));
    let project = project(&home, "build: 43\n");
    let linux = droidless_core::Platform {
        os: droidless_core::Os::Linux,
        arch: droidless_core::Arch::X86_64,
    };
    // Act
    let ran = build_on(&home, &project, linux);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let gradle = gradle_container(&home);
    assert!(
        !gradle.args.contains(&"--user".to_owned()),
        "{:?}",
        gradle.args
    );
}

#[test]
fn build_docker_is_exit_11_when_local_properties_names_an_sdk() {
    // Arrange
    let home = home_in_docker(43);
    let project = project(&home, "build: 43\n");
    std::fs::write(
        project.join("local.properties"),
        "sdk.dir=/Users/me/Library/Android/sdk\n",
    )
    .unwrap();
    // Act
    let ran = build_in_docker(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 11, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[sdk] local.properties names the SDK /Users/me/Library/Android/sdk; the container \
             uses the SDK pack — remove sdk.dir from local.properties (Android Studio writes it \
             again when it opens the project)"
        ),
        "{}",
        ran.messages
    );
    assert_eq!(docker_steps(&home), ["version"]);
    assert_eq!(
        std::fs::read_to_string(project.join("local.properties")).unwrap(),
        "sdk.dir=/Users/me/Library/Android/sdk\n"
    );
}

#[test]
fn build_docker_is_exit_2_when_the_pack_lacks_the_platform() {
    // Arrange
    let pins = droidless_testkit::tools_pins().unwrap();
    let packages = vec![
        "platforms;android-35".to_owned(),
        format!("build-tools;{}", pins.build_tools),
    ];
    let home = Home::new(&[]).with_runner(docker_ready(&packages));
    let project = project(&home, "build: 43\n");
    // Act
    let ran = build_in_docker(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 2, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[run] the SDK pack lacks platforms;android-36 — run droidless setup --docker \
             --download"
        ),
        "{}",
        ran.messages
    );
    assert_eq!(docker_steps(&home), ["version", "image", "volume", "run"]);
    assert!(!project.join(".droidless").exists());
}

/// D12's error on a Linux system whose Docker cannot run amd64 programs.
const BINFMT: &str = "[run] this system's docker cannot run linux/amd64 programs (exec format \
                      error) — install amd64 emulation for docker with binfmt (docker run \
                      --privileged --rm tonistiigi/binfmt --install amd64), then run it again";
const LINUX_ARM: droidless_core::Platform = droidless_core::Platform {
    os: droidless_core::Os::Linux,
    arch: droidless_core::Arch::Aarch64,
};

/// A container that cannot start its amd64 program.
fn exec_format_error(status: i32) -> Output {
    Output {
        status,
        stdout: Default::default(),
        stderr: b"exec /usr/bin/true: exec format error\n".to_vec().into(),
    }
}

/// The `--pull` of the check that Docker runs amd64 programs, the second command that ran.
fn probe_pull(home: &Home) -> String {
    let probe = &home.runner.ran()[1];
    assert_eq!(probe.args.last().map(String::as_str), Some("true"));
    let at = probe.args.iter().position(|arg| arg == "--pull").unwrap();
    probe.args[at + 1].clone()
}

#[test]
fn build_docker_names_binfmt_before_building_the_image_when_a_fresh_arm64_host_lacks_it() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(answered(0, "linux\n"))
        .then(exec_format_error(255))
        .then(status(1))
        .then(status(1));
    let home = Home::new(&[]).with_runner(runner);
    let project = project(&home, "build: 43\n");
    // Act
    let ran = build_on(&home, &project, LINUX_ARM);
    // Assert
    assert_eq!(ran.code, 2, "{}", ran.messages);
    assert!(ran.messages.contains(BINFMT), "{}", ran.messages);
    assert_eq!(docker_steps(&home), ["version", "run"]);
    assert_eq!(probe_pull(&home), "missing");
    assert!(!project.join(".droidless").exists());
}

#[test]
fn build_docker_names_binfmt_not_the_pack_when_amd64_emulation_is_gone_after_a_reboot() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(answered(0, "linux\n"))
        .then(exec_format_error(255))
        .then(answered(0, &format!("{}\n", recipe())))
        .then(answered(0, "[]"))
        .then(exec_format_error(1));
    let home = Home::new(&[]).with_runner(runner);
    let project = project(&home, "build: 43\n");
    // Act
    let ran = build_on(&home, &project, LINUX_ARM);
    // Assert
    assert_eq!(ran.code, 2, "{}", ran.messages);
    assert!(ran.messages.contains(BINFMT), "{}", ran.messages);
    assert!(!ran.messages.contains("--download"), "{}", ran.messages);
    assert_eq!(docker_steps(&home), ["version", "run"]);
}

#[test]
fn build_docker_is_exit_2_naming_binfmt_when_the_container_cannot_exec_amd64() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(answered(0, "linux\n"))
        .then(status(0))
        .then(answered(0, &format!("{}\n", recipe())))
        .then(answered(0, "[]"))
        .then(answered(0, &pack_manifest(&needed())))
        .then(answered(0, ROOTFUL))
        .then(status(1))
        .then(exec_format_error(255));
    let home = Home::new(&[]).with_runner(runner);
    let project = project(&home, "build: 43\n");
    // Act
    let ran = build_on(&home, &project, LINUX_ARM);
    // Assert
    assert_eq!(ran.code, 2, "{}", ran.messages);
    assert!(ran.messages.contains(BINFMT), "{}", ran.messages);
    assert_eq!(
        docker_steps(&home),
        [
            "version", "run", "image", "volume", "run", "info", "run", "run"
        ]
    );
    assert!(
        !project
            .join(".droidless")
            .join("build")
            .join("build.partial")
            .exists()
    );
}

#[test]
fn build_docker_is_exit_2_naming_wsl_when_the_host_is_windows() {
    // Arrange
    let home = home_in_docker(43);
    let project = project(&home, "build: 43\n");
    let windows = droidless_core::Platform {
        os: droidless_core::Os::Windows,
        arch: droidless_core::Arch::X86_64,
    };
    // Act
    let ran = build_on(&home, &project, windows);
    // Assert
    assert_eq!(ran.code, 2, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[run] --docker runs on Linux and macOS — run droidless in WSL, or leave out --docker"
        ),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
}

#[test]
fn build_docker_dry_run_needs_no_host_sdk_when_docker_and_a_pack_exist() {
    // Arrange
    let home = Home::new(&[]).with_runner(docker_ready(&needed()));
    let project = project(&home, "package: com.example.app\nbuild: 43\n");
    // Act
    let ran = build_in_docker(&home, &project, &["--dry-run", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["versionCode"], 43);
    assert_eq!(json["sdk"], json!(null));
    assert_eq!(json["jdk"], json!(null));
    assert_eq!(
        json["docker"],
        json!({"image": own_tag(), "pack": {"volume": PACK_VOLUME, "packages": needed()}})
    );
    assert_eq!(docker_steps(&home), ["version", "image", "volume", "run"]);
    assert!(!project.join(".droidless").exists());
}

#[test]
fn build_docker_dry_run_builds_nothing_when_the_image_is_absent() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(answered(0, "linux\n"))
        .then(answered(1, ""))
        .then(answered(0, "[]"));
    let home = Home::new(&[]).with_runner(runner);
    let project = project(&home, "build: 43\n");
    // Act
    let ran = build_in_docker(&home, &project, &["--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(ran.out.contains(":app:bundleRelease"), "{}", ran.out);
    assert!(ran.out.contains(&own_tag()), "{}", ran.out);
    assert!(ran.out.contains("built first"), "{}", ran.out);
    assert_eq!(docker_steps(&home), ["version", "image", "volume"]);
}

#[test]
fn build_docker_dry_run_is_exit_2_when_there_is_no_pack_and_no_image() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(answered(0, "linux\n"))
        .then(answered(1, ""))
        .then(answered(1, ""));
    let home = Home::new(&[]).with_runner(runner);
    let project = project(&home, "build: 43\n");
    // Act
    let ran = build_in_docker(&home, &project, &["--dry-run"]);
    // Assert
    assert_eq!(ran.code, 2, "{}", ran.messages);
    assert!(
        ran.messages.contains("[run] there is no SDK pack — "),
        "{}",
        ran.messages
    );
    assert_eq!(docker_steps(&home), ["version", "image", "volume"]);
}

#[test]
fn build_docker_is_a_usage_error_when_given_with_jdk_or_sdk() {
    // Arrange
    let home = Home::new(&[]);
    let project = project(&home, "build: 43\n");
    // Act
    let codes: Vec<u8> = [["--jdk", "/jdk"], ["--sdk", "/sdk"]]
        .iter()
        .map(|extra| build_in_docker(&home, &project, extra).code)
        .collect();
    // Assert
    assert_eq!(codes, [64, 64]);
    assert!(home.runner.ran().is_empty());
}

/// An image of the project's own, as `droidless.yml` names it.
const PROJECT_IMAGE: &str = "ghcr.io/me/android-build:1.0";

#[test]
fn build_docker_lets_the_pack_read_pull_a_project_image_when_it_is_not_local() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(answered(0, "linux\n"))
        .then(answered(0, "[]"))
        .then(answered(0, &pack_manifest(&needed())))
        .then(answered(0, ROOTFUL));
    let home = Home::new(&[]).with_runner(container_writing(runner, 43));
    let project = project(&home, &format!("build: 43\nimage: {PROJECT_IMAGE}\n"));
    // Act
    let ran = build_in_docker(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        docker_steps(&home),
        ["version", "volume", "run", "info", "run"]
    );
    assert!(
        ran.messages.contains(&format!(
            "Reading the SDK pack with {PROJECT_IMAGE}, which docker pulls first if it is not \
             here …"
        )),
        "{}",
        ran.messages
    );
    let read = &home.runner.ran()[2];
    assert!(!read.args.contains(&"--pull".to_owned()), "{:?}", read.args);
    assert!(
        read.args.contains(&PROJECT_IMAGE.to_owned()),
        "{:?}",
        read.args
    );
    let gradle = gradle_container(&home);
    assert!(
        gradle.args.contains(&PROJECT_IMAGE.to_owned()),
        "{:?}",
        gradle.args
    );
}

#[test]
fn build_docker_dry_run_pulls_nothing_when_the_project_image_is_absent() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(answered(0, "linux\n"))
        .then(answered(1, ""))
        .then(answered(0, "[]"));
    let home = Home::new(&[]).with_runner(runner);
    let project = project(&home, &format!("build: 43\nimage: {PROJECT_IMAGE}\n"));
    // Act
    let ran = build_in_docker(&home, &project, &["--dry-run", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(
        json["docker"],
        json!({"image": PROJECT_IMAGE, "pack": {"volume": PACK_VOLUME, "packages": null}})
    );
    assert_eq!(docker_steps(&home), ["version", "image", "volume"]);
    let inspect = &home.runner.ran()[1];
    assert_eq!(
        inspect.args[0..2],
        ["image".to_owned(), "inspect".to_owned()]
    );
    assert!(
        inspect.args.contains(&PROJECT_IMAGE.to_owned()),
        "{:?}",
        inspect.args
    );
}

#[test]
fn build_docker_dry_run_says_the_project_image_is_pulled_first_when_it_is_absent() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(answered(0, "linux\n"))
        .then(answered(1, ""))
        .then(answered(0, "[]"));
    let home = Home::new(&[]).with_runner(runner);
    let project = project(&home, &format!("build: 43\nimage: {PROJECT_IMAGE}\n"));
    // Act
    let ran = build_in_docker(&home, &project, &["--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out
            .contains(&format!("the image {PROJECT_IMAGE}, pulled first,")),
        "{}",
        ran.out
    );
    assert!(
        ran.out.contains("read once the image is here"),
        "{}",
        ran.out
    );
}

// A Tauri build (M8 D10): Tauri's CLI runs Gradle, which finds droidless's init script through the
// Gradle home's `init.d` and `DROIDLESS_GRADLE_INIT`.

/// Where Tauri's Gradle writes the universal release bundle, under the project.
#[cfg(unix)]
const TAURI_OUTPUT: &str =
    "src-tauri/gen/android/app/build/outputs/bundle/universalRelease/app-universal-release.aab";

/// A prepared Tauri app: its CLI from `node_modules`, `gen/android` made by `tauri android init`.
#[cfg(unix)]
const TAURI: &[(&str, &[u8])] = &[
    (
        "package.json",
        br#"{"devDependencies": {"@tauri-apps/cli": "^2"}}"#,
    ),
    ("package-lock.json", b"{}\n"),
    ("src-tauri/Cargo.toml", b"[package]\nname = \"app\"\n"),
    ("src-tauri/gen/android/app/build.gradle.kts", BUILD_FILE),
];

#[cfg(unix)]
const TAURI_YML: &str = "type: tauri\npackage: com.example.app\nbuild: 43\nversion: 1.2.3\n\
                         signing:\n  uploadKey: MY_KEY\n";

/// `runner`, with a Tauri build queued that exits 0 and writes an unsigned bundle with version
/// code `code` where Tauri's Gradle writes it, under the command's directory.
#[cfg(unix)]
fn tauri_writing(runner: ScriptedProcessRunner, code: u32) -> ScriptedProcessRunner {
    runner.then_doing(
        status(0),
        Box::new(move |command| {
            let cwd = command.cwd.clone().unwrap_or_default();
            let file = cwd.join(TAURI_OUTPUT);
            std::fs::create_dir_all(file.parent().unwrap_or(&cwd))?;
            std::fs::write(file, unsigned(code))
        }),
    )
}

/// A home with an SDK holding the pinned NDK, a JDK and an upload key in the environment, whose
/// runner answers git that there is no checkout, then runs a Tauri build writing code `code`.
#[cfg(unix)]
fn home_building_tauri(code: u32) -> Home {
    let home = Home::new(&[])
        .with_tools()
        .with_env("MY_KEY", "a2V5c3RvcmU=")
        .with_env("MY_KEY_PASSWORD", "hunter2")
        .with_env("DROIDLESS_SERVICE_ACCOUNT", "{}")
        .with_runner(tauri_writing(
            ScriptedProcessRunner::new().then(status(128)),
            code,
        ));
    let ndk = home
        .sdk_dir()
        .join("ndk")
        .join(droidless_testkit::tools_pins().unwrap().ndk);
    std::fs::create_dir_all(ndk).unwrap();
    home
}

/// The prepared Tauri project `<home>/project`.
#[cfg(unix)]
fn tauri_project(home: &Home) -> PathBuf {
    let mut files = TAURI.to_vec();
    files.push(("droidless.yml", TAURI_YML.as_bytes()));
    let project = home.project(&files);
    prepared(&project, "tauri");
    project
}

#[cfg(unix)]
fn env_of(home: &Home, command: &droidless_core::Command) -> Vec<(String, String)> {
    child_env(&home.env, command)
}

#[cfg(unix)]
fn value_of(env: &[(String, String)], name: &str) -> Option<String> {
    env.iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.clone())
}

#[test]
#[cfg(unix)]
fn build_hands_the_init_script_to_tauri_through_the_environment_when_type_is_tauri() {
    // Arrange
    let home = home_building_tauri(43);
    let project = tauri_project(&home);
    let canonical = fs::canonicalize(&project).unwrap();
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let commands = home.runner.ran();
    assert_eq!(commands.len(), 2);
    let tauri = &commands[1];
    assert_eq!(
        tauri.program,
        shown(&canonical.join("node_modules").join(".bin").join("tauri"))
    );
    assert_eq!(tauri.args, ["android", "build", "--aab", "--ci"]);
    assert_eq!(tauri.cwd.as_deref(), Some(canonical.as_path()));
    let env = env_of(&home, tauri);
    let gradle_home = home.dirs.cache.join("gradle");
    assert_eq!(
        value_of(&env, "GRADLE_USER_HOME"),
        Some(shown(&gradle_home))
    );
    let script = stage_dir(&canonical, "build.partial").join("droidless.init.gradle");
    assert_eq!(
        value_of(&env, "DROIDLESS_GRADLE_INIT"),
        Some(shown(&script))
    );
    let mut droidless: Vec<(String, String)> = env
        .iter()
        .filter(|(name, _)| name.starts_with("DROIDLESS_"))
        .cloned()
        .collect();
    droidless.sort();
    assert_eq!(
        droidless,
        [
            ("DROIDLESS_GRADLE_INIT".to_owned(), shown(&script)),
            ("DROIDLESS_NO_SECRET_STORE".to_owned(), "1".to_owned()),
        ]
    );
    for secret in ["MY_KEY", "MY_KEY_PASSWORD", "MY_KEY_FILE"] {
        assert_eq!(value_of(&env, secret), None, "{secret}");
    }
    assert!(!tauri.args.iter().any(|arg| arg.contains("hunter2")));
    assert_eq!(value_of(&env, "ANDROID_HOME"), Some(shown(&home.sdk_dir())));
    assert_eq!(
        value_of(&env, "JAVA_HOME"),
        Some(shown(&home.sdk_dir().with_file_name("jdk")))
    );
    assert!(value_of(&env, "NDK_HOME").is_some());
    let applier = gradle_home.join("init.d").join("droidless.init.gradle");
    assert_eq!(
        std::fs::read_to_string(applier).unwrap(),
        droidless_build::GRADLE_INIT_APPLIER
    );
    let kept = std::fs::read_to_string(stage_dir(&project, "build").join("droidless.init.gradle"))
        .unwrap();
    assert!(kept.contains("o.versionCode.set(43)"), "{kept}");
}

#[test]
#[cfg(unix)]
fn build_keeps_the_universal_release_bundle_when_tauri_succeeds() {
    // Arrange
    let home = home_building_tauri(43);
    let project = tauri_project(&home);
    // Act
    let ran = build(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let done = stage_dir(&project, "build");
    assert_eq!(std::fs::read(done.join("app.aab")).unwrap(), unsigned(43));
    let record = read_json(&done.join("build.json"));
    assert_eq!(record["variant"], "universalRelease");
    assert_eq!(record["task"], ":app:bundleUniversalRelease");
    assert_eq!(ran.json()["bundle"], ".droidless/build/build/app.aab");
    assert!(
        ran.messages
            .contains("Running tauri android build with version code 43 …"),
        "{}",
        ran.messages
    );
}

#[test]
#[cfg(unix)]
fn build_is_exit_12_when_tauris_bundle_has_another_version_code() {
    // Arrange
    let home = home_building_tauri(7);
    let project = tauri_project(&home);
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[build] the bundle Gradle wrote has version code 7, not 43"),
        "{}",
        ran.messages
    );
    assert!(!stage_dir(&project, "build").exists());
}

#[test]
#[cfg(unix)]
fn build_is_exit_12_naming_the_step_when_tauri_fails() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(status(128))
        .then(status(1));
    let home = home_building_tauri(43).with_runner(runner);
    let project = tauri_project(&home);
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[build] tauri android build failed with exit 1 — read its output above, fix it, \
             then run droidless run --project {} --from build",
            hint(&project)
        )),
        "{}",
        ran.messages
    );
}

#[test]
#[cfg(unix)]
fn build_leaves_the_source_unchanged_when_a_tauri_overlay_is_built() {
    // Arrange
    let home = home_building_tauri(43);
    let runner = tauri_writing(ScriptedProcessRunner::new(), 43);
    let home = home.with_runner(runner);
    let source = home.project(TAURI);
    let before = fs::walk(&source).unwrap();
    let overlay = home.overlay(
        "desk",
        "type: tauri\npackage: com.example.app\nsource: ../project\nbuild: 43\n",
        &[],
    );
    let work = home.work_copy("desk");
    for (name, bytes) in TAURI {
        let path = work.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    prepared(&work, "tauri");
    let path = shown(&overlay);
    // Act
    let ran = home.run(&["build", "--config", &path], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let commands = home.runner.ran();
    assert_eq!(commands.len(), 1);
    let canonical_work = fs::canonicalize(&work).unwrap();
    assert_eq!(commands[0].cwd.as_deref(), Some(canonical_work.as_path()));
    assert!(std::path::Path::new(&commands[0].program).starts_with(&canonical_work));
    assert_eq!(
        std::fs::read(stage_dir(&work, "build").join("app.aab")).unwrap(),
        unsigned(43)
    );
    assert_eq!(fs::walk(&source).unwrap(), before);
    for (name, bytes) in TAURI {
        assert_eq!(std::fs::read(source.join(name)).unwrap(), *bytes, "{name}");
    }
}

// A Cargo build (M8 D11): cargo ndk builds the library into the prepared shell's `jniLibs`, then
// the shell's wrapper runs Gradle with the init script.

/// A pure-Rust app.
#[cfg(unix)]
const CARGO: &[(&str, &[u8])] = &[(
    "Cargo.toml",
    b"[package]\nname = \"game\"\n[lib]\ncrate-type = [\"cdylib\"]\n",
)];

#[cfg(unix)]
const CARGO_YML: &str = "type: cargo\npackage: com.example.app\nbuild: 43\nversion: 1.2.3\n\
                         signing:\n  uploadKey: MY_KEY\n";

/// The app prepare recorded: the package `game`, its library `native`, in `crates/game`.
#[cfg(unix)]
fn cargo_record() -> Value {
    json!({"package": "game", "lib": "native", "version": "0.3.0",
           "manifestPath": "crates/game/Cargo.toml"})
}

/// A finished prepare of the cargo project at `project`: the record, with `cargo` when given, and
/// the shell droidless writes.
#[cfg(unix)]
fn cargo_prepared(project: &Path, cargo: Option<Value>) {
    let partial = droidless_build::BuildDir::new(project)
        .begin(droidless_build::StageName::Prepare)
        .unwrap();
    let shell_pins = droidless_core::shell_pins().unwrap();
    let sdk = droidless_testkit::tools_pins().unwrap();
    droidless_build::write_shell(
        &partial.path().join("shell"),
        &droidless_build::Shell {
            package: APP,
            label: "Game",
            lib: "native",
            min_sdk: 24,
            version_name: "0.3.0",
            permissions: &[],
            res: None,
            pins: &shell_pins,
            sdk: &sdk,
        },
    )
    .unwrap();
    let mut record = json!({
        "stage": "prepare",
        "droidless": "0.0.0",
        "startedAt": "2026-12-02T10:00:00Z",
        "finishedAt": "2026-12-02T10:00:01Z",
        "input": null,
        "output": null,
        "type": "cargo",
        "minSdk": 24,
    });
    if let (Some(cargo), Value::Object(fields)) = (cargo, &mut record) {
        fields.insert("cargo".to_owned(), cargo);
    }
    partial.finish(&record).unwrap();
}

/// The prepared shell's `jniLibs` under the project.
#[cfg(unix)]
fn jni_libs(project: &Path) -> PathBuf {
    stage_dir(project, "prepare")
        .join("shell")
        .join("app")
        .join("src")
        .join("main")
        .join("jniLibs")
}

/// A home with an SDK holding the pinned NDK, a JDK and an upload key in the environment, whose
/// runner runs cargo ndk (`seen` told whether an old library was still there), then Gradle
/// writing code `code`. The build first asks git for the checkout root, which is not one here.
#[cfg(unix)]
fn home_building_cargo(code: u32, seen: std::sync::Arc<std::sync::atomic::AtomicBool>) -> Home {
    let ndk_run = ScriptedProcessRunner::new().then(status(128)).then_doing(
        status(0),
        Box::new(move |command| {
            // A command without `-o` (Gradle run first) writes nothing.
            let out = command
                .args
                .iter()
                .skip_while(|arg| *arg != "-o")
                .nth(1)
                .cloned()
                .ok_or_else(|| std::io::Error::other("cargo ndk was not run first"))?;
            let old = Path::new(&out).join("x86").join("libold.so");
            seen.store(old.exists(), std::sync::atomic::Ordering::SeqCst);
            let lib = Path::new(&out).join("arm64-v8a");
            std::fs::create_dir_all(&lib)?;
            std::fs::write(lib.join("libnative.so"), b"elf")
        }),
    );
    cargo_home(gradle_writing(ndk_run, code))
}

/// A home with an SDK holding the pinned NDK, a JDK and an upload key in the environment, whose
/// runner is `runner`.
#[cfg(unix)]
fn cargo_home(runner: ScriptedProcessRunner) -> Home {
    cargo_ready(Home::new(&[]).with_runner(runner))
}

/// `home` with an SDK holding the pinned NDK, a JDK and an upload key in the environment.
#[cfg(unix)]
fn cargo_ready(home: Home) -> Home {
    let home = home
        .with_tools()
        .with_env("MY_KEY", "a2V5c3RvcmU=")
        .with_env("MY_KEY_PASSWORD", "hunter2")
        .with_env("DROIDLESS_SERVICE_ACCOUNT", "{}");
    let ndk = home
        .sdk_dir()
        .join("ndk")
        .join(droidless_testkit::tools_pins().unwrap().ndk);
    std::fs::create_dir_all(ndk).unwrap();
    home
}

/// The prepared cargo project `<home>/project`.
#[cfg(unix)]
fn cargo_project(home: &Home) -> PathBuf {
    let mut files = CARGO.to_vec();
    files.push(("droidless.yml", CARGO_YML.as_bytes()));
    let project = home.project(&files);
    cargo_prepared(&project, Some(cargo_record()));
    project
}

#[cfg(unix)]
fn not_seen() -> std::sync::Arc<std::sync::atomic::AtomicBool> {
    std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false))
}

#[test]
#[cfg(unix)]
fn build_takes_the_cargo_package_from_the_prepare_record_when_the_type_is_cargo() {
    // Arrange
    let home = home_building_cargo(43, not_seen());
    let project = cargo_project(&home);
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let ndk = &home.runner.ran()[1];
    let jni = shown(&jni_libs(&fs::canonicalize(&project).unwrap()));
    assert_eq!(
        ndk.args,
        [
            "ndk",
            "-t",
            "arm64-v8a",
            "-t",
            "armeabi-v7a",
            "-t",
            "x86_64",
            "-P",
            "24",
            "-o",
            jni.as_str(),
            "build",
            "--release",
            "--locked",
            "--manifest-path",
            "crates/game/Cargo.toml",
            "-p",
            "game"
        ]
    );
}

#[test]
#[cfg(unix)]
fn build_is_exit_12_and_removes_nothing_elsewhere_when_the_shell_src_is_a_link() {
    // Arrange: a container replaced the shell's `app/src` with a link to a directory elsewhere.
    let home = home_building_cargo(43, not_seen());
    let project = cargo_project(&home);
    let elsewhere = home.dir.path().join("elsewhere");
    let outside = elsewhere.join("main").join("jniLibs");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("keep.so"), b"elf").unwrap();
    let src = stage_dir(&project, "prepare")
        .join("shell")
        .join("app")
        .join("src");
    std::fs::remove_dir_all(&src).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &src).unwrap();
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("is a symlink, which droidless does not follow"),
        "{}",
        ran.messages
    );
    assert!(outside.join("keep.so").exists());
    assert_eq!(home.runner.ran().len(), 1, "only git ran, no cargo ndk");
}

#[test]
#[cfg(unix)]
fn build_is_exit_12_when_cargo_min_sdk_changed_since_the_prepare() {
    // Arrange: the shell says minSdk 24; the libraries would be built for 28.
    let home = home_building_cargo(43, not_seen());
    let mut files = CARGO.to_vec();
    let yml = format!("{CARGO_YML}cargo:\n  minSdk: 28\n");
    files.push(("droidless.yml", yml.as_bytes()));
    let project = home.project(&files);
    cargo_prepared(&project, Some(cargo_record()));
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[build] cargo.minSdk is 28, and droidless prepare wrote the shell for 24 — run \
             droidless run --project {} --from prepare",
            hint(&project)
        )),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
}

#[test]
#[cfg(unix)]
fn build_is_exit_12_when_the_cargo_prepare_record_names_no_package() {
    // Arrange
    let home = home_building_cargo(43, not_seen());
    let mut files = CARGO.to_vec();
    files.push(("droidless.yml", CARGO_YML.as_bytes()));
    let project = home.project(&files);
    cargo_prepared(&project, None);
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[build] droidless prepare has not finished for this cargo project — run droidless \
             run --project {} --from prepare",
            hint(&project)
        )),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
}

#[test]
#[cfg(unix)]
fn build_refuses_jni_libs_when_a_checkout_folder_above_the_cargo_project_is_a_link() {
    // Arrange: a container replaces the checkout's `apps` with a link while the build starts.
    let home = Home::new(&[]);
    let root = home.project(&[
        ("Cargo.toml", b"[workspace]\nmembers = [\"apps/game\"]\n"),
        ("Cargo.lock", b"version = 4\n"),
        ("apps/game/Cargo.toml", CARGO[0].1),
        ("apps/game/droidless.yml", CARGO_YML.as_bytes()),
    ]);
    let project = root.join("apps").join("game");
    cargo_prepared(&project, Some(cargo_record()));
    let canonical = fs::canonicalize(&root).unwrap();
    let elsewhere = home.dir.path().join("elsewhere");
    let linked = canonical.join("apps");
    let swap = (linked.clone(), elsewhere.clone());
    let runner = ScriptedProcessRunner::new().then_doing(
        answered(0, &format!("{}\n", canonical.display())),
        Box::new(move |_| {
            std::fs::rename(&swap.0, &swap.1)?;
            std::os::unix::fs::symlink(&swap.1, &swap.0)
        }),
    );
    let home = cargo_ready(home.with_runner(runner));
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "{} is a symlink, which droidless does not follow",
            linked.display()
        )),
        "{}",
        ran.messages
    );
    assert_eq!(home.runner.ran().len(), 1, "only git ran, no cargo ndk");
}

#[test]
#[cfg(unix)]
fn build_clears_jni_libs_before_cargo_ndk_when_the_type_is_cargo() {
    // Arrange
    let seen = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let home = home_building_cargo(43, std::sync::Arc::clone(&seen));
    let project = cargo_project(&home);
    let old = jni_libs(&project).join("x86");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("libold.so"), b"old").unwrap();
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!seen.load(std::sync::atomic::Ordering::SeqCst));
    assert!(!old.exists());
    assert!(
        jni_libs(&project)
            .join("arm64-v8a")
            .join("libnative.so")
            .exists()
    );
}

#[test]
#[cfg(unix)]
fn build_runs_cargo_ndk_then_the_shells_gradle_when_the_type_is_cargo() {
    // Arrange
    let home = home_building_cargo(43, not_seen());
    let project = cargo_project(&home);
    let canonical = fs::canonicalize(&project).unwrap();
    let shell = stage_dir(&canonical, "prepare").join("shell");
    // Act
    let ran = build(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let commands = home.runner.ran();
    assert_eq!(commands.len(), 3);
    let (ndk, gradle) = (&commands[1], &commands[2]);
    assert_eq!(Path::new(&ndk.program).file_stem().unwrap(), "cargo");
    assert_eq!(ndk.cwd.as_deref(), Some(canonical.as_path()));
    let env = env_of(&home, ndk);
    let pinned = home
        .sdk_dir()
        .join("ndk")
        .join(droidless_testkit::tools_pins().unwrap().ndk);
    assert_eq!(value_of(&env, "ANDROID_NDK_HOME"), Some(shown(&pinned)));
    assert_eq!(value_of(&env, "ANDROID_HOME"), Some(shown(&home.sdk_dir())));
    for command in [ndk, gradle] {
        let env = env_of(&home, command);
        for secret in ["MY_KEY", "MY_KEY_PASSWORD", "MY_KEY_FILE"] {
            assert_eq!(value_of(&env, secret), None, "{secret}");
        }
        let droidless: Vec<&str> = env
            .iter()
            .map(|(name, _)| name.as_str())
            .filter(|name| name.starts_with("DROIDLESS_"))
            .collect();
        assert_eq!(droidless, ["DROIDLESS_NO_SECRET_STORE"]);
        assert!(!command.args.iter().any(|arg| arg.contains("hunter2")));
    }
    assert_eq!(gradle.program, shown(&shell.join("gradlew")));
    assert_eq!(gradle.cwd.as_deref(), Some(shell.as_path()));
    assert!(gradle.args.contains(&":app:bundleRelease".to_owned()));
    let script = stage_dir(&canonical, "build.partial").join("droidless.init.gradle");
    assert_eq!(
        gradle.args[..2],
        ["--init-script".to_owned(), shown(&script)]
    );
    let done = stage_dir(&project, "build");
    assert_eq!(std::fs::read(done.join("app.aab")).unwrap(), unsigned(43));
    assert_eq!(ran.json()["task"], ":app:bundleRelease");
    assert!(
        ran.messages.contains("Running cargo ndk …"),
        "{}",
        ran.messages
    );
}

#[test]
#[cfg(unix)]
fn build_leaves_the_source_unchanged_when_a_cargo_overlay_is_built() {
    // Arrange
    let home = home_building_cargo(43, not_seen());
    let source = home.project(CARGO);
    let before = fs::walk(&source).unwrap();
    let overlay = home.overlay(
        "game",
        "type: cargo\npackage: com.example.app\nsource: ../project\nbuild: 43\n",
        &[],
    );
    let work = home.work_copy("game");
    for (name, bytes) in CARGO {
        let path = work.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    cargo_prepared(&work, Some(cargo_record()));
    let path = shown(&overlay);
    // Act
    let ran = home.run(&["build", "--config", &path], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let commands = home.runner.ran();
    assert_eq!(commands.len(), 3);
    let canonical_work = fs::canonicalize(&work).unwrap();
    assert_eq!(commands[0].program, "git");
    assert_eq!(commands[1].cwd.as_deref(), Some(canonical_work.as_path()));
    assert!(Path::new(&commands[2].program).starts_with(&canonical_work));
    assert!(jni_libs(&work).join("arm64-v8a").exists());
    assert_eq!(
        std::fs::read(stage_dir(&work, "build").join("app.aab")).unwrap(),
        unsigned(43)
    );
    assert_eq!(fs::walk(&source).unwrap(), before);
    for (name, bytes) in CARGO {
        assert_eq!(std::fs::read(source.join(name)).unwrap(), *bytes, "{name}");
    }
}

// The types in Docker (M8 D13, D16, D17): each type's build in a container of its kit.

/// The recipe of droidless's JDK 17 image of `kit`, as its label holds it.
#[cfg(unix)]
fn kit_recipe(kit: droidless_sdk::Kit) -> String {
    droidless_sdk::image_recipe(17, kit).unwrap()
}

/// The tag of droidless's JDK 17 image of `kit`.
#[cfg(unix)]
fn kit_tag(kit: droidless_sdk::Kit) -> String {
    droidless_sdk::Docker::image_tag(env!("CARGO_PKG_VERSION"), 17, kit, &kit_recipe(kit))
}

/// A daemon that answers and holds droidless's image of each of `layers` (from the base up), and
/// an SDK pack holding `packages`.
#[cfg(unix)]
fn kit_ready(layers: &[droidless_sdk::Kit], packages: &[String]) -> ScriptedProcessRunner {
    layers
        .iter()
        .fold(
            ScriptedProcessRunner::new().then(answered(0, "linux\n")),
            |runner, kit| runner.then(answered(0, &format!("{}\n", kit_recipe(*kit)))),
        )
        .then(answered(0, "[]"))
        .then(answered(0, &pack_manifest(packages)))
}

/// What the project needs, and the pinned NDK and, when `cmake`, CMake.
#[cfg(unix)]
fn needed_with_native(cmake: bool) -> Vec<String> {
    let pins = droidless_testkit::tools_pins().unwrap();
    let mut packages = needed();
    packages.push(format!("ndk;{}", pins.ndk));
    if cmake {
        packages.push(format!("cmake;{}", pins.cmake));
    }
    packages
}

/// Each `docker run` that ran.
#[cfg(unix)]
fn docker_runs(home: &Home) -> Vec<droidless_core::Command> {
    home.runner
        .ran()
        .into_iter()
        .filter(|command| command.args.first().is_some_and(|arg| arg == "run"))
        .collect()
}

/// What `container` runs: its arguments after the image `image`.
#[cfg(unix)]
fn running(container: &droidless_core::Command, image: &str) -> Vec<String> {
    let at = container
        .args
        .iter()
        .position(|arg| arg == image)
        .unwrap_or_else(|| panic!("{image} not in {:?}", container.args));
    container.args[at + 1..].to_vec()
}

/// Whether `args` hold `first` followed by `second`.
#[cfg(unix)]
fn has_pair(args: &[String], first: &str, second: &str) -> bool {
    args.windows(2)
        .any(|pair| pair[0] == first && pair[1] == second)
}

/// A React Native project with its JS root, and its Gradle project in `android/`.
#[cfg(unix)]
fn react_native_app(home: &Home) -> PathBuf {
    home.project(&[
        (
            "droidless.yml",
            b"type: react-native\npackage: com.example.app\nbuild: 43\n",
        ),
        (
            "package.json",
            br#"{"dependencies": {"react-native": "0.82.0"}}"#,
        ),
        ("package-lock.json", b"{}\n"),
        ("android/gradlew", GRADLEW),
        ("android/app/build.gradle", BUILD_FILE),
    ])
}

#[test]
#[cfg(unix)]
fn build_is_exit_12_when_prepare_ran_in_docker_and_the_build_does_not() {
    // Arrange
    let home = home_building(43);
    let project = react_native_app(&home);
    prepared_as(&project, "react-native", true);
    // Act
    let ran = build(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[build] droidless prepare ran in Docker for this project, and this build does not — \
             run droidless run --project {} --from prepare",
            hint(&project)
        )),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
}

#[test]
#[cfg(unix)]
fn build_docker_is_exit_12_when_prepare_ran_natively_for_the_project() {
    // Arrange
    let home =
        Home::new(&[]).with_runner(ScriptedProcessRunner::new().then(answered(0, "linux\n")));
    let project = react_native_app(&home);
    prepared_as(&project, "react-native", false);
    // Act
    let ran = build_in_docker(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[build] droidless prepare ran natively for this project, and this build runs in \
             Docker — run droidless run --project {} --docker --from prepare",
            hint(&project)
        )),
        "{}",
        ran.messages
    );
    assert_eq!(docker_steps(&home), ["version"]);
}

#[test]
#[cfg(unix)]
fn build_docker_requires_the_ndk_and_cmake_in_the_pack_when_the_type_is_react_native() {
    // Arrange
    use droidless_sdk::Kit;
    let home = Home::new(&[]).with_runner(kit_ready(&[Kit::Base, Kit::Node], &needed()));
    let project = react_native_app(&home);
    prepared_as(&project, "react-native", true);
    let pins = droidless_testkit::tools_pins().unwrap();
    // Act
    let ran = build_in_docker(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 2, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[run] the SDK pack lacks ndk;{}, cmake;{} — run droidless setup --docker --download",
            pins.ndk, pins.cmake
        )),
        "{}",
        ran.messages
    );
    // The pack is read with the node kit, droidless's own and never pulled.
    let read = &docker_runs(&home)[0];
    assert!(read.args.contains(&kit_tag(Kit::Node)), "{:?}", read.args);
    assert!(has_pair(&read.args, "--pull", "never"));
}

#[test]
#[cfg(unix)]
fn build_docker_runs_gradle_in_android_in_the_node_kit_when_the_type_is_react_native() {
    // Arrange
    use droidless_sdk::Kit;
    let runner = kit_ready(&[Kit::Base, Kit::Node], &needed_with_native(true))
        .then(answered(0, ROOTFUL))
        .then(status(128))
        .then_doing(
            status(0),
            Box::new(|command| {
                let file = bound_project(command).join("android").join(OUTPUT);
                std::fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))?;
                std::fs::write(file, unsigned(43))
            }),
        );
    let home = Home::new(&[]).with_runner(runner);
    let project = react_native_app(&home);
    prepared_as(&project, "react-native", true);
    let canonical = fs::canonicalize(&project).unwrap();
    // Act
    let ran = build_in_docker(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let runs = docker_runs(&home);
    let gradle = runs.last().unwrap();
    assert_eq!(bound_project(gradle), canonical);
    assert!(has_pair(&gradle.args, "-w", "/work/android"));
    assert_eq!(
        running(gradle, &kit_tag(Kit::Node)),
        [
            "./gradlew",
            "--no-daemon",
            "--init-script",
            "/work/.droidless/build/build.partial/droidless.init.gradle",
            "--console=plain",
            "-Pandroid.builder.sdkDownload=false",
            ":app:bundleRelease"
        ]
    );
    // The packages prepare installed in the container, never the host's.
    let volume = droidless_sdk::node_modules_volume(&canonical);
    assert!(
        has_pair(
            &gradle.args,
            "--mount",
            &format!("type=volume,source={volume},target=/work/node_modules")
        ),
        "{:?}",
        gradle.args
    );
    assert!(has_pair(&gradle.args, "-v", "droidless-npm:/npm"));
    assert!(has_pair(
        &gradle.args,
        "-v",
        "droidless-sdk:/opt/android-sdk:ro"
    ));
    assert!(canonical.join("node_modules").is_dir());
    assert_eq!(ran.json()["docker"]["image"], kit_tag(Kit::Node));
    assert_eq!(
        std::fs::read(stage_dir(&project, "build").join("app.aab")).unwrap(),
        unsigned(43)
    );
}

#[test]
#[cfg(unix)]
fn build_docker_mounts_the_checkout_when_the_cargo_project_is_a_workspace_member() {
    // Arrange: `apps/game` inherits from the workspace at the checkout's root, above it.
    use droidless_sdk::Kit;
    let home = Home::new(&[])
        .with_env("MY_KEY", "a2V5c3RvcmU=")
        .with_env("MY_KEY_PASSWORD", "hunter2");
    let checkout = home.project(&[
        ("Cargo.toml", b"[workspace]\nmembers = [\"apps/game\"]\n"),
        ("Cargo.lock", b"version = 4\n"),
        ("apps/game/Cargo.toml", CARGO[0].1),
        ("apps/game/droidless.yml", CARGO_YML.as_bytes()),
    ]);
    let project = checkout.join("apps").join("game");
    cargo_prepared(&project, Some(cargo_record()));
    let record = stage_dir(&project, "prepare").join("stage.json");
    let mut done = read_json(&record);
    done["docker"] = json!(true);
    std::fs::write(&record, done.to_string()).unwrap();
    let canonical = fs::canonicalize(&checkout).unwrap();
    let runner = kit_ready(&[Kit::Base, Kit::Rust], &needed_with_native(false))
        .then(answered(0, ROOTFUL))
        .then(answered(0, &format!("{}\n", canonical.display())))
        .then(status(128))
        .then(status(0))
        .then_doing(
            status(0),
            Box::new(|command| {
                let file = bound_project(command)
                    .join("apps/game/.droidless/build/prepare/shell")
                    .join(OUTPUT);
                std::fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))?;
                std::fs::write(file, unsigned(43))
            }),
        );
    let home = home.with_runner(runner);
    // Act
    let ran = build_in_docker(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let runs = docker_runs(&home);
    let (ndk, gradle) = (&runs[runs.len() - 2], &runs[runs.len() - 1]);
    for run in [ndk, gradle] {
        assert_eq!(bound_project(run), canonical);
    }
    assert!(
        has_pair(&ndk.args, "-w", "/work/apps/game"),
        "{:?}",
        ndk.args
    );
    assert!(
        ndk.args.contains(
            &"/work/apps/game/.droidless/build/prepare/shell/app/src/main/jniLibs".to_owned()
        ),
        "{:?}",
        ndk.args
    );
    assert!(
        has_pair(
            &gradle.args,
            "-w",
            "/work/apps/game/.droidless/build/prepare/shell"
        ),
        "{:?}",
        gradle.args
    );
}

#[test]
#[cfg(unix)]
fn build_docker_accepts_local_properties_naming_the_pack_when_tauri_wrote_it() {
    // Arrange
    use droidless_sdk::Kit;
    let runner = kit_ready(
        &[Kit::Base, Kit::Node, Kit::NodeRust],
        &needed_with_native(false),
    )
    .then(answered(0, ROOTFUL))
    .then(status(128))
    .then_doing(
        status(0),
        Box::new(|command| {
            let file = bound_project(command).join(TAURI_OUTPUT);
            std::fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))?;
            std::fs::write(file, unsigned(43))
        }),
    );
    let home = Home::new(&[])
        .with_env("MY_KEY", "a2V5c3RvcmU=")
        .with_env("MY_KEY_PASSWORD", "hunter2")
        .with_runner(runner);
    let mut files = TAURI.to_vec();
    files.push(("droidless.yml", TAURI_YML.as_bytes()));
    // What tauri android init writes in the container: the pack's path.
    files.push((
        "src-tauri/gen/android/local.properties",
        b"sdk.dir=/opt/android-sdk\n",
    ));
    let project = home.project(&files);
    prepared_as(&project, "tauri", true);
    let canonical = fs::canonicalize(&project).unwrap();
    let pins = droidless_testkit::tools_pins().unwrap();
    // Act
    let ran = build_in_docker(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let runs = docker_runs(&home);
    let tauri = runs.last().unwrap();
    assert_eq!(
        running(tauri, &kit_tag(Kit::NodeRust)),
        [
            "/work/node_modules/.bin/tauri",
            "android",
            "build",
            "--aab",
            "--ci"
        ]
    );
    assert!(has_pair(&tauri.args, "-w", "/work"));
    let ndk = format!("/opt/android-sdk/ndk/{}", pins.ndk);
    assert!(has_pair(&tauri.args, "-e", &format!("NDK_HOME={ndk}")));
    let init_d = home.dirs.cache.join("gradle").join("init.d");
    assert!(
        has_pair(
            &tauri.args,
            "--mount",
            &format!(
                "type=bind,source={},target=/gradle/init.d,readonly",
                fs::canonicalize(&init_d).unwrap().display()
            )
        ),
        "{:?}",
        tauri.args
    );
    assert!(has_pair(&tauri.args, "-e", "DROIDLESS_GRADLE_INIT"));
    let env = env_of(&home, tauri);
    assert_eq!(
        value_of(&env, "DROIDLESS_GRADLE_INIT").as_deref(),
        Some("/work/.droidless/build/build.partial/droidless.init.gradle")
    );
    assert_eq!(
        value_of(&env, "GRADLE_USER_HOME").as_deref(),
        Some("/gradle")
    );
    for secret in ["MY_KEY", "MY_KEY_PASSWORD"] {
        assert_eq!(value_of(&env, secret), None, "{secret}");
    }
    assert!(!tauri.args.iter().any(|arg| arg.contains("hunter2")));
    assert_eq!(
        std::fs::read(stage_dir(&canonical, "build").join("app.aab")).unwrap(),
        unsigned(43)
    );
}
