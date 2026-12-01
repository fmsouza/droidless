use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use droidless_build::{BuildDir, FileRecord, StageName, StageRecord};
use droidless_core::{Arch, Command, Os, Output, Platform};
use droidless_secrets::system_adapter;
use droidless_testkit::{
    BundleFixture, KeyAlgorithm, ManifestFixture, ScriptedProcessRunner, sha256_hex,
    x509_certificate,
};
use serde_json::{Value, json};

use crate::home::{Home, Ran};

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
fn run_is_exit_64_before_any_stage_when_config_is_given() {
    // Arrange
    let home = home();
    let project = project(&home, "package: com.example.app\n");
    let overlay = home.file("overlay.yml", "package: com.example.app\n");
    let file = shown(&overlay);
    // Act
    let ran = run(&home, &project, &["--config", &file]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains("[usage] overlays are not read yet"),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
    assert!(!project.join(".droidless").exists());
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
        line.ends_with("; then run droidless run --from sign"),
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
        ran.messages.contains(
            "[build] gradle failed with exit 1 — read its output above, fix the build, then run \
             droidless run --from build\n"
        ),
        "{}",
        ran.messages
    );
    assert_eq!(ran.messages.matches("droidless run --from").count(), 1);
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
