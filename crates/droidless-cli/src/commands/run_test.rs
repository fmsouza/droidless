use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use droidless_build::{BuildDir, FileRecord, StageName, StageRecord};
use droidless_core::{Arch, Command, Os, Output, Platform};
use droidless_secrets::system_adapter;
use droidless_testkit::{
    BundleFixture, KeyAlgorithm, ManifestFixture, ScriptedProcessRunner, secrets_outside_stdin,
    sha256_hex, x509_certificate,
};
use serde_json::{Value, json};

use crate::home::{Home, Ran, hint};

// The tests that run Gradle, and what only they use, are `#[cfg(unix)]`: droidless builds on
// Linux and macOS only (D11), and on Windows the wrapper would be `gradlew.bat`.

#[cfg(unix)]
const EDITS: &str = "/androidpublisher/v3/applications/com.example.app/edits";
#[cfg(unix)]
const UPLOAD: &str = "/upload/androidpublisher/v3/applications/com.example.app/edits/e1/bundles";
const COMMIT: &str = "e1:commit?changesInReviewBehavior=ERROR_IF_IN_REVIEW";
/// Where Gradle writes the release bundle of the `app` module.
#[cfg(unix)]
const OUTPUT: &str = "app/build/outputs/bundle/release/app-release.aab";
const GRADLEW: &[u8] = b"#!/bin/sh\n";
const BUILD_FILE: &[u8] = b"android {\n    compileSdk = 36\n}\n";
const KEYSTORE: &[u8] = b"\x30\x82\x0a\x1fPKCS12-FIXTURE-KEYSTORE-bytes";
const PASSWORD: &str = "hunter2-store-password";
const NOT_AFTER: &str = "2052-04-17T12:00:00Z";
const ALL: [&str; 5] = ["prepare", "build", "check", "sign", "upload"];

fn der() -> Vec<u8> {
    x509_certificate(KeyAlgorithm::Rsa, NOT_AFTER)
}

fn pem() -> String {
    let body = STANDARD.encode(der());
    let lines: Vec<&str> = body
        .as_bytes()
        .chunks(64)
        .map(|chunk| std::str::from_utf8(chunk).unwrap())
        .collect();
    format!(
        "-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n",
        lines.join("\n")
    )
}

fn exit(status: i32, stdout: &[u8]) -> Output {
    Output {
        status,
        stdout: stdout.to_vec().into(),
        stderr: Default::default(),
    }
}

fn manifest(code: u32) -> ManifestFixture {
    ManifestFixture {
        version_code: code,
        ..ManifestFixture::default()
    }
}

fn unsigned(code: u32) -> BundleFixture {
    BundleFixture::new().manifest("base", &manifest(code))
}

/// The bundle `jarsigner` writes for an unsigned bundle with version code `code`.
fn signed(code: u32) -> Vec<u8> {
    unsigned(code).signed(&der()).bytes()
}

/// The argument after `flag`.
fn after(command: &Command, flag: &str) -> String {
    let at = command.args.iter().position(|a| a == flag).unwrap();
    command.args[at + 1].clone()
}

/// `runner`, with a Gradle run queued that writes an unsigned bundle with version code `code`.
#[cfg(unix)]
fn gradle(runner: ScriptedProcessRunner, code: u32) -> ScriptedProcessRunner {
    runner.then_doing(
        exit(0, b""),
        Box::new(move |command| {
            let cwd = command.cwd.clone().unwrap_or_default();
            let file = cwd.join(OUTPUT);
            std::fs::create_dir_all(file.parent().unwrap_or(&cwd))?;
            std::fs::write(file, unsigned(code).bytes())
        }),
    )
}

/// `runner`, with `keytool` printing the certificate, `jarsigner` signing a bundle with version
/// code `code` and `jarsigner -verify` accepting it queued.
fn signing(runner: ScriptedProcessRunner, code: u32) -> ScriptedProcessRunner {
    runner
        .then(exit(0, pem().as_bytes()))
        .then_doing(
            exit(0, b""),
            Box::new(move |command| {
                unsigned(code)
                    .signed(&der())
                    .write(Path::new(&after(command, "-signedjar")))
                    .map_err(|e| std::io::Error::other(e.to_string()))
            }),
        )
        .then(exit(0, b"jar verified."))
}

/// A home with an SDK, a JDK 17, the store on the system's keyring and the upload key and its
/// password in the environment.
fn home() -> Home {
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    home.with_tools()
        .with_env("DROIDLESS_UPLOAD_KEYSTORE", &STANDARD.encode(KEYSTORE))
        .with_env("DROIDLESS_UPLOAD_KEYSTORE_PASSWORD", PASSWORD)
}

/// The project `<home>/project`: `droidless.yml` holding `yml`, a Gradle wrapper and the `app`
/// module's build file.
fn project(home: &Home, yml: &str) -> PathBuf {
    home.project(&[
        ("droidless.yml", yml.as_bytes()),
        ("gradlew", GRADLEW),
        ("app/build.gradle.kts", BUILD_FILE),
    ])
}

/// The check stage of `project`, finished with an unsigned bundle with version code 42.
fn checked(project: &Path) {
    let partial = BuildDir::new(project).begin(StageName::Check).unwrap();
    let path = partial.path().join("app.aab");
    std::fs::write(&path, unsigned(42).bytes()).unwrap();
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

/// Scripts an upload of a bundle Play lacks: the edit, an empty list, the answer to the upload
/// (`sha`), the track's update and the commit.
fn script_upload(home: &Home, sha: &str) {
    home.edit("e1");
    home.answer(200, json!({}));
    home.answer(200, json!({"versionCode": 42, "sha256": sha}));
    home.answer(200, json!({"track": "internal"}));
    home.answer(200, json!({"id": "e1"}));
}

/// Scripts the read of the codes Play holds: an edit `e1` holding bundle 42, then its deletion.
#[cfg(unix)]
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

fn run(home: &Home, project: &Path, extra: &[&str]) -> Ran {
    let path = shown(project);
    let mut args = vec!["run", "--project", &path, "--json"];
    args.extend_from_slice(extra);
    home.run(&args, false)
}

/// The programs that ran, by file name without its extension (`.exe` on Windows).
fn programs(home: &Home) -> Vec<String> {
    home.runner
        .ran()
        .iter()
        .map(|command| {
            Path::new(&command.program)
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

fn stages(document: &Value) -> Vec<String> {
    document["stages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|stage| stage["stage"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
#[cfg(unix)]
fn run_goes_from_prepare_to_upload_when_given_no_range() {
    // Arrange
    let runner = signing(gradle(ScriptedProcessRunner::new(), 42), 42);
    let home = home().with_play().with_runner(runner);
    let project = project(&home, "package: com.example.app\nbuild: 42\n");
    script_upload(&home, &sha256_hex(&signed(42)));
    let dir = shown(&project);
    // Act
    let ran = home.run(&["run", &dir, "--json"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        programs(&home),
        ["gradlew", "keytool", "jarsigner", "jarsigner"]
    );
    assert_eq!(
        home.calls(),
        [
            format!("POST {EDITS}"),
            format!("GET {EDITS}/e1/bundles"),
            format!("POST {UPLOAD}?uploadType=media"),
            format!("PUT {EDITS}/e1/tracks/internal"),
            format!("POST {EDITS}/{COMMIT}"),
        ]
    );
    let document = ran.json();
    assert_eq!(stages(&document), ALL);
    assert_eq!(document["upload"]["versionCode"], 42);
    assert_eq!(document["upload"]["committed"], true);
    assert_eq!(document["dryRun"], false);
    assert!(
        ran.messages
            .contains("Built com.example.app 1.2.3 (42) into .droidless/build/build/app.aab."),
        "{}",
        ran.messages
    );
    assert!(
        ran.messages
            .contains("Uploaded version 42 to com.example.app and released it on internal"),
        "{}",
        ran.messages
    );
    assert!(project.join(".droidless/build/upload/upload.json").exists());
}

#[test]
#[cfg(unix)]
fn run_stops_after_check_when_to_is_check() {
    // Arrange
    let home = home()
        .with_play()
        .with_runner(gradle(ScriptedProcessRunner::new(), 43));
    let project = project(&home, "package: com.example.app\n");
    holding_42(&home);
    // Act
    let ran = run(&home, &project, &["--to", "check"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(programs(&home), ["gradlew"]);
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
    let document = ran.json();
    assert_eq!(stages(&document), ["prepare", "build", "check"]);
    assert_eq!(document["upload"], Value::Null);
    assert!(project.join(".droidless/build/check/app.aab").exists());
    assert!(!project.join(".droidless/build/sign").exists());
}

#[test]
fn run_asks_the_vault_passphrase_once_when_from_is_sign_and_the_vault_is_locked() {
    // Arrange
    let home = Home::new(&[crate::home::PASS])
        .with_tools()
        .with_runner(signing(ScriptedProcessRunner::new(), 42));
    home.config("secrets:\n  backend: vault\n");
    home.vault(&[
        "DROIDLESS_UPLOAD_KEYSTORE",
        "DROIDLESS_UPLOAD_KEYSTORE_PASSWORD",
    ]);
    let project = project(&home, "package: com.example.app\n");
    checked(&project);
    let path = shown(&project);
    // Act
    let ran = home.run(
        &["run", "--project", &path, "--from", "sign", "--to", "sign"],
        true,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.asker.asked().len(), 1);
    assert_eq!(programs(&home), ["keytool", "jarsigner", "jarsigner"]);
}

#[test]
fn run_starts_at_sign_when_from_is_sign() {
    // Arrange
    let home = home()
        .with_play()
        .with_runner(signing(ScriptedProcessRunner::new(), 42));
    let project = project(&home, "package: com.example.app\n");
    checked(&project);
    script_upload(&home, &sha256_hex(&signed(42)));
    // Act
    let ran = run(&home, &project, &["--from", "sign"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(programs(&home), ["keytool", "jarsigner", "jarsigner"]);
    assert!(home.calls().last().unwrap().ends_with(COMMIT));
    let document = ran.json();
    assert_eq!(stages(&document), ["sign", "upload"]);
    assert_eq!(document["upload"]["sha256"], sha256_hex(&signed(42)));
}

#[test]
fn run_checks_the_given_bundle_when_from_is_check_and_bundle_is_given() {
    // Arrange
    let home = home();
    let project = project(&home, "package: com.example.app\n");
    let bundle = home.dir.path().join("elsewhere.aab");
    std::fs::write(&bundle, unsigned(42).bytes()).unwrap();
    let file = shown(&bundle);
    // Act
    let ran = run(
        &home,
        &project,
        &["--from", "check", "--to", "check", "--bundle", &file],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(stages(&ran.json()), ["check"]);
    let kept = std::fs::read(project.join(".droidless/build/check/app.aab")).unwrap();
    assert_eq!(kept, unsigned(42).bytes());
}

#[test]
fn run_is_exit_11_before_reading_anything_when_the_platform_is_windows() {
    // Arrange
    let home = home().with_play();
    // Not YAML: a run that read droidless.yml would fail in the config stage.
    let project = project(&home, "package: [\n");
    checked(&project);
    let mut seams = home.seams();
    seams.platform = Platform {
        os: Os::Windows,
        arch: Arch::X86_64,
    };
    let path = shown(&project);
    // Act
    let ran = home.run_seams(
        &["run", "--project", &path, "--from", "sign"],
        false,
        "",
        seams,
    );
    // Assert
    assert_eq!(ran.code, 11, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[sdk] droidless builds on Linux and macOS — run the build in WSL or on a Mac"
        ),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
    assert!(home.transport.sent().is_empty());
    assert!(
        !project
            .join(".droidless")
            .join("build")
            .join("sign")
            .exists()
    );
}

/// The home's seams on Linux arm64, where Google ships no build-tools.
fn on_linux_arm64(home: &Home) -> crate::context::Seams {
    let mut seams = home.seams();
    seams.platform = Platform {
        os: Os::Linux,
        arch: Arch::Aarch64,
    };
    seams
}

#[test]
fn run_signs_when_from_is_sign_and_the_platform_is_linux_arm64() {
    // Arrange
    let home = home().with_runner(signing(ScriptedProcessRunner::new(), 42));
    let project = project(&home, "package: com.example.app\n");
    checked(&project);
    let path = shown(&project);
    // Act
    let ran = home.run_seams(
        &["run", "--project", &path, "--from", "sign", "--to", "sign"],
        false,
        "",
        on_linux_arm64(&home),
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(programs(&home), ["keytool", "jarsigner", "jarsigner"]);
}

#[test]
fn run_is_exit_11_before_reading_anything_when_it_builds_on_linux_arm64() {
    // Arrange
    let home = home();
    // Not YAML: a run that read droidless.yml would fail in the config stage.
    let project = project(&home, "package: [\n");
    let path = shown(&project);
    // Act
    let ran = home.run_seams(
        &["run", "--project", &path, "--to", "build"],
        false,
        "",
        on_linux_arm64(&home),
    );
    // Assert
    assert_eq!(ran.code, 11, "{}", ran.messages);
    assert!(
        ran.messages
            .starts_with("[sdk] Google ships no Android build-tools for Linux arm64 — "),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
}

#[test]
fn run_is_exit_2_when_from_comes_after_to() {
    // Arrange
    let home = home();
    let project = project(&home, "package: com.example.app\n");
    // Act
    let ran = run(&home, &project, &["--from", "sign", "--to", "build"]);
    // Assert
    assert_eq!(ran.code, 2, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[run] --from sign comes after --to build — pass a --from at or before --to"),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
    assert!(!project.join(".droidless").exists());
}

#[test]
fn run_is_exit_64_when_dir_and_project_are_both_given() {
    // Arrange
    let home = home();
    let project = project(&home, "package: com.example.app\n");
    let dir = shown(&project);
    // Act
    let ran = home.run(&["run", &dir, "--project", &dir], false);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[usage] run's <dir> and --project both name the project — pass only one of them"
        ),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
    assert!(!project.join(".droidless").exists());
}

#[test]
fn run_plans_the_stages_without_running_a_tool_when_config_is_given() {
    // Arrange
    let home = home();
    home.project(&[]);
    let overlay = home.overlay(
        "shop",
        "type: gradle\npackage: com.example.app\nsource: ../project\n",
        &[],
    );
    let file = shown(&overlay);
    // Act
    let ran = home.run(
        &[
            "run",
            "--config",
            &file,
            "--from",
            "check",
            "--to",
            "check",
            "--dry-run",
            "--json",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(stages(&ran.json()), ["check"]);
    assert!(home.runner.ran().is_empty());
    assert!(!home.work_copy("shop").exists());
}

#[test]
fn run_dry_run_is_exit_12_naming_prepare_when_the_type_is_tauri() {
    // Arrange
    let home = home();
    let project = project(&home, "type: tauri\npackage: com.example.app\n");
    // Act
    let ran = run(
        &home,
        &project,
        &["--from", "build", "--to", "build", "--dry-run"],
    );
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
fn run_dry_run_is_exit_12_naming_prepare_config_when_the_overlay_was_not_prepared() {
    // Arrange
    let home = home();
    home.project(&[]);
    let overlay = home.overlay(
        "shop",
        "type: gradle\npackage: com.example.app\nsource: ../project\n",
        &[],
    );
    let file = shown(&overlay);
    // Act
    let ran = home.run(
        &[
            "run",
            "--config",
            &file,
            "--from",
            "build",
            "--to",
            "build",
            "--dry-run",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[build] {} does not exist yet; droidless prepare makes the work copy — run \
             droidless prepare --config {file}",
            home.work_copy("shop").display()
        )),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
}

#[test]
fn run_is_exit_64_before_any_stage_when_dir_and_config_both_name_the_project() {
    // Arrange
    let home = home();
    let project = project(&home, "package: com.example.app\n");
    let overlay = home.overlay(
        "shop",
        "type: gradle\npackage: com.example.app\nsource: ../project\n",
        &[],
    );
    let (dir, file) = (shown(&project), shown(&overlay));
    // Act
    let ran = home.run(&["run", &dir, "--config", &file], false);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[usage] run's <dir> and --config both name the project — pass only one of them"
        ),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
}

#[test]
fn run_is_exit_2_when_bundle_is_given_without_from_check() {
    // Arrange
    let home = home();
    let project = project(&home, "package: com.example.app\n");
    let bundle = home.dir.path().join("elsewhere.aab");
    std::fs::write(&bundle, unsigned(42).bytes()).unwrap();
    let file = shown(&bundle);
    // Act
    let ran = run(&home, &project, &["--bundle", &file]);
    // Assert
    assert_eq!(ran.code, 2, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[run] --bundle is only for --from check — pass --from check with it"),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
    assert!(!project.join(".droidless").exists());
}

#[test]
fn run_names_config_in_the_fix_when_an_overlay_has_not_been_prepared() {
    // Arrange
    let home = home();
    home.project(&[]);
    let overlay = home.overlay(
        "shop",
        "type: react-native\npackage: com.example.app\nsource: ../project\nbuild: 43\n",
        &[],
    );
    std::fs::create_dir_all(home.work_copy("shop").join("android")).unwrap();
    let path = overlay.display().to_string();
    // Act
    let ran = home.run(&["run", "--config", &path, "--from", "build"], false);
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
fn run_stops_with_the_stages_exit_and_names_from_when_sign_fails() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(exit(0, pem().as_bytes()))
        .then(Output {
            status: 1,
            stdout: Default::default(),
            stderr: b"jarsigner: unable to sign".to_vec().into(),
        });
    let home = home().with_play().with_runner(runner);
    let project = project(&home, "package: com.example.app\n");
    checked(&project);
    // Act
    let ran = run(&home, &project, &["--from", "sign"]);
    // Assert
    assert_eq!(ran.code, 14, "{}", ran.messages);
    let line = ran
        .messages
        .lines()
        .find(|line| line.starts_with("[sign]"))
        .unwrap();
    assert!(
        line.ends_with(&format!(
            "; then run droidless run --project {} --from sign",
            hint(&project)
        )),
        "{line}"
    );
    assert_eq!(line.matches(" — ").count(), 1, "{line}");
    assert!(home.calls().is_empty());
    assert!(!project.join(".droidless/build/sign").exists());
}

#[test]
#[cfg(unix)]
fn run_keeps_the_stages_fix_when_it_names_run_already() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then(exit(1, b""));
    let home = home().with_runner(runner);
    let project = project(&home, "package: com.example.app\nbuild: 42\n");
    // Act
    let ran = run(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[build] gradle failed with exit 1 — read its output above, fix the build, then run \
             droidless run --project {} --from build\n",
            hint(&project)
        )),
        "{}",
        ran.messages
    );
    assert_eq!(ran.messages.matches("--from build").count(), 1);
}

#[test]
#[cfg(unix)]
fn run_hint_names_project_and_app_when_a_stage_fails_after_both_were_given() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then(exit(1, b""));
    let home = home().with_runner(runner);
    let project = project(&home, "package: com.example.app\nbuild: 42\n");
    // Act
    let ran = run(&home, &project, &["--app", "com.example.app"]);
    // Assert
    assert_eq!(ran.code, 12, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "droidless run --project {} --app com.example.app --from build",
            hint(&project)
        )),
        "{}",
        ran.messages
    );
}

#[test]
fn run_lists_the_stages_and_runs_nothing_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_tools().with_play();
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    home.system_with(&[
        "DROIDLESS_UPLOAD_KEYSTORE",
        "DROIDLESS_UPLOAD_KEYSTORE_PASSWORD",
    ]);
    let project = project(&home, "package: com.example.app\n");
    // Act
    let ran = run(&home, &project, &["--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let document = ran.json();
    assert_eq!(stages(&document), ALL);
    assert_eq!(document["dryRun"], true);
    assert_eq!(document["upload"], Value::Null);
    assert_eq!(document["stages"][1]["sdk"]["path"], shown(&home.sdk_dir()));
    assert_eq!(document["stages"][3]["passwordHeld"], true);
    assert_eq!(document["stages"][4]["track"], "internal");
    assert!(home.runner.ran().is_empty());
    assert!(home.transport.sent().is_empty());
    assert_eq!(home.system.gets(), 0);
    assert!(!project.join(".droidless").exists());
}

// `run --docker` (M7b D8): the build and the sign in containers, everything else on the host.

/// What `docker context inspect` prints for a daemon on this machine.
const LOCAL: &str = "unix:///var/run/docker.sock\n";
/// What `docker info --format '{{.SecurityOptions}}'` prints for a daemon run as root.
const ROOTFUL: &str = "[name=seccomp,profile=builtin name=cgroupns]\n";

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
    format!("{}\n", own_tag().rsplit('-').next().unwrap())
}

/// The pack's manifest, holding what the project needs: `compileSdk = 36` and the pinned build
/// tools.
fn pack_manifest() -> String {
    let pins = droidless_testkit::tools_pins().unwrap();
    json!({
        "packages": ["platforms;android-36", format!("build-tools;{}", pins.build_tools)],
        "source": "download",
        "createdAt": "2023-01-01T00:00:00Z",
        "droidless": "0.0.0",
    })
    .to_string()
}

/// The host directory a container binds at `target`.
fn bound(command: &Command, target: &str) -> PathBuf {
    let suffix = format!(",target={target}");
    command
        .args
        .iter()
        .find_map(|arg| arg.strip_prefix("type=bind,source="))
        .and_then(|rest| rest.strip_suffix(suffix.as_str()))
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// A home with no SDK and no JDK, the upload key and its password in the environment.
fn docker_home() -> Home {
    let home = Home::new(&[]);
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    home.with_env("DROIDLESS_UPLOAD_KEYSTORE", &STANDARD.encode(KEYSTORE))
        .with_env("DROIDLESS_UPLOAD_KEYSTORE_PASSWORD", PASSWORD)
}

/// What Docker answers for a whole `run --docker`: the build container writes an unsigned bundle
/// with version code `code`, the sign container signs it.
fn docker_run(code: u32) -> ScriptedProcessRunner {
    docker_run_after(ScriptedProcessRunner::new().then(exit(0, b"linux\n")), code)
}

/// As [`docker_run`], once `runner` has answered the build stage's `docker version` and what
/// comes before droidless's image.
fn docker_run_after(runner: ScriptedProcessRunner, code: u32) -> ScriptedProcessRunner {
    runner
        // build: droidless's image, the pack and its manifest, root, the container.
        .then(exit(0, recipe().as_bytes()))
        .then(exit(0, b"[]"))
        .then(exit(0, pack_manifest().as_bytes()))
        .then(exit(0, ROOTFUL.as_bytes()))
        .then_doing(
            exit(0, b""),
            Box::new(move |command| {
                let file = bound(command, "/work")
                    .join("app/build/outputs/bundle/release/app-release.aab");
                std::fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))?;
                std::fs::write(file, unsigned(code).bytes())
            }),
        )
        // sign: the daemon, where it is, droidless's image, root, the container.
        .then(exit(0, b"linux\n"))
        .then(exit(0, LOCAL.as_bytes()))
        .then(exit(0, recipe().as_bytes()))
        .then(exit(0, ROOTFUL.as_bytes()))
        .then_doing(
            exit(
                0,
                format!("{}droidless-sigalg: SHA256withRSA\n", pem()).as_bytes(),
            ),
            Box::new(move |command| {
                unsigned(code)
                    .signed(&der())
                    .write(&bound(command, "/out").join("app.aab"))
                    .map_err(|e| std::io::Error::other(e.to_string()))
            }),
        )
}

/// What each `docker run` ran: the command after the image.
fn containers(home: &Home) -> Vec<String> {
    home.runner
        .ran()
        .iter()
        .filter(|command| command.args.first().is_some_and(|arg| arg == "run"))
        .filter_map(|command| {
            let at = command
                .args
                .iter()
                .position(|arg| arg.starts_with("droidless:"))?;
            Some(command.args[at + 1].clone())
        })
        .collect()
}

/// The `docker run` of the sign container, the one droidless names `droidless-sign-…`.
fn sign_container(home: &Home) -> Command {
    home.runner
        .ran()
        .into_iter()
        .find(|command| {
            command.args.first().is_some_and(|arg| arg == "run")
                && command
                    .args
                    .iter()
                    .any(|arg| arg.starts_with("droidless-sign-"))
        })
        .unwrap()
}

/// Fails when the sign container holds the upload key anywhere but on its stdin: the password or
/// any 8-byte run of the keystore, raw or in base64, in an argument or the environment, or an `-e`
/// naming a password.
fn assert_no_secret_outside_stdin(container: &Command) {
    let found = secrets_outside_stdin(container, &[PASSWORD.as_bytes()], KEYSTORE);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn run_docker_builds_and_signs_in_containers_and_uploads_from_the_host_when_given_no_range() {
    // Arrange
    let home = docker_home().with_play().with_runner(docker_run(42));
    let project = project(&home, "package: com.example.app\nbuild: 42\n");
    script_upload(&home, &sha256_hex(&signed(42)));
    // Act
    let ran = run(&home, &project, &["--docker"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(containers(&home), ["cat", "./gradlew", "sh"]);
    assert_no_secret_outside_stdin(&sign_container(&home));
    let ran_commands = home.runner.ran();
    assert!(
        ran_commands
            .iter()
            .all(|command| command.program == "docker")
    );
    let calls = home.calls();
    assert_eq!(calls.len(), 5, "{calls:?}");
    assert!(calls.last().unwrap().ends_with(COMMIT), "{calls:?}");
    let document = ran.json();
    assert_eq!(stages(&document), ALL);
    assert_eq!(document["stages"][1]["docker"]["image"], own_tag().as_str());
    assert_eq!(document["stages"][3]["docker"]["image"], own_tag().as_str());
    assert_eq!(document["upload"]["sha256"], sha256_hex(&signed(42)));
    assert_eq!(document["upload"]["committed"], true);
}

#[test]
fn run_docker_dry_run_needs_no_host_jdk_when_docker_and_a_pack_exist() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.config(&format!(
        "secrets:\n  backend: {}\n",
        system_adapter(Os::current()).label()
    ));
    home.system_with(&[
        "DROIDLESS_UPLOAD_KEYSTORE",
        "DROIDLESS_UPLOAD_KEYSTORE_PASSWORD",
    ]);
    let home = home.with_runner(
        ScriptedProcessRunner::new()
            .then(exit(0, b"linux\n"))
            .then(exit(0, recipe().as_bytes()))
            .then(exit(0, b"[]"))
            .then(exit(0, pack_manifest().as_bytes()))
            .then(exit(0, b"linux\n"))
            .then(exit(0, LOCAL.as_bytes()))
            .then(exit(0, recipe().as_bytes())),
    );
    let project = project(&home, "package: com.example.app\n");
    // Act
    let ran = run(&home, &project, &["--docker", "--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let document = ran.json();
    assert_eq!(stages(&document), ALL);
    let build = &document["stages"][1];
    assert_eq!(build["sdk"], Value::Null);
    assert_eq!(build["jdk"], Value::Null);
    assert_eq!(build["docker"]["image"], own_tag().as_str());
    let sign = &document["stages"][3];
    assert_eq!(sign["jdk"], Value::Null);
    assert_eq!(sign["docker"]["image"], own_tag().as_str());
    assert_eq!(sign["docker"]["present"], true);
    assert_eq!(sign["passwordHeld"], true);
    assert_eq!(containers(&home), ["cat"]);
    assert!(home.transport.sent().is_empty());
    assert_eq!(home.system.gets(), 0);
    assert!(!project.join(".droidless").exists());
}

#[test]
fn run_docker_is_exit_2_naming_wsl_before_reading_anything_when_the_platform_is_windows() {
    // Arrange
    let home = docker_home();
    // Not YAML: a run that read droidless.yml would fail in the config stage.
    let project = project(&home, "package: [\n");
    let mut seams = home.seams();
    seams.platform = Platform {
        os: Os::Windows,
        arch: Arch::X86_64,
    };
    let path = shown(&project);
    // Act
    let ran = home.run_seams(&["run", "--docker", "--project", &path], false, "", seams);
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

/// The checks that Docker runs amd64 programs: the `docker run`s of `true`.
fn probes(home: &Home) -> Vec<Command> {
    home.runner
        .ran()
        .into_iter()
        .filter(|command| {
            command.args.first().is_some_and(|arg| arg == "run")
                && command.args.last().is_some_and(|arg| arg == "true")
        })
        .collect()
}

#[test]
fn run_docker_is_exit_2_naming_binfmt_before_any_image_when_amd64_cannot_exec() {
    // Arrange
    let home = docker_home().with_runner(
        ScriptedProcessRunner::new()
            .then(exit(0, b"linux\n"))
            .then(Output {
                status: 255,
                stdout: Default::default(),
                stderr: b"exec /usr/bin/true: exec format error\n".to_vec().into(),
            })
            .then(exit(1, b""))
            .then(exit(1, b"")),
    );
    let project = project(&home, "package: com.example.app\nbuild: 42\n");
    let path = shown(&project);
    // Act
    let ran = home.run_seams(
        &["run", "--docker", "--project", &path],
        false,
        "",
        on_linux_arm64(&home),
    );
    // Assert
    assert_eq!(ran.code, 2, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[run] this system's docker cannot run linux/amd64 programs (exec format error) — \
             install amd64 emulation for docker with binfmt"
        ),
        "{}",
        ran.messages
    );
    assert_eq!(home.runner.ran().len(), 2);
    assert_eq!(probes(&home).len(), 1);
}

#[test]
fn run_docker_builds_when_the_platform_is_linux_arm64() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(exit(0, b"linux\n"))
        .then(exit(0, b""));
    let home = docker_home()
        .with_play()
        .with_runner(docker_run_after(runner, 42));
    let project = project(&home, "package: com.example.app\nbuild: 42\n");
    script_upload(&home, &sha256_hex(&signed(42)));
    let path = shown(&project);
    // Act
    let ran = home.run_seams(
        &["run", "--docker", "--project", &path],
        false,
        "",
        on_linux_arm64(&home),
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(containers(&home), ["cat", "./gradlew", "sh"]);
    assert_no_secret_outside_stdin(&sign_container(&home));
    // Once for the whole run, before the build stage's image.
    let probes = probes(&home);
    assert_eq!(probes.len(), 1);
    assert_eq!(probes[0].args, home.runner.ran()[1].args);
}

/// A Tauri app whose CLI is in `node_modules` and whose Gradle project `tauri android init` makes.
#[cfg(unix)]
const TAURI_APP: &[(&str, &[u8])] = &[
    (
        "droidless.yml",
        b"type: tauri\npackage: com.example.app\nbuild: 42\n",
    ),
    (
        "package.json",
        br#"{"devDependencies": {"@tauri-apps/cli": "^2"}}"#,
    ),
    ("package-lock.json", b"{}\n"),
    ("src-tauri/Cargo.toml", b"[package]\nname = \"app\"\n"),
];

/// Where Tauri's Gradle writes the universal release bundle, under the project.
#[cfg(unix)]
const TAURI_OUTPUT: &str =
    "src-tauri/gen/android/app/build/outputs/bundle/universalRelease/app-universal-release.aab";

/// The recipe label of droidless's JDK 17 image of `kit`.
#[cfg(unix)]
fn kit_recipe(kit: droidless_sdk::Kit) -> String {
    format!("{}\n", droidless_sdk::image_recipe(17, kit).unwrap())
}

/// `runner`, then a daemon that answers, droidless's Tauri kit with the images under it, a pack
/// holding what a Tauri app needs, and root.
#[cfg(unix)]
fn tauri_kit_ready(runner: ScriptedProcessRunner) -> ScriptedProcessRunner {
    use droidless_sdk::Kit;
    let pins = droidless_testkit::tools_pins().unwrap();
    let pack = json!({
        "packages": [
            "platforms;android-36",
            format!("build-tools;{}", pins.build_tools),
            format!("ndk;{}", pins.ndk),
        ],
        "source": "download",
        "createdAt": "2023-01-01T00:00:00Z",
        "droidless": "0.0.0",
    })
    .to_string();
    runner
        .then(exit(0, b"linux\n"))
        .then(exit(0, kit_recipe(Kit::Base).as_bytes()))
        .then(exit(0, kit_recipe(Kit::Node).as_bytes()))
        .then(exit(0, kit_recipe(Kit::NodeRust).as_bytes()))
        .then(exit(0, b"[]"))
        .then(exit(0, pack.as_bytes()))
        .then(exit(0, ROOTFUL.as_bytes()))
}

#[test]
#[cfg(unix)]
fn run_docker_prepares_builds_and_signs_in_containers_when_the_type_is_tauri() {
    // Arrange
    use droidless_sdk::Kit;
    let prepare = tauri_kit_ready(ScriptedProcessRunner::new().then(exit(128, b"")))
        .then(exit(0, b""))
        .then(exit(0, b""))
        .then_doing(
            exit(0, b""),
            Box::new(|command| {
                let app = bound(command, "/work")
                    .join("src-tauri")
                    .join("gen")
                    .join("android")
                    .join("app");
                std::fs::create_dir_all(&app)?;
                std::fs::write(app.join("build.gradle.kts"), BUILD_FILE)
            }),
        );
    let build = tauri_kit_ready(prepare).then(exit(128, b"")).then_doing(
        exit(0, b""),
        Box::new(|command| {
            let file = bound(command, "/work").join(TAURI_OUTPUT);
            std::fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))?;
            std::fs::write(file, unsigned(42).bytes())
        }),
    );
    let sign = build
        .then(exit(0, b"linux\n"))
        .then(exit(0, LOCAL.as_bytes()))
        .then(exit(0, recipe().as_bytes()))
        .then(exit(0, ROOTFUL.as_bytes()))
        .then_doing(
            exit(
                0,
                format!("{}droidless-sigalg: SHA256withRSA\n", pem()).as_bytes(),
            ),
            Box::new(|command| {
                unsigned(42)
                    .signed(&der())
                    .write(&bound(command, "/out").join("app.aab"))
                    .map_err(|e| std::io::Error::other(e.to_string()))
            }),
        );
    let home = docker_home().with_runner(sign);
    let project = home.project(TAURI_APP);
    // Act
    let ran = run(&home, &project, &["--docker", "--to", "sign"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let tauri = "/work/node_modules/.bin/tauri";
    assert_eq!(
        containers(&home),
        ["cat", "rustup", "npm", tauri, "cat", tauri, "sh"]
    );
    let kit = droidless_sdk::Docker::image_tag(
        env!("CARGO_PKG_VERSION"),
        17,
        Kit::NodeRust,
        kit_recipe(Kit::NodeRust).trim(),
    );
    let runs: Vec<Command> = home
        .runner
        .ran()
        .into_iter()
        .filter(|command| command.args.first().is_some_and(|arg| arg == "run"))
        .collect();
    for container in &runs[..6] {
        assert!(container.args.contains(&kit), "{:?}", container.args);
    }
    // The sign container runs droidless's base image, never the project's kit.
    let signer = sign_container(&home);
    assert!(signer.args.contains(&own_tag()), "{:?}", signer.args);
    assert!(!signer.args.contains(&kit));
    assert_no_secret_outside_stdin(&signer);
    assert!(
        home.runner
            .ran()
            .iter()
            .all(|command| command.program == "docker" || command.program == "git"),
        "{:?}",
        home.runner.ran()
    );
    let document = ran.json();
    assert_eq!(stages(&document), ["prepare", "build", "check", "sign"]);
    assert_eq!(document["stages"][1]["docker"]["image"], kit.as_str());
    assert_eq!(document["stages"][3]["docker"]["image"], own_tag().as_str());
}
