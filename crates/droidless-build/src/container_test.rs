use std::path::{Path, PathBuf};
use std::time::Duration;

use droidless_core::{Arch, Command, Env, Os, Output, Platform, Stage, Streams, child_env, fs};
use droidless_sdk::Docker;
use droidless_testkit::ScriptedProcessRunner;
use tempfile::TempDir;

use super::*;

const IMAGE: &str = "droidless:0.0.0-jdk17-0123456789ab";
const LINUX: Platform = Platform {
    os: Os::Linux,
    arch: Arch::X86_64,
};
const LINUX_ARM: Platform = Platform {
    os: Os::Linux,
    arch: Arch::Aarch64,
};

fn output(status: i32, stderr: &str) -> Output {
    Output {
        status,
        stdout: Vec::new().into(),
        stderr: stderr.as_bytes().to_vec().into(),
    }
}

/// A runner whose daemon answers `docker version`, then each of `answers` in turn.
fn runner(answers: Vec<Output>) -> ScriptedProcessRunner {
    answers.into_iter().fold(
        ScriptedProcessRunner::new().then(output(0, "")),
        ScriptedProcessRunner::then,
    )
}

/// A project named `name` under `dir`, with a Gradle wrapper and the init script where the build
/// stage writes it; the canonical project and script.
fn project(dir: &TempDir, name: &str) -> (PathBuf, PathBuf) {
    let root = dir.path().join(name);
    let partial = root.join(".droidless").join("build").join("build.partial");
    std::fs::create_dir_all(&partial).unwrap();
    std::fs::write(root.join("gradlew"), b"#!/bin/sh\n").unwrap();
    std::fs::write(partial.join("droidless.init.gradle"), b"").unwrap();
    let root = fs::canonicalize(&root).unwrap();
    let script = root
        .join(".droidless")
        .join("build")
        .join("build.partial")
        .join("droidless.init.gradle");
    (root, script)
}

fn container<'a>(
    project: &'a Path,
    script: &'a Path,
    user: Option<(u32, u32)>,
) -> BuildContainer<'a> {
    BuildContainer {
        image: IMAGE,
        project,
        module: "app",
        variant: "release",
        init_script: script,
        user,
    }
}

fn command(project: &Path, script: &Path, user: Option<(u32, u32)>) -> Command {
    let runner = runner(Vec::new());
    let docker = Docker::require(&runner, LINUX).unwrap();
    build_container_command(&docker, &container(project, script, user)).unwrap()
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn build_container_mounts_the_pack_read_only_with_both_sdk_variables_when_a_pack_exists() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let (project, script) = project(&dir, "project");
    // Act
    let command = command(&project, &script, None);
    // Assert
    assert_eq!(command.program, "docker");
    let mut want = strings(&[
        "run",
        "--rm",
        "--init",
        "--platform",
        "linux/amd64",
        "--network",
        "bridge",
        "--mount",
    ]);
    want.push(format!(
        "type=bind,source={},target=/work",
        project.display()
    ));
    want.extend(strings(&[
        "-w",
        "/work",
        "-v",
        "droidless-sdk:/opt/android-sdk:ro",
        "-v",
        "droidless-gradle:/gradle",
        "-e",
        "ANDROID_HOME=/opt/android-sdk",
        "-e",
        "ANDROID_SDK_ROOT=/opt/android-sdk",
        "-e",
        "GRADLE_USER_HOME=/gradle",
        "-e",
        "HOME=/tmp",
        IMAGE,
        "./gradlew",
        "--no-daemon",
        "--init-script",
        "/work/.droidless/build/build.partial/droidless.init.gradle",
        "--console=plain",
        "-Pandroid.builder.sdkDownload=false",
        ":app:bundleRelease",
    ]));
    assert_eq!(command.args, want);
    assert_eq!(command.streams, Streams::Stderr);
    assert!(command.env.is_empty(), "{:?}", command.env);
    assert!(command.secret_env.is_empty());
    assert!(command.stdin.is_none());
    assert!(command.cwd.is_none());
}

#[test]
fn build_container_runs_as_the_given_ids_when_a_user_is_given() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let (project, script) = project(&dir, "project");
    // Act
    let command = command(&project, &script, Some((1234, 5678)));
    // Assert
    let at = command.args.iter().position(|arg| arg == IMAGE).unwrap();
    assert_eq!(command.args[at - 2..at], strings(&["--user", "1234:5678"]));
}

#[test]
fn build_container_never_sees_a_custom_upload_key_name_when_it_is_exported() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let (project, script) = project(&dir, "project");
    let parent = Env::from_pairs([
        ("PATH", "/usr/bin"),
        ("DOCKER_HOST", "unix:///var/run/docker.sock"),
        ("MY_KEY", "a2V5c3RvcmUgYnl0ZXM="),
        ("MY_KEY_PASSWORD", "hunter2-upload"),
        ("DROIDLESS_UPLOAD_KEYSTORE", "ZHJvaWRsZXNz"),
        ("DROIDLESS_UPLOAD_KEY_PASSWORD", "hunter2-default"),
        ("DROIDLESS_SERVICE_ACCOUNT", "{\"private_key\": \"k\"}"),
        ("GOOGLE_APPLICATION_CREDENTIALS", "/home/me/key.json"),
        ("ANDROID_HOME", "/home/me/sdk"),
        ("JAVA_HOME", "/home/me/jdk"),
    ]);
    // Act
    let command = command(&project, &script, None);
    let env = child_env(&parent, &command);
    // Assert
    let names: Vec<&str> = env.iter().map(|(name, _)| name.as_str()).collect();
    for name in [
        "MY_KEY",
        "MY_KEY_PASSWORD",
        "DROIDLESS_UPLOAD_KEYSTORE",
        "DROIDLESS_UPLOAD_KEY_PASSWORD",
        "DROIDLESS_SERVICE_ACCOUNT",
        "GOOGLE_APPLICATION_CREDENTIALS",
        "ANDROID_HOME",
        "JAVA_HOME",
    ] {
        assert!(!names.contains(&name), "{name} reached docker");
    }
    for secret in [
        "a2V5c3RvcmUgYnl0ZXM=",
        "hunter2",
        "ZHJvaWRsZXNz",
        "private_key",
    ] {
        assert!(
            !command.args.iter().any(|arg| arg.contains(secret)),
            "a secret reached docker's arguments"
        );
        assert!(
            !env.iter().any(|(_, value)| value.contains(secret)),
            "a secret reached docker's environment"
        );
    }
    assert!(names.contains(&"PATH"), "{names:?}");
    assert!(names.contains(&"DOCKER_HOST"), "{names:?}");
}

#[test]
fn build_container_is_exit_2_when_a_host_path_holds_a_comma() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let (project, script) = project(&dir, "my,app");
    let runner = runner(Vec::new());
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let error = build_container_command(&docker, &container(&project, &script, None)).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 2);
    assert_eq!(
        error.to_string(),
        format!(
            "[run] {} cannot be mounted by docker — move the project",
            project.display()
        )
    );
}

#[test]
#[cfg(unix)]
fn build_container_binds_the_project_when_its_path_holds_a_colon() {
    // Arrange: Windows names no file with a `:`.
    let dir = TempDir::new().unwrap();
    let (project, script) = project(&dir, "my:app");
    // Act
    let command = command(&project, &script, None);
    // Assert
    assert!(
        command.args.contains(&format!(
            "type=bind,source={},target=/work",
            project.display()
        )),
        "{:?}",
        command.args
    );
}

#[test]
fn build_container_is_exit_12_when_the_project_has_no_wrapper() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let (project, script) = project(&dir, "project");
    std::fs::remove_file(project.join("gradlew")).unwrap();
    let runner = runner(Vec::new());
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let error = build_container_command(&docker, &container(&project, &script, None)).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 12);
    assert_eq!(
        error.to_string(),
        format!(
            "[build] {} has no Gradle wrapper (gradlew) — add one with gradle wrapper",
            project.display()
        )
    );
}

#[test]
fn build_container_failed_is_gradle_s_failure_without_a_probe_when_the_host_is_x86_64() {
    // Arrange
    let runner = runner(Vec::new());
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let error = build_container_failed(&docker, IMAGE, 1, LINUX);
    // Assert
    assert_eq!(error.exit_code(), 12);
    assert_eq!(error.cause(), "gradle failed with exit 1");
    assert_eq!(runner.ran().len(), 1);
}

#[test]
fn build_container_failed_is_exit_2_naming_binfmt_when_amd64_cannot_exec() {
    // Arrange
    let runner = runner(vec![output(255, "exec /usr/bin/true: exec format error\n")]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let error = build_container_failed(&docker, IMAGE, 1, LINUX_ARM);
    // Assert
    assert_eq!(error.stage(), Stage::Run);
    assert_eq!(error.exit_code(), 2);
    assert!(
        error.fix().unwrap_or_default().contains("binfmt"),
        "{error}"
    );
    assert_eq!(error.to_string().matches(" — ").count(), 1, "{error}");
    let ran = runner.ran();
    assert_eq!(ran.len(), 2);
    assert_eq!(
        ran[1].args,
        strings(&[
            "run",
            "--rm",
            "--pull",
            "never",
            "--platform",
            "linux/amd64",
            "--network",
            "none",
            IMAGE,
            "true",
        ])
    );
    assert_eq!(ran[1].streams, Streams::Captured);
    assert_eq!(ran[1].timeout, Some(Duration::from_secs(120)));
}

#[test]
fn build_container_failed_is_gradle_s_failure_when_amd64_runs_on_an_arm_host() {
    // Arrange
    let runner = runner(vec![output(0, "")]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let error = build_container_failed(&docker, IMAGE, 1, LINUX_ARM);
    // Assert
    assert_eq!(error.exit_code(), 12);
    assert_eq!(error.cause(), "gradle failed with exit 1");
    assert_eq!(runner.ran().len(), 2);
}

#[test]
fn build_container_failed_is_exit_2_when_docker_cannot_start_the_container() {
    // Arrange
    let runner = runner(Vec::new());
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let error = build_container_failed(&docker, IMAGE, 125, LINUX_ARM);
    // Assert
    assert_eq!(
        error.to_string(),
        "[run] docker could not start the build container (exit 125) — read docker's output \
         above, then run it again"
    );
    assert_eq!(error.exit_code(), 2);
    assert_eq!(runner.ran().len(), 1);
}

#[test]
fn build_container_failed_runs_no_probe_when_the_host_is_macos_on_arm() {
    // Arrange
    let runner = runner(Vec::new());
    let docker = Docker::require(&runner, LINUX).unwrap();
    let macos = Platform {
        os: Os::Macos,
        arch: Arch::Aarch64,
    };
    // Act
    let error = build_container_failed(&docker, IMAGE, 1, macos);
    // Assert
    assert_eq!(error.cause(), "gradle failed with exit 1");
    assert_eq!(runner.ran().len(), 1);
}

#[test]
fn build_container_failed_is_exit_12_naming_chmod_when_gradlew_cannot_be_executed() {
    // Arrange
    let runner = runner(Vec::new());
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let error = build_container_failed(&docker, IMAGE, 126, LINUX_ARM);
    // Assert
    assert_eq!(error.exit_code(), 12);
    assert_eq!(
        error.to_string(),
        "[build] the build container could not run ./gradlew (exit 126) — check that gradlew can \
         run (chmod +x gradlew), then run droidless run --from build"
    );
    assert_eq!(error.to_string().matches(" — ").count(), 1);
    assert_eq!(runner.ran().len(), 1);
}
