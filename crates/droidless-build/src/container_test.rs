use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use droidless_artifact::{Certificate, read_bundle};
use droidless_core::{
    Arch, Command, Env, Os, OsRandom, Output, Platform, Secret, Stage, Streams,
    SystemProcessRunner, child_env, fs,
};
use droidless_sdk::{Docker, Kit};
use droidless_sign::UploadKey;
use droidless_testkit::{
    BundleFixture, KeyAlgorithm, ManifestFixture, ScriptedProcessRunner, secrets_outside_stdin,
    x509_certificate,
};
use tempfile::TempDir;

use super::*;
use crate::{StageName, Tool};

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

/// An exit with `stdout` printed.
fn output_with(status: i32, stdout: &str) -> Output {
    Output {
        status,
        stdout: stdout.as_bytes().to_vec().into(),
        stderr: Vec::new().into(),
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

/// The build container's `docker run` for `project`'s release bundle of `app`, as `build --docker`
/// makes it (D9): [`gradle_step`] in a base container of `image`, droidless's own when `own_image`,
/// the pack mounted.
fn gradle_container(
    project: &Path,
    script: &Path,
    image: &str,
    own_image: bool,
    user: Option<(u32, u32)>,
) -> Result<Command> {
    let runner = runner(Vec::new());
    let docker = Docker::require(&runner, LINUX).unwrap();
    let step = gradle_step(project, project, "app", "release", script, &[])?;
    let container = ToolContainer {
        image,
        own_image,
        kit: Kit::Base,
        root: project,
        user,
        recipe: "",
        node_modules: None,
        gradle_init_d: None,
        ndk: None,
        pack: true,
    };
    tool_container_command(&docker, &container, &step.tool)
}

fn command(project: &Path, script: &Path, user: Option<(u32, u32)>) -> Command {
    gradle_container(project, script, IMAGE, false, user).unwrap()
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
fn gradle_container_passes_env_by_name_only_when_the_project_sets_env() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let (project, script) = project(&dir, "project");
    let runner = runner(Vec::new());
    let docker = Docker::require(&runner, LINUX).unwrap();
    let env = vec![("SENTRY_DISABLE_AUTO_UPLOAD".to_owned(), "true".to_owned())];
    let step = gradle_step(&project, &project, "app", "release", &script, &env).unwrap();
    let tool = ToolContainer {
        image: IMAGE,
        own_image: false,
        kit: Kit::Base,
        root: &project,
        user: None,
        recipe: "",
        node_modules: None,
        gradle_init_d: None,
        ndk: None,
        pack: true,
    };
    // Act
    let command = tool_container_command(&docker, &tool, &step.tool).unwrap();
    // Assert
    let at = command
        .args
        .iter()
        .position(|arg| arg == "SENTRY_DISABLE_AUTO_UPLOAD")
        .expect("the name is an argument");
    assert_eq!(command.args[at - 1], "-e");
    assert!(command.args.iter().all(|arg| !arg.contains("true")));
    assert!(
        command
            .env
            .iter()
            .any(|(name, value)| name == "SENTRY_DISABLE_AUTO_UPLOAD" && value == "true"),
        "{:?}",
        command.env
    );
}

#[test]
fn gradle_container_puts_env_before_droidlesss_own_variables_when_the_project_sets_env() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let (project, script) = project(&dir, "project");
    let runner = runner(Vec::new());
    let docker = Docker::require(&runner, LINUX).unwrap();
    let env = vec![("FLAVOR".to_owned(), "store".to_owned())];
    let step = gradle_step(&project, &project, "app", "release", &script, &env).unwrap();
    let tool = ToolContainer {
        image: IMAGE,
        own_image: false,
        kit: Kit::Base,
        root: &project,
        user: None,
        recipe: "",
        node_modules: None,
        gradle_init_d: None,
        ndk: None,
        pack: true,
    };
    // Act
    let command = tool_container_command(&docker, &tool, &step.tool).unwrap();
    // Assert
    let at = |name: &str| command.args.iter().position(|arg| arg == name).unwrap();
    assert!(at("FLAVOR") < at("ANDROID_HOME=/opt/android-sdk"));
    assert!(at("FLAVOR") < at("GRADLE_USER_HOME=/gradle"));
    assert!(at("FLAVOR") < at("HOME=/tmp"));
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
fn build_container_runs_only_an_image_that_is_here_when_the_image_is_droidless_own() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let (project, script) = project(&dir, "project");
    // Act
    let command = gradle_container(&project, &script, IMAGE, true, None).unwrap();
    // Assert
    assert_eq!(
        command.args[..5],
        strings(&["run", "--rm", "--init", "--pull", "never"])
    );
    assert_eq!(
        command.args.iter().filter(|arg| *arg == "--pull").count(),
        1
    );
    let image = command.args.iter().position(|arg| arg == IMAGE).unwrap();
    assert_eq!(command.args[image + 1], "./gradlew");
}

#[test]
fn build_container_may_pull_when_the_image_is_the_projects_own() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let (project, script) = project(&dir, "project");
    // Act
    let command =
        gradle_container(&project, &script, "ghcr.io/example/android:1", false, None).unwrap();
    // Assert
    assert!(
        command
            .args
            .contains(&"ghcr.io/example/android:1".to_owned())
    );
    assert!(
        !command.args.contains(&"--pull".to_owned()),
        "{:?}",
        command.args
    );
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
    // Act
    let error = gradle_container(&project, &script, IMAGE, false, None).unwrap_err();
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
    // Act
    let error = gradle_container(&project, &script, IMAGE, false, None).unwrap_err();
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
fn build_container_failed_is_exit_2_naming_file_sharing_when_the_container_sees_no_wrapper() {
    // Arrange
    let runner = runner(Vec::new());
    let docker = Docker::require(&runner, LINUX).unwrap();
    let macos = Platform {
        os: Os::Macos,
        arch: Arch::Aarch64,
    };
    // Act
    let error = build_container_failed(&docker, IMAGE, 127, macos);
    // Assert
    assert_eq!(
        error.to_string(),
        "[run] the build container found no ./gradlew to run (exit 127) — check that docker \
         shares the project's directory with its virtual machine (colima shares only your home \
         directory by default), then run droidless run --from build"
    );
    assert_eq!(error.exit_code(), 2);
    assert_eq!(runner.ran().len(), 1);
}

#[test]
fn build_container_failed_names_no_virtual_machine_when_the_host_is_linux() {
    // Arrange
    let runner = runner(Vec::new());
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let error = build_container_failed(&docker, IMAGE, 127, LINUX_ARM);
    // Assert
    assert_eq!(
        error.to_string(),
        "[run] the build container found no ./gradlew to run (exit 127) — the image has no \
         /bin/sh for gradlew's shebang, or the project directory is not visible to docker; check \
         both, then run droidless run --from build"
    );
    assert!(!error.to_string().contains("virtual machine"), "{error}");
    assert_eq!(error.exit_code(), 2);
    assert_eq!(runner.ran().len(), 1);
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

// Tool containers (M8 D15, D17): a prepare's or a build's steps in the type's kit.

const RECIPE: &str = "a1b2c3d4e5f6";

/// A tool run in `dir`, relative to the root.
fn tool(program: &str, args: &[&str], dir: &str, env: &[(&str, &str)]) -> Tool {
    Tool {
        program: program.to_owned(),
        args: strings(args),
        dir: dir
            .split('/')
            .fold(PathBuf::new(), |path, part| path.join(part)),
        env: env
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        capture: false,
    }
}

/// A container of `kit` at `root`, droidless's image, no user, nothing laid over.
fn tool_container(root: &Path, kit: Kit) -> ToolContainer<'_> {
    ToolContainer {
        image: IMAGE,
        own_image: false,
        kit,
        root,
        user: None,
        recipe: RECIPE,
        node_modules: None,
        gradle_init_d: None,
        ndk: None,
        pack: false,
    }
}

fn tool_command(container: &ToolContainer<'_>, tool: &Tool) -> Command {
    let runner = runner(Vec::new());
    let docker = Docker::require(&runner, LINUX).unwrap();
    tool_container_command(&docker, container, tool).unwrap()
}

/// A canonical directory `name` under `dir`.
fn root(dir: &TempDir, name: &str) -> PathBuf {
    let root = dir.path().join(name);
    std::fs::create_dir_all(&root).unwrap();
    fs::canonicalize(&root).unwrap()
}

/// Whether `args` hold `first` followed by `second`.
fn has_pair(args: &[String], first: &str, second: &str) -> bool {
    args.windows(2)
        .any(|pair| pair[0] == first && pair[1] == second)
}

/// The `--mount` values of `args` that bind a path read-only.
fn read_only_binds(args: &[String]) -> Vec<&str> {
    args.windows(2)
        .filter(|pair| pair[0] == "--mount" && pair[1].ends_with(",readonly"))
        .map(|pair| pair[1].as_str())
        .filter(|mount| mount.contains("target=/work"))
        .collect()
}

#[test]
fn tool_container_binds_git_read_only_when_the_root_holds_a_git_directory() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let root = root(&dir, "repo");
    std::fs::create_dir_all(root.join(".git/hooks")).unwrap();
    let install = tool("npm", &["ci"], ".", &[]);
    // Act
    let command = tool_command(&tool_container(&root, Kit::Node), &install);
    // Assert
    let git = format!(
        "type=bind,source={},target=/work/.git,readonly",
        root.join(".git").display()
    );
    assert_eq!(read_only_binds(&command.args), [git.as_str()]);
    let work = command
        .args
        .iter()
        .position(|arg| arg.ends_with("target=/work"));
    let bound = command.args.iter().position(|arg| *arg == git);
    assert!(work < bound, "{:?}", command.args);
}

#[test]
fn tool_container_binds_git_read_only_when_the_root_holds_a_gitfile() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let root = root(&dir, "worktree");
    std::fs::write(root.join(".git"), "gitdir: /elsewhere/.git/worktrees/w\n").unwrap();
    let install = tool("npm", &["ci"], ".", &[]);
    // Act
    let command = tool_command(&tool_container(&root, Kit::Node), &install);
    // Assert
    let git = format!(
        "type=bind,source={},target=/work/.git,readonly",
        root.join(".git").display()
    );
    assert_eq!(read_only_binds(&command.args), [git.as_str()]);
}

#[cfg(unix)]
#[test]
fn tool_container_binds_gits_target_read_only_when_git_links_inside_the_root() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let root = root(&dir, "repo");
    std::fs::create_dir_all(root.join("meta/git")).unwrap();
    std::os::unix::fs::symlink("meta/git", root.join(".git")).unwrap();
    let install = tool("npm", &["ci"], ".", &[]);
    // Act
    let command = tool_command(&tool_container(&root, Kit::Node), &install);
    // Assert
    let git = format!(
        "type=bind,source={},target=/work/meta/git,readonly",
        root.join("meta/git").display()
    );
    assert_eq!(read_only_binds(&command.args), [git.as_str()]);
}

#[test]
fn tool_container_binds_no_git_when_the_root_holds_none() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let root = root(&dir, "work");
    std::fs::create_dir_all(root.join("app")).unwrap();
    let install = tool("npm", &["ci"], ".", &[]);
    // Act
    let command = tool_command(&tool_container(&root, Kit::Node), &install);
    // Assert
    assert!(
        read_only_binds(&command.args).is_empty(),
        "{:?}",
        command.args
    );
}

#[test]
fn tool_container_mounts_npm_and_runs_in_the_steps_dir_when_the_kit_is_node() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let root = root(&dir, "repo");
    let install = tool("npm", &["ci", "--no-audit"], "apps/mobile", &[]);
    // Act
    let command = tool_command(&tool_container(&root, Kit::Node), &install);
    // Assert
    assert_eq!(command.program, "docker");
    assert!(
        command
            .args
            .contains(&format!("type=bind,source={},target=/work", root.display())),
        "{:?}",
        command.args
    );
    assert!(has_pair(&command.args, "-w", "/work/apps/mobile"));
    assert!(has_pair(&command.args, "-v", "droidless-npm:/npm"));
    assert!(has_pair(&command.args, "-v", "droidless-gradle:/gradle"));
    assert!(has_pair(&command.args, "-e", "HOME=/tmp"));
    // corepack's package managers stay in the container: the npm volume is shared.
    assert!(has_pair(&command.args, "-e", "COREPACK_HOME=/tmp/corepack"));
    assert!(
        !command
            .args
            .iter()
            .any(|arg| arg.contains("droidless-cargo")
                || arg.contains("droidless-rustup")
                || arg.contains("droidless-sdk")),
        "{:?}",
        command.args
    );
    let image = command.args.iter().position(|arg| arg == IMAGE).unwrap();
    assert_eq!(
        command.args[image + 1..],
        strings(&["npm", "ci", "--no-audit"])
    );
    assert_eq!(command.args[..3], strings(&["run", "--rm", "--init"]));
    assert!(has_pair(&command.args, "--platform", "linux/amd64"));
    assert!(has_pair(&command.args, "--network", "bridge"));
    assert_eq!(command.streams, Streams::Stderr);
    assert!(command.cwd.is_none());
}

#[test]
fn tool_container_mounts_cargo_and_the_recipes_rustup_volume_when_the_kit_is_rust() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let root = root(&dir, "app");
    let ndk = tool("cargo", &["ndk", "build"], ".", &[]);
    let targets = rustup_targets_step(&["aarch64-linux-android", "x86_64-linux-android"]);
    let container = ToolContainer {
        ndk: Some("/opt/android-sdk/ndk/30.0.16248370"),
        pack: true,
        ..tool_container(&root, Kit::Rust)
    };
    // Act
    let build = tool_command(&container, &ndk);
    let add = tool_command(&container, &targets.tool);
    // Assert
    assert!(has_pair(
        &build.args,
        "-v",
        "droidless-cargo:/usr/local/cargo/registry"
    ));
    // A tool that runs the project's code never writes the shared toolchains.
    assert!(has_pair(
        &build.args,
        "-v",
        &format!("droidless-rustup-{RECIPE}:/usr/local/rustup:ro")
    ));
    assert!(has_pair(
        &add.args,
        "-v",
        &format!("droidless-rustup-{RECIPE}:/usr/local/rustup")
    ));
    assert!(!build.args.iter().any(|arg| arg.contains("droidless-npm")));
    assert!(has_pair(
        &build.args,
        "-v",
        "droidless-sdk:/opt/android-sdk:ro"
    ));
    assert!(has_pair(&build.args, "-e", "ANDROID_HOME=/opt/android-sdk"));
    assert!(has_pair(
        &build.args,
        "-e",
        "ANDROID_NDK_HOME=/opt/android-sdk/ndk/30.0.16248370"
    ));
    assert!(has_pair(
        &build.args,
        "-e",
        "NDK_HOME=/opt/android-sdk/ndk/30.0.16248370"
    ));
    assert_eq!(targets.what, "rustup target add");
    let image = add.args.iter().position(|arg| arg == IMAGE).unwrap();
    assert_eq!(
        add.args[image + 1..],
        strings(&[
            "rustup",
            "target",
            "add",
            "aarch64-linux-android",
            "x86_64-linux-android"
        ])
    );
}

#[test]
fn tool_container_mounts_no_rustup_volume_when_the_image_is_the_projects_own() {
    // Arrange: an image the project names keeps its own toolchains.
    let dir = TempDir::new().unwrap();
    let root = root(&dir, "app");
    let container = ToolContainer {
        image: "ghcr.io/example/rust:1",
        recipe: "",
        ..tool_container(&root, Kit::NodeRust)
    };
    // Act
    let command = tool_command(&container, &tool("cargo", &["metadata"], ".", &[]));
    // Assert
    assert!(
        !command
            .args
            .iter()
            .any(|arg| arg.contains("droidless-rustup")),
        "{:?}",
        command.args
    );
    assert!(has_pair(
        &command.args,
        "-v",
        "droidless-cargo:/usr/local/cargo/registry"
    ));
    assert!(has_pair(&command.args, "-v", "droidless-npm:/npm"));
}

#[test]
fn tool_container_lays_a_volume_over_node_modules_when_building_in_place() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let root = root(&dir, "repo");
    let js = PathBuf::from("web");
    let container = ToolContainer {
        node_modules: Some(("droidless-node-0123456789ab", &js)),
        ..tool_container(&root, Kit::Node)
    };
    // Act
    let command = tool_command(&container, &tool("npm", &["ci"], "web", &[]));
    // Assert
    assert!(
        has_pair(
            &command.args,
            "--mount",
            "type=volume,source=droidless-node-0123456789ab,target=/work/web/node_modules"
        ),
        "{:?}",
        command.args
    );
}

#[test]
fn tool_container_has_no_node_modules_volume_when_building_a_work_copy() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let root = root(&dir, "work");
    // Act
    let command = tool_command(
        &tool_container(&root, Kit::Node),
        &tool("npm", &["ci"], ".", &[]),
    );
    // Assert
    assert!(
        !command
            .args
            .iter()
            .any(|arg| arg.contains("node_modules") || arg.contains("droidless-node")),
        "{:?}",
        command.args
    );
    assert!(!root.join("node_modules").exists());
}

#[test]
fn tool_container_creates_node_modules_on_the_host_when_a_volume_is_laid_over_it() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let root = root(&dir, "repo");
    let js = PathBuf::from("web");
    let container = ToolContainer {
        node_modules: Some(("droidless-node-0123456789ab", &js)),
        ..tool_container(&root, Kit::Node)
    };
    assert!(!root.join("web").join("node_modules").exists());
    // Act
    tool_command(&container, &tool("npm", &["ci"], "web", &[]));
    // Assert
    let made = root.join("web").join("node_modules");
    assert!(fs::is_dir(&made));
    assert!(fs::list(&made).unwrap().is_empty());
}

#[test]
fn tool_container_binds_init_d_read_only_when_the_type_is_tauri() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let root = root(&dir, "app");
    let home = crate::write_gradle_home(&dir.path().join("cache")).unwrap();
    let home = fs::canonicalize(&home).unwrap();
    let init_d = home.join("init.d");
    let container = ToolContainer {
        gradle_init_d: Some(&init_d),
        ..tool_container(&root, Kit::NodeRust)
    };
    // Act
    let command = tool_command(&container, &tool("tauri", &["android", "build"], ".", &[]));
    // Assert
    assert!(
        has_pair(
            &command.args,
            "--mount",
            &format!(
                "type=bind,source={},target=/gradle/init.d,readonly",
                init_d.display()
            )
        ),
        "{:?}",
        command.args
    );
    assert!(
        has_pair(
            &command.args,
            "--mount",
            &format!(
                "type=bind,source={},target=/gradle/gradle.properties,readonly",
                home.join("gradle.properties").display()
            )
        ),
        "{:?}",
        command.args
    );
    assert!(has_pair(&command.args, "-v", "droidless-gradle:/gradle"));
}

#[test]
fn tool_container_passes_env_but_no_secret_or_key_name_when_both_are_set() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let root = root(&dir, "app");
    let parent = Env::from_pairs([
        ("PATH", "/usr/bin"),
        ("DOCKER_HOST", "unix:///var/run/docker.sock"),
        ("MY_KEY", "a2V5c3RvcmUgYnl0ZXM="),
        ("MY_KEY_PASSWORD", "hunter2-upload"),
        ("DROIDLESS_UPLOAD_KEYSTORE", "ZHJvaWRsZXNz"),
        ("DROIDLESS_UPLOAD_KEY_PASSWORD", "hunter2-default"),
        ("DROIDLESS_SERVICE_ACCOUNT", "{\"private_key\": \"k\"}"),
        ("SENTRY_DISABLE_AUTO_UPLOAD", "false"),
    ]);
    let step = tool(
        "sh",
        &["-c", "npm run icons"],
        ".",
        &[
            ("SENTRY_DISABLE_AUTO_UPLOAD", "true"),
            ("API_BASE_URL", "https://example.test/v1"),
        ],
    );
    // Act
    let command = tool_command(&tool_container(&root, Kit::Node), &step);
    let env = child_env(&parent, &command);
    // Assert
    assert!(has_pair(&command.args, "-e", "SENTRY_DISABLE_AUTO_UPLOAD"));
    assert!(has_pair(&command.args, "-e", "API_BASE_URL"));
    assert!(
        !command
            .args
            .iter()
            .any(|arg| arg.contains("https://example.test") || arg.ends_with("=true")),
        "an env: value reached docker's arguments: {:?}",
        command.args
    );
    assert!(env.contains(&("SENTRY_DISABLE_AUTO_UPLOAD".to_owned(), "true".to_owned())));
    assert!(env.contains(&(
        "API_BASE_URL".to_owned(),
        "https://example.test/v1".to_owned()
    )));
    let names: Vec<&str> = env.iter().map(|(name, _)| name.as_str()).collect();
    for name in [
        "MY_KEY",
        "MY_KEY_PASSWORD",
        "DROIDLESS_UPLOAD_KEYSTORE",
        "DROIDLESS_UPLOAD_KEY_PASSWORD",
        "DROIDLESS_SERVICE_ACCOUNT",
    ] {
        assert!(!names.contains(&name), "{name} reached docker");
        assert!(
            !command.args.iter().any(|arg| arg.contains(name)),
            "{name} reached docker's arguments"
        );
    }
    let droidless: Vec<&str> = names
        .iter()
        .copied()
        .filter(|name| name.starts_with("DROIDLESS_"))
        .collect();
    assert_eq!(droidless, ["DROIDLESS_NO_SECRET_STORE"]);
    for secret in [
        "a2V5c3RvcmUgYnl0ZXM=",
        "hunter2",
        "ZHJvaWRsZXNz",
        "private_key",
    ] {
        assert!(!command.args.iter().any(|arg| arg.contains(secret)));
        assert!(!env.iter().any(|(_, value)| value.contains(secret)));
    }
}

#[test]
fn tool_container_is_exit_10_when_env_names_a_variable_of_the_docker_cli() {
    // Arrange: the CLI would reach another daemon.
    let dir = TempDir::new().unwrap();
    let root = root(&dir, "app");
    let runner = runner(Vec::new());
    let docker = Docker::require(&runner, LINUX).unwrap();
    let step = tool(
        "sh",
        &["-c", "true"],
        ".",
        &[("DOCKER_HOST", "tcp://elsewhere:2375")],
    );
    // Act
    let error =
        tool_container_command(&docker, &tool_container(&root, Kit::Base), &step).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(
        error.to_string(),
        "[config] env names DOCKER_HOST, which the docker CLI reads — remove it from env, or \
         leave out --docker"
    );
}

#[test]
fn tool_container_runs_only_an_image_that_is_here_when_the_image_is_droidless_own() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let root = root(&dir, "app");
    let own = ToolContainer {
        own_image: true,
        ..tool_container(&root, Kit::Node)
    };
    let theirs = ToolContainer {
        image: "ghcr.io/example/node:1",
        ..tool_container(&root, Kit::Node)
    };
    let install = tool("npm", &["ci"], ".", &[]);
    // Act
    let own = tool_command(&own, &install);
    let theirs = tool_command(&theirs, &install);
    // Assert
    assert_eq!(
        own.args[..5],
        strings(&["run", "--rm", "--init", "--pull", "never"])
    );
    assert!(
        !theirs.args.contains(&"--pull".to_owned()),
        "{:?}",
        theirs.args
    );
}

#[test]
fn tool_container_runs_the_program_by_its_container_path_when_it_is_under_the_root() {
    // Arrange: `expo` and `tauri` are named by their host path under the JS root.
    let dir = TempDir::new().unwrap();
    let root = root(&dir, "repo");
    let expo = root.join("node_modules").join(".bin").join("expo");
    let step = tool(&expo.to_string_lossy(), &["prebuild"], ".", &[]);
    // Act
    let command = tool_command(&tool_container(&root, Kit::Node), &step);
    // Assert
    let image = command.args.iter().position(|arg| arg == IMAGE).unwrap();
    assert_eq!(
        command.args[image + 1..],
        strings(&["/work/node_modules/.bin/expo", "prebuild"])
    );
}

#[test]
fn tool_container_runs_as_the_given_ids_and_captures_when_the_tool_does() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let root = root(&dir, "app");
    let container = ToolContainer {
        user: Some((1234, 5678)),
        ..tool_container(&root, Kit::Rust)
    };
    let metadata = Tool {
        capture: true,
        ..tool("cargo", &["metadata"], ".", &[])
    };
    // Act
    let command = tool_command(&container, &metadata);
    // Assert
    let at = command.args.iter().position(|arg| arg == IMAGE).unwrap();
    assert_eq!(command.args[at - 2..at], strings(&["--user", "1234:5678"]));
    assert_eq!(command.streams, Streams::Captured);
}

#[test]
fn tool_container_failed_is_exit_2_when_docker_cannot_start_the_container() {
    // Arrange / Act
    let error = tool_container_failed(StageName::Prepare, "npm ci", 125);
    // Assert
    assert_eq!(
        error.to_string(),
        "[run] docker could not start the prepare container (exit 125) — read docker's output \
         above, then run it again"
    );
    assert_eq!(error.exit_code(), 2);
}

#[test]
fn tool_container_failed_names_the_step_when_its_command_is_not_found() {
    // Arrange / Act
    let error = tool_container_failed(StageName::Prepare, "prepare.run: ./gen.sh", 127);
    // Assert
    assert_eq!(
        error.to_string(),
        "[prepare] prepare.run: ./gen.sh failed with exit 127 — read its output above, fix it, \
         then run droidless run --from prepare"
    );
}

// The sign container (M7b D11): every `docker` command is answered by the scripted runner, but
// the one test marked `#[ignore]`, which runs where `DROIDLESS_TEST_DOCKER=1`.

const PASSWORD: &str = "hunter2-store-password-0123456789";
const KEY_PASSWORD: &str = "hunter2-key-password-abcdefghijkl";
/// PKCS #12's start, then long printable runs, so a leak of the raw bytes or of their base64 is
/// text an argument could hold.
const KEYSTORE: &[u8] =
    b"\x30\x82\x0a\x1fPKCS12-FIXTURE-KEYSTORE-bytes-9f8e7d6c5b4a-zyxwvutsrqponmlkjihgfedcba-END";
const NAME: &str = "droidless-sign-4242-00112233aabbccdd";
const NOT_AFTER: &str = "2052-04-17T12:00:00Z";

fn upload_key(key_password: Option<&str>) -> UploadKey {
    UploadKey {
        keystore: Secret::new(KEYSTORE.to_vec()),
        password: Secret::from(PASSWORD.to_owned()),
        key_password: key_password.map(|password| Secret::from(password.to_owned())),
        alias: "upload".to_owned(),
        origin: "DROIDLESS_UPLOAD_KEYSTORE".to_owned(),
        entry: "DROIDLESS_UPLOAD_KEYSTORE".to_owned(),
    }
}

/// A project under `dir` with the sign stage's directory begun; the canonical project.
fn sign_project(dir: &TempDir) -> PathBuf {
    let root = dir.path().join("project");
    std::fs::create_dir_all(root.join(".droidless").join("build").join("sign.partial")).unwrap();
    fs::canonicalize(&root).unwrap()
}

fn sign_partial(project: &Path) -> PathBuf {
    project
        .join(".droidless")
        .join("build")
        .join("sign.partial")
}

fn sign_command(project: &Path, key: &UploadKey, user: Option<(u32, u32)>) -> Command {
    let runner = runner(Vec::new());
    let docker = Docker::require(&runner, LINUX).unwrap();
    sign_container_command(&docker, IMAGE, project, key, NAME, user).unwrap()
}

fn pem(der: &[u8]) -> String {
    let body = STANDARD.encode(der);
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

/// What the sign container prints for a key whose certificate is `der`: the certificate, then
/// the algorithm it chose.
fn printed(der: &[u8], sigalg: &str) -> String {
    format!("{}droidless-sigalg: {sigalg}\n", pem(der))
}

/// The host directory a sign container binds at `/out`.
fn bound_out(command: &Command) -> PathBuf {
    command
        .args
        .iter()
        .find_map(|arg| arg.strip_prefix("type=bind,source="))
        .and_then(|rest| rest.strip_suffix(",target=/out"))
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn unsigned() -> BundleFixture {
    BundleFixture::new().manifest("base", &ManifestFixture::default())
}

/// A sign container that exits 0, printing `stdout`, after writing at `/out/app.aab` the bundle
/// `signer` signed.
fn signing_container(
    runner: ScriptedProcessRunner,
    stdout: String,
    signer: Vec<u8>,
) -> ScriptedProcessRunner {
    runner.then_doing(
        Output {
            status: 0,
            stdout: stdout.into_bytes().into(),
            stderr: Vec::new().into(),
        },
        Box::new(move |command| {
            unsigned()
                .signed(&signer)
                .write(&bound_out(command).join("app.aab"))
                .map_err(|e| std::io::Error::other(e.to_string()))
        }),
    )
}

/// Fails when `command` holds `key` anywhere but on its stdin: a password or any 8-byte run of the
/// keystore, raw or in base64, in an argument or the environment, or an `-e` naming a password.
fn assert_no_secret_outside_stdin(command: &Command, key: &UploadKey) {
    let mut passwords = vec![key.password.expose()];
    passwords.extend(key.key_password.as_ref().map(Secret::expose));
    let found = secrets_outside_stdin(command, &passwords, key.keystore.expose());
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn sign_container_has_no_network_and_a_read_only_root_when_given_a_key() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let project = sign_project(&dir);
    let key = upload_key(None);
    // Act
    let command = sign_command(&project, &key, None);
    // Assert
    assert_no_secret_outside_stdin(&command, &key);
    assert_eq!(command.program, "docker");
    let mut want = strings(&[
        "run",
        "--rm",
        "-i",
        "--pull",
        "never",
        "--platform",
        "linux/amd64",
        "--name",
        NAME,
        "--network",
        "none",
        "--read-only",
        "--log-driver",
        "none",
        "--cap-drop",
        "ALL",
        "--security-opt",
        "no-new-privileges",
        "--pids-limit",
        "256",
        "-e",
        "HOME=/tmp",
        "--tmpfs",
        "/tmp:rw,noexec,nosuid,size=16m,mode=1777",
        "--mount",
    ]);
    want.push(format!(
        "type=bind,source={},target=/out",
        sign_partial(&project).display()
    ));
    want.extend(strings(&[IMAGE, "sh", "-c", SIGN_SCRIPT, "sh", "upload"]));
    assert_eq!(command.args, want);
    assert_eq!(command.streams, Streams::Captured);
    assert_eq!(command.timeout, Some(Duration::from_secs(300)));
    assert!(command.cwd.is_none());
}

#[test]
fn sign_container_runs_only_an_image_that_is_here_when_given_a_key() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let project = sign_project(&dir);
    let key = upload_key(None);
    // Act
    let command = sign_command(&project, &key, None);
    // Assert
    let at = command.args.iter().position(|arg| arg == "--pull").unwrap();
    assert_eq!(command.args[at + 1], "never");
    let image = command.args.iter().position(|arg| arg == IMAGE).unwrap();
    assert!(at < image, "{:?}", command.args);
}

#[test]
fn sign_container_is_hardened_and_named_when_given_a_key() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let project = sign_project(&dir);
    let key = upload_key(None);
    // Act
    let command = sign_command(&project, &key, None);
    // Assert
    assert_no_secret_outside_stdin(&command, &key);
    let after = |flag: &str| {
        let at = command.args.iter().position(|arg| arg == flag).unwrap();
        command.args[at + 1].clone()
    };
    assert_eq!(after("--name"), NAME);
    assert_eq!(after("--log-driver"), "none");
    assert_eq!(after("--cap-drop"), "ALL");
    assert_eq!(after("--security-opt"), "no-new-privileges");
    assert_eq!(after("--pids-limit"), "256");
    let mounts: Vec<&String> = command
        .args
        .windows(2)
        .filter(|pair| pair[0] == "--mount" || pair[0] == "-v" || pair[0] == "--volume")
        .map(|pair| &pair[1])
        .collect();
    assert_eq!(mounts.len(), 1, "{mounts:?}");
    assert!(mounts[0].ends_with(",target=/out"), "{mounts:?}");
    assert!(
        !command.args.iter().any(|arg| arg.contains("target=/in")),
        "{:?}",
        command.args
    );
    assert!(!command.args.iter().any(|arg| arg.contains("check")));
}

#[test]
fn sign_container_sends_the_key_only_on_stdin_when_given_a_key_with_a_password() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let project = sign_project(&dir);
    let key = upload_key(Some(KEY_PASSWORD));
    // Act
    let command = sign_command(&project, &key, Some((1000, 1000)));
    // Assert
    assert_no_secret_outside_stdin(&command, &key);
    let stdin = command.stdin.as_deref().unwrap();
    let want = format!(
        "{PASSWORD}\n{KEY_PASSWORD}\n{}\n",
        STANDARD.encode(KEYSTORE)
    );
    assert_eq!(stdin, want.as_bytes());
    assert!(
        format!("{command:?}").contains(&format!("Some(<{} bytes>)", want.len())),
        "{command:?}"
    );
    assert!(!format!("{command:?}").contains(PASSWORD));
}

#[test]
fn sign_container_sends_an_empty_key_password_line_when_the_key_has_none() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let project = sign_project(&dir);
    let key = upload_key(None);
    // Act
    let command = sign_command(&project, &key, None);
    // Assert
    assert_no_secret_outside_stdin(&command, &key);
    let want = format!("{PASSWORD}\n\n{}\n", STANDARD.encode(KEYSTORE));
    assert_eq!(command.stdin.as_deref().unwrap(), want.as_bytes());
}

#[test]
fn sign_container_is_exit_14_and_not_built_when_a_password_holds_a_line_break() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let project = sign_project(&dir);
    let runner = runner(Vec::new());
    let docker = Docker::require(&runner, LINUX).unwrap();
    let mut keys = Vec::new();
    for broken in ["first\nsecond-part-of-it", "first\rsecond-part-of-it"] {
        let mut key = upload_key(None);
        key.password = Secret::from(broken.to_owned());
        keys.push(key);
        keys.push(upload_key(Some(broken)));
    }
    // Act
    let errors: Vec<Error> = keys
        .iter()
        .map(|key| sign_container_command(&docker, IMAGE, &project, key, NAME, None).unwrap_err())
        .collect();
    // Assert
    assert_eq!(errors.len(), 4);
    for error in errors {
        assert_eq!(error.exit_code(), 14);
        assert_eq!(
            error.to_string(),
            "[sign] a password of the upload key holds a line break, which the sign container \
             cannot read — sign without --docker, or store the key again with droidless signing \
             upload-key import, which gives it a new password"
        );
        assert!(!error.to_string().contains("second-part"));
    }
    assert_eq!(runner.ran().len(), 1);
}

#[test]
fn sign_container_script_reads_the_key_from_stdin_and_writes_it_to_tmp_only_when_read() {
    // Arrange
    let script = SIGN_SCRIPT;
    // Act
    let lines: Vec<&str> = script.lines().map(str::trim).collect();
    // Assert
    assert!(lines.contains(&"umask 077"), "{script}");
    assert!(lines.contains(&"IFS= read -r storepass"), "{script}");
    assert!(lines.contains(&"IFS= read -r keypass"), "{script}");
    assert!(lines.contains(&"base64 -d > /tmp/k.p12"), "{script}");
    assert_eq!(script.matches("> /tmp/").count(), 1, "{script}");
    assert!(script.contains("-J-Duser.language=en"), "{script}");
    assert!(
        script.contains("-signedjar /out/app.aab /out/unsigned.aab"),
        "{script}"
    );
    assert!(
        script.contains("jarsigner -verify /out/app.aab"),
        "{script}"
    );
    assert!(!script.contains("-storepass "), "{script}");
    assert!(!script.contains("-keypass "), "{script}");
}

#[test]
fn sign_container_picks_ecdsa_when_the_upload_key_is_an_ec_key() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let project = sign_project(&dir);
    let ec = x509_certificate(KeyAlgorithm::Ec, NOT_AFTER);
    let runner = signing_container(
        runner(Vec::new()),
        printed(&ec, "SHA256withECDSA"),
        ec.clone(),
    );
    let docker = Docker::require(&runner, LINUX).unwrap();
    let key = upload_key(None);
    let command = sign_container_command(&docker, IMAGE, &project, &key, NAME, None).unwrap();
    let output = sign_partial(&project).join("app.aab");
    // Act
    let (certificate, signed) = sign_in_container(&docker, &command, NAME, &key, &output).unwrap();
    // Assert
    assert_no_secret_outside_stdin(&command, &key);
    assert_eq!(
        certificate.key_algorithm,
        droidless_artifact::KeyAlgorithm::Ec
    );
    assert_eq!(certificate, Certificate::parse(&ec).unwrap());
    assert_eq!(signed.signer_sha256, certificate.sha256);
    assert!(
        SIGN_SCRIPT.contains("sigalg=SHA256withECDSA"),
        "{SIGN_SCRIPT}"
    );
    assert!(
        SIGN_SCRIPT.contains("sigalg=SHA256withRSA"),
        "{SIGN_SCRIPT}"
    );
    assert_eq!(runner.ran().len(), 2);
}

#[test]
fn sign_container_is_exit_14_when_its_algorithm_is_not_the_printed_certificate_s() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let project = sign_project(&dir);
    let ec = x509_certificate(KeyAlgorithm::Ec, NOT_AFTER);
    let runner = signing_container(
        runner(Vec::new()),
        printed(&ec, "SHA256withRSA"),
        ec.clone(),
    );
    let docker = Docker::require(&runner, LINUX).unwrap();
    let key = upload_key(None);
    let command = sign_container_command(&docker, IMAGE, &project, &key, NAME, None).unwrap();
    let output = sign_partial(&project).join("app.aab");
    // Act
    let error = sign_in_container(&docker, &command, NAME, &key, &output).unwrap_err();
    // Assert
    assert_no_secret_outside_stdin(&command, &key);
    assert_eq!(error.exit_code(), 14);
    assert_eq!(
        error.to_string(),
        "[sign] the sign container signed with SHA256withRSA, not SHA256withECDSA as the upload \
         key's certificate needs — report this as a bug"
    );
    assert!(!fs::exists(&output));
}

#[test]
fn sign_container_is_sigalg_s_refusal_when_the_key_is_neither_rsa_nor_ec() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let project = sign_project(&dir);
    // 1.3.101.112, Ed25519.
    let ed = x509_certificate(KeyAlgorithm::Other(vec![0x2b, 0x65, 0x70]), NOT_AFTER);
    let runner = runner(vec![Output {
        status: 3,
        stdout: pem(&ed).into_bytes().into(),
        stderr: Vec::new().into(),
    }])
    .then(output(0, ""));
    let docker = Docker::require(&runner, LINUX).unwrap();
    let key = upload_key(None);
    let command = sign_container_command(&docker, IMAGE, &project, &key, NAME, None).unwrap();
    let output = sign_partial(&project).join("app.aab");
    // Act
    let error = sign_in_container(&docker, &command, NAME, &key, &output).unwrap_err();
    // Assert
    assert_no_secret_outside_stdin(&command, &key);
    let refusal =
        droidless_sign::sigalg(&Certificate::parse(&ed).unwrap().key_algorithm).unwrap_err();
    assert_eq!(error.to_string(), refusal.to_string());
    assert_eq!(error.exit_code(), 14);
}

#[test]
fn sign_container_failure_withholds_its_output_when_it_could_show_the_password() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let project = sign_project(&dir);
    let said = format!("keytool error: wrong password {PASSWORD} — given\n");
    let runner = runner(vec![output(1, &said)]).then(output(0, ""));
    let docker = Docker::require(&runner, LINUX).unwrap();
    let key = upload_key(None);
    let command = sign_container_command(&docker, IMAGE, &project, &key, NAME, None).unwrap();
    let output = sign_partial(&project).join("app.aab");
    // Act
    let error = sign_in_container(&docker, &command, NAME, &key, &output).unwrap_err();
    // Assert
    assert_no_secret_outside_stdin(&command, &key);
    assert_eq!(error.exit_code(), 14);
    assert!(!error.to_string().contains(PASSWORD), "{error}");
    assert!(
        error
            .cause()
            .starts_with("the sign container failed with exit 1; droidless withholds its output"),
        "{error}"
    );
    assert_eq!(error.to_string().matches(" — ").count(), 1, "{error}");
    let ran = runner.ran();
    assert_eq!(ran.len(), 3);
    assert_eq!(ran[2].args, strings(&["rm", "-f", NAME]));
}

#[test]
fn sign_container_failure_quotes_docker_on_one_line_when_no_password_can_show() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let project = sign_project(&dir);
    let said = "docker: Error response from daemon — no such image\nsee 'docker run --help'\n";
    let runner = runner(vec![output(125, said)]).then(output(1, ""));
    let docker = Docker::require(&runner, LINUX).unwrap();
    let key = upload_key(None);
    let command = sign_container_command(&docker, IMAGE, &project, &key, NAME, None).unwrap();
    let output = sign_partial(&project).join("app.aab");
    // Act
    let error = sign_in_container(&docker, &command, NAME, &key, &output).unwrap_err();
    // Assert
    assert_no_secret_outside_stdin(&command, &key);
    assert_eq!(error.exit_code(), 14);
    assert!(error.cause().contains("no such image"), "{error}");
    assert_eq!(error.to_string().matches(" — ").count(), 1, "{error}");
    assert_eq!(runner.ran()[2].args, strings(&["rm", "-f", NAME]));
}

#[test]
fn sign_container_is_removed_when_it_overruns_its_time() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let project = sign_project(&dir);
    let runner = ScriptedProcessRunner::new()
        .then(output(0, ""))
        .then_doing(
            output(0, ""),
            Box::new(|_| Err(std::io::Error::other("docker did not finish within 300 s"))),
        )
        .then(output(0, ""));
    let docker = Docker::require(&runner, LINUX).unwrap();
    let key = upload_key(None);
    let command = sign_container_command(&docker, IMAGE, &project, &key, NAME, None).unwrap();
    let output = sign_partial(&project).join("app.aab");
    // Act
    let error = sign_in_container(&docker, &command, NAME, &key, &output).unwrap_err();
    // Assert
    assert_no_secret_outside_stdin(&command, &key);
    assert_eq!(error.exit_code(), 14);
    let ran = runner.ran();
    assert_eq!(ran.len(), 3);
    assert_eq!(ran[2].args, strings(&["rm", "-f", NAME]));
}

#[test]
fn require_local_daemon_takes_a_unix_socket_when_the_context_names_one() {
    // Arrange
    let runner = runner(vec![output_with(
        0,
        "unix:///Users/me/.colima/default/docker.sock\n",
    )]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let local = require_local_daemon(&docker);
    // Assert
    assert!(local.is_ok(), "{local:?}");
    let ran = runner.ran();
    assert_eq!(
        ran[1].args,
        strings(&[
            "context",
            "inspect",
            "--format",
            "{{.Endpoints.docker.Host}}"
        ])
    );
}

#[test]
fn require_local_daemon_is_exit_14_when_the_daemon_is_reached_over_tcp() {
    // Arrange
    let runner = runner(vec![output_with(0, "tcp://10.0.0.5:2375\n")]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let error = require_local_daemon(&docker).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 14);
    assert_eq!(
        error.to_string(),
        "[sign] the docker daemon at tcp://10.0.0.5:2375 is not on this machine; droidless sends \
         the upload key only to a local daemon — use a local docker context, or sign without \
         --docker"
    );
}

#[test]
fn sign_container_name_is_droidless_sign_pid_and_16_hex_when_made() {
    // Arrange
    let random = droidless_testkit::SequenceRandom::new();
    // Act
    let name = sign_container_name(&random).unwrap();
    // Assert
    let rest = name.strip_prefix("droidless-sign-").unwrap();
    let (pid, hex) = rest.split_once('-').unwrap();
    assert_eq!(pid, std::process::id().to_string());
    assert_eq!(hex.len(), 16);
    assert!(
        hex.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    );
}

/// The JDK at `JAVA_HOME`, when the Docker tests are asked for (pre-flight 16).
fn docker_test_java_home() -> PathBuf {
    let env = Env::from_process();
    assert_eq!(env.get("DROIDLESS_TEST_DOCKER"), Some("1"));
    PathBuf::from(env.get("JAVA_HOME").unwrap())
}

#[test]
#[ignore = "runs docker and the real keytool; CI's image job sets DROIDLESS_TEST_DOCKER=1 and JAVA_HOME"]
fn sign_container_signs_a_fixture_bundle_when_docker_runs() {
    // Arrange: a throwaway key made by the host's keytool, and droidless's own image.
    let java_home = docker_test_java_home();
    let runner = SystemProcessRunner::new(Env::from_process());
    let dir = TempDir::new().unwrap();
    let project = sign_project(&dir);
    let made = droidless_sign::create_key(
        &runner,
        &java_home,
        dir.path(),
        &[],
        "upload",
        "CN=droidless docker test",
        &OsRandom,
    )
    .unwrap();
    let key = UploadKey {
        keystore: made.keystore.clone(),
        password: made.password.clone(),
        key_password: None,
        alias: made.alias.clone(),
        origin: "test".to_owned(),
        entry: "DROIDLESS_UPLOAD_KEYSTORE".to_owned(),
    };
    unsigned()
        .write(&sign_partial(&project).join("unsigned.aab"))
        .unwrap();
    let docker = Docker::require(&runner, Platform::current()).unwrap();
    let mut out = Vec::new();
    let messages = droidless_core::Messages::new(Box::new(std::io::sink()));
    let ui = droidless_core::Ui::new(&mut out, messages, droidless_core::OutputMode::Human);
    let image = docker
        .ensure_image(None, 17, droidless_sdk::Kit::Base, &ui)
        .unwrap();
    let user = linux_ids(dir.path());
    let name = sign_container_name(&OsRandom).unwrap();
    let command = sign_container_command(&docker, &image, &project, &key, &name, user).unwrap();
    let output = sign_partial(&project).join("app.aab");
    // Act
    let (certificate, signed) = sign_in_container(&docker, &command, &name, &key, &output).unwrap();
    // Assert
    assert_no_secret_outside_stdin(&command, &key);
    assert_eq!(certificate, made.certificate);
    assert_eq!(
        certificate.key_algorithm,
        droidless_artifact::KeyAlgorithm::Rsa
    );
    let signer = read_bundle(&output).unwrap().signer.unwrap();
    assert_eq!(signer.certificate_sha256, made.certificate.sha256);
    assert_eq!(signed.signer_sha256, made.certificate.sha256);
}

/// The ids that own `dir` on Linux, where the container must run as the user to write a file the
/// user can read; `None` elsewhere.
#[cfg(unix)]
fn linux_ids(dir: &Path) -> Option<(u32, u32)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(dir).unwrap();
    cfg!(target_os = "linux").then(|| (meta.uid(), meta.gid()))
}

#[cfg(not(unix))]
fn linux_ids(_: &Path) -> Option<(u32, u32)> {
    None
}
