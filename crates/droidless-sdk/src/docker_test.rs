use std::time::Duration;

use droidless_core::{
    Arch, Command, Env, EnvPolicy, Messages, Os, Output, OutputMode, Platform, Streams, Ui,
    child_env, image_base,
};
use droidless_testkit::ScriptedProcessRunner;
use sha2::{Digest, Sha256};

use super::*;

const LINUX: Platform = Platform {
    os: Os::Linux,
    arch: Arch::X86_64,
};

/// D3(a)'s words: none may appear in the Dockerfile, whatever their case.
const SDK_WORDS: [&str; 13] = [
    "dl.google.com",
    "sdkmanager",
    "cmdline-tools",
    "commandlinetools",
    "ANDROID_HOME",
    "ANDROID_SDK_ROOT",
    "build-tools",
    "platform-tools",
    "platforms",
    "ndk",
    "licenses",
    "aapt",
    "android",
];

fn output(status: i32, stdout: &str) -> Output {
    Output {
        status,
        stdout: stdout.as_bytes().to_vec().into(),
        stderr: Vec::new().into(),
    }
}

/// The first 12 hex digits of SHA-256(Dockerfile ‖ pin), computed here on their own.
fn recipe_of(pin: &str) -> String {
    let digest = Sha256::digest(format!("{DOCKERFILE}{pin}").as_bytes());
    digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()
        .chars()
        .take(12)
        .collect()
}

fn inspect_args(tag: &str) -> Vec<String> {
    [
        "image",
        "inspect",
        "--format",
        "{{index .Config.Labels \"io.github.fmsouza.droidless.recipe\"}}",
        tag,
    ]
    .map(str::to_owned)
    .to_vec()
}

fn build_args(pin: &str, recipe: &str, tag: &str) -> Vec<String> {
    vec![
        "build".to_owned(),
        "--platform".to_owned(),
        "linux/amd64".to_owned(),
        "--build-arg".to_owned(),
        format!("BASE={pin}"),
        "--build-arg".to_owned(),
        format!("RECIPE={recipe}"),
        "-t".to_owned(),
        tag.to_owned(),
        "-".to_owned(),
    ]
}

/// Runs `ensure_image` against `runner`: its answer and what it said on stderr.
fn ensure(
    runner: &ScriptedProcessRunner,
    project_image: Option<&str>,
    major: u32,
) -> (Result<String>, String) {
    let (messages, captured) = Messages::capture();
    let mut out = Vec::new();
    let ui = Ui::new(&mut out, messages, OutputMode::Human);
    let docker = Docker { runner };
    let answer = docker.ensure_image(project_image, major, &ui);
    (answer, captured.text())
}

fn args(command: &Command) -> Vec<&str> {
    command.args.iter().map(String::as_str).collect()
}

#[test]
fn dockerfile_names_no_android_sdk_when_the_crate_dockerfile_is_scanned() {
    // Arrange
    let text = DOCKERFILE.to_lowercase();
    // Act
    let found: Vec<&str> = SDK_WORDS
        .into_iter()
        .filter(|word| text.contains(&word.to_lowercase()))
        .collect();
    // Assert
    assert!(found.is_empty(), "the Dockerfile names {found:?}");
    assert!(DOCKERFILE.contains("FROM ${BASE}"), "{DOCKERFILE}");
}

#[test]
fn ensure_image_builds_from_stdin_for_amd64_when_the_image_is_absent() {
    // Arrange
    let pin = image_base(Some(17)).unwrap();
    let recipe = recipe_of(&pin);
    let tag = format!("droidless:{}-jdk17-{recipe}", env!("CARGO_PKG_VERSION"));
    let runner = ScriptedProcessRunner::new()
        .then(output(1, ""))
        .then(output(0, ""));
    // Act
    let (answer, said) = ensure(&runner, None, 17);
    // Assert
    assert_eq!(answer.unwrap(), tag);
    let ran = runner.ran();
    assert_eq!(ran.len(), 2, "{ran:?}");
    assert_eq!(ran[0].args, inspect_args(&tag));
    let build = &ran[1];
    assert_eq!(build.program, "docker");
    assert_eq!(build.args, build_args(&pin, &recipe, &tag));
    assert_eq!(
        build.stdin.as_deref().map(Vec::as_slice),
        Some(DOCKERFILE.as_bytes())
    );
    assert_eq!(build.streams, Streams::Stderr);
    assert!(
        said.contains("Building the droidless image (JDK 17) once…"),
        "{said}"
    );
}

#[test]
fn ensure_image_builds_nothing_when_the_image_exists() {
    // Arrange
    let pin = image_base(Some(21)).unwrap();
    let recipe = recipe_of(&pin);
    let runner = ScriptedProcessRunner::new().then(output(0, &format!("{recipe}\n")));
    // Act
    let (answer, said) = ensure(&runner, None, 21);
    // Assert
    let tag = format!("droidless:{}-jdk21-{recipe}", env!("CARGO_PKG_VERSION"));
    assert_eq!(answer.unwrap(), tag);
    let ran = runner.ran();
    assert_eq!(ran.len(), 1, "{ran:?}");
    assert_eq!(ran[0].args, inspect_args(&tag));
    assert!(said.is_empty(), "{said}");
}

#[test]
fn ensure_image_rebuilds_when_the_recipe_label_differs() {
    // Arrange
    let pin = image_base(Some(17)).unwrap();
    let recipe = recipe_of(&pin);
    let tag = format!("droidless:{}-jdk17-{recipe}", env!("CARGO_PKG_VERSION"));
    let runner = ScriptedProcessRunner::new()
        .then(output(0, "000000000000\n"))
        .then(output(0, ""));
    // Act
    let (answer, _) = ensure(&runner, None, 17);
    // Assert
    assert_eq!(answer.unwrap(), tag);
    let ran = runner.ran();
    assert_eq!(ran.len(), 2, "{ran:?}");
    assert_eq!(ran[1].args, build_args(&pin, &recipe, &tag));
}

#[test]
fn ensure_image_is_exit_2_when_docker_build_fails() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(output(1, ""))
        .then(output(1, ""));
    // Act
    let (answer, _) = ensure(&runner, None, 17);
    // Assert
    let error = answer.unwrap_err();
    assert_eq!(error.exit_code(), 2);
    assert!(
        error
            .to_string()
            .starts_with("[run] docker could not build the droidless image droidless:"),
        "{error}"
    );
    assert_eq!(
        error.fix(),
        Some("read docker's output above, then run it again")
    );
}

#[test]
fn image_tag_changes_when_the_dockerfile_or_the_base_changes() {
    // Arrange
    let pin = image_base(Some(17)).unwrap();
    let other = image_base(Some(21)).unwrap();
    let edited = format!("{DOCKERFILE}RUN true\n");
    // Act
    let tag = Docker::image_tag("1.2.3", 17, &pin);
    let other_base = Docker::image_tag("1.2.3", 17, &other);
    // Assert
    assert_eq!(tag, format!("droidless:1.2.3-jdk17-{}", recipe_of(&pin)));
    assert_ne!(tag, other_base);
    assert_eq!(recipe(DOCKERFILE, &pin), recipe_of(&pin));
    assert_ne!(recipe(&edited, &pin), recipe(DOCKERFILE, &pin));
}

#[test]
fn ensure_image_uses_the_projects_image_without_building_when_image_is_set() {
    // Arrange
    let runner = ScriptedProcessRunner::new();
    // Act
    let (answer, said) = ensure(&runner, Some("ghcr.io/me/android-build:1.0@sha256:ab"), 17);
    // Assert
    assert_eq!(answer.unwrap(), "ghcr.io/me/android-build:1.0@sha256:ab");
    assert!(runner.ran().is_empty());
    assert!(said.is_empty(), "{said}");
}

#[test]
fn image_for_builds_nothing_and_names_the_absent_image_when_none_is_built() {
    // Arrange
    let pin = image_base(Some(17)).unwrap();
    let tag = format!(
        "droidless:{}-jdk17-{}",
        env!("CARGO_PKG_VERSION"),
        recipe_of(&pin)
    );
    let runner = ScriptedProcessRunner::new().then(output(1, ""));
    let docker = Docker { runner: &runner };
    // Act
    let choice = docker.image_for(Some("droidless:latest"), 17).unwrap();
    // Assert
    let ImageChoice::Own(image) = &choice else {
        panic!("{choice:?}");
    };
    assert_eq!(image.tag, tag);
    assert!(!image.present);
    assert_eq!(choice.name(), tag);
    let ran = runner.ran();
    assert_eq!(ran.len(), 1);
    assert_eq!(ran[0].args, inspect_args(&tag));
}

#[test]
fn image_for_names_the_projects_image_without_asking_docker_when_image_is_set() {
    // Arrange
    let runner = ScriptedProcessRunner::new();
    let docker = Docker { runner: &runner };
    // Act
    let choice = docker.image_for(Some("ghcr.io/me/android:1"), 17).unwrap();
    // Assert
    assert_eq!(
        choice,
        ImageChoice::Project("ghcr.io/me/android:1".to_owned())
    );
    assert_eq!(choice.name(), "ghcr.io/me/android:1");
    assert!(runner.ran().is_empty());
}

#[test]
fn has_image_is_false_and_pulls_nothing_when_docker_finds_no_such_image() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then(output(1, ""));
    let docker = Docker { runner: &runner };
    // Act
    let found = docker.has_image("ghcr.io/me/android:1").unwrap();
    // Assert
    assert!(!found);
    let ran = runner.ran();
    assert_eq!(
        args(&ran[0]),
        [
            "image",
            "inspect",
            "--format",
            "{{.Id}}",
            "ghcr.io/me/android:1"
        ]
    );
    assert_eq!(ran[0].timeout, Some(Duration::from_secs(15)));
}

#[test]
fn has_image_is_true_when_docker_inspects_the_image() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then(output(0, "sha256:ab\n"));
    let docker = Docker { runner: &runner };
    // Act
    let found = docker.has_image("ghcr.io/me/android:1").unwrap();
    // Assert
    assert!(found);
}

#[test]
fn image_for_is_exit_10_when_the_image_name_starts_with_a_dash() {
    // Arrange
    let runner = ScriptedProcessRunner::new();
    let docker = Docker { runner: &runner };
    // Act
    let error = docker.image_for(Some("--network=host"), 17).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(runner.ran().is_empty());
}

#[test]
fn ensure_image_is_exit_10_when_the_image_name_starts_with_a_dash() {
    // Arrange
    let names = ["--network=host", "-it", "Ubuntu", "ubuntu latest", ""];
    let runner = ScriptedProcessRunner::new();
    // Act
    let errors: Vec<String> = names
        .into_iter()
        .map(|name| ensure(&runner, Some(name), 17).0.unwrap_err())
        .map(|error| format!("{} {error}", error.exit_code()))
        .collect();
    // Assert
    let want = "10 [config] image in droidless.yml is not a docker image name — fix image";
    assert!(errors.iter().all(|error| error == want), "{errors:?}");
    assert!(runner.ran().is_empty());
}

#[test]
fn ensure_image_builds_the_droidless_image_when_the_image_is_droidless_latest() {
    // Arrange
    let pin = image_base(Some(17)).unwrap();
    let recipe = recipe_of(&pin);
    let tag = format!("droidless:{}-jdk17-{recipe}", env!("CARGO_PKG_VERSION"));
    let names = ["droidless", "droidless:latest"];
    let runners = names.map(|_| {
        ScriptedProcessRunner::new()
            .then(output(1, ""))
            .then(output(0, ""))
    });
    // Act
    let answers: Vec<String> = names
        .iter()
        .zip(&runners)
        .map(|(name, runner)| ensure(runner, Some(name), 17).0.unwrap())
        .collect();
    // Assert
    assert_eq!(answers, [tag.clone(), tag.clone()]);
    for runner in &runners {
        let ran = runner.ran();
        assert_eq!(ran.len(), 2, "{ran:?}");
        assert_eq!(ran[1].args, build_args(&pin, &recipe, &tag));
    }
}

#[test]
fn require_is_exit_2_when_the_daemon_is_not_running() {
    // Arrange
    let stopped = ScriptedProcessRunner::new().then(output(1, ""));
    let missing = ScriptedProcessRunner::new();
    // Act
    let errors = [
        Docker::require(&stopped, LINUX).unwrap_err(),
        Docker::require(&missing, LINUX).unwrap_err(),
    ];
    // Assert
    for error in &errors {
        assert_eq!(error.exit_code(), 2);
        assert_eq!(
            error.to_string(),
            "[run] docker is not running — start Docker Desktop or colima, then run it again"
        );
    }
    let ran = stopped.ran();
    assert_eq!(args(&ran[0]), ["version", "--format", "{{.Server.Os}}"]);
    assert_eq!(ran[0].timeout, Some(Duration::from_secs(15)));
    assert_eq!(ran[0].streams, Streams::Captured);
}

#[test]
fn require_finds_docker_when_the_daemon_answers() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then(output(0, "linux\n"));
    let mac = Platform {
        os: Os::Macos,
        arch: Arch::Aarch64,
    };
    // Act
    let found = Docker::require(&runner, mac);
    // Assert
    assert!(found.is_ok());
    assert_eq!(runner.ran().len(), 1);
}

#[test]
fn require_is_exit_2_naming_wsl_when_the_host_is_windows() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then(output(0, "linux\n"));
    let windows = Platform {
        os: Os::Windows,
        arch: Arch::X86_64,
    };
    // Act
    let error = Docker::require(&runner, windows).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 2);
    assert_eq!(
        error.to_string(),
        "[run] --docker runs on Linux and macOS — run droidless in WSL, or leave out --docker"
    );
    assert!(runner.ran().is_empty());
}

#[test]
fn rootless_is_true_when_the_security_options_name_rootless() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(output(
            0,
            "[name=seccomp,profile=builtin name=rootless name=cgroupns]\n",
        ))
        .then(output(0, "[name=seccomp,profile=builtin name=cgroupns]\n"));
    let docker = Docker { runner: &runner };
    // Act
    let answers = [docker.rootless().unwrap(), docker.rootless().unwrap()];
    // Assert
    assert_eq!(answers, [true, false]);
    let ran = runner.ran();
    assert_eq!(args(&ran[0]), ["info", "--format", "{{.SecurityOptions}}"]);
}

#[test]
fn command_passes_only_the_docker_variables_when_it_runs() {
    // Arrange
    let runner = ScriptedProcessRunner::new();
    let docker = Docker { runner: &runner };
    let parent = Env::for_os(
        Os::Linux,
        [
            ("DOCKER_HOST", "unix:///run/docker.sock"),
            ("XDG_RUNTIME_DIR", "/run/user/1000"),
            ("PATH", "/usr/bin"),
            ("HOME", "/home/me"),
            ("ANDROID_HOME", "/opt/android"),
            ("DROIDLESS_UPLOAD_KEYSTORE_PASSWORD", "s3cret"),
            ("AWS_SECRET_ACCESS_KEY", "s3cret"),
        ],
    );
    // Act
    let command = docker.command();
    let env = child_env(&parent, &command);
    // Assert
    assert_eq!(command.program, "docker");
    assert!(matches!(command.env_policy, EnvPolicy::Only(_)));
    let names: Vec<&str> = env.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "DOCKER_HOST",
            "DROIDLESS_NO_SECRET_STORE",
            "HOME",
            "PATH",
            "XDG_RUNTIME_DIR"
        ]
    );
}

// D12: on a Linux host that is not x86-64, one check that Docker runs amd64 programs, made before
// any image is built or container run.

const LINUX_ARM: Platform = Platform {
    os: Os::Linux,
    arch: Arch::Aarch64,
};
/// What D12 says when Docker cannot run amd64 programs.
const BINFMT: &str = "[run] this system's docker cannot run linux/amd64 programs (exec format \
                      error) — install amd64 emulation for docker with binfmt (docker run \
                      --privileged --rm tonistiigi/binfmt --install amd64), then run it again";

fn exec_format_error() -> Output {
    Output {
        status: 255,
        stdout: Vec::new().into(),
        stderr: b"exec /usr/bin/true: exec format error\n".to_vec().into(),
    }
}

/// Runs `require_amd64` on `host` for `jdk` against `runner`: its answer and what it said.
fn probe(
    runner: &ScriptedProcessRunner,
    host: Platform,
    jdk: Option<u32>,
    pull: Pull,
) -> (Result<()>, String) {
    let (messages, captured) = Messages::capture();
    let mut out = Vec::new();
    let ui = Ui::new(&mut out, messages, OutputMode::Human);
    let docker = Docker { runner };
    let answer = docker.require_amd64(host, jdk, pull, &ui);
    (answer, captured.text())
}

/// The probe's arguments, with the base of JDK `major` and the pull `pull`.
fn probe_args(major: u32, pull: &str) -> Vec<String> {
    let base = image_base(Some(major)).unwrap();
    [
        "run",
        "--rm",
        "--pull",
        pull,
        "--platform",
        "linux/amd64",
        "--network",
        "none",
        &base,
        "true",
    ]
    .map(str::to_owned)
    .to_vec()
}

#[test]
fn require_amd64_runs_nothing_when_the_host_is_not_linux_arm64() {
    // Arrange
    let runner = ScriptedProcessRunner::new();
    let mac = Platform {
        os: Os::Macos,
        arch: Arch::Aarch64,
    };
    // Act
    let answers = [
        probe(&runner, mac, None, Pull::Missing).0,
        probe(&runner, LINUX, None, Pull::Missing).0,
    ];
    // Assert
    assert!(answers.iter().all(Result::is_ok), "{answers:?}");
    assert!(runner.ran().is_empty());
}

#[test]
fn require_amd64_is_exit_2_naming_binfmt_when_the_base_cannot_exec_amd64() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then(exec_format_error());
    // Act
    let (answer, said) = probe(&runner, LINUX_ARM, Some(21), Pull::Missing);
    // Assert
    let error = answer.unwrap_err();
    assert_eq!(error.exit_code(), 2);
    assert_eq!(error.to_string(), BINFMT);
    let ran = runner.ran();
    assert_eq!(ran.len(), 1, "{ran:?}");
    assert_eq!(ran[0].args, probe_args(21, "missing"));
    assert_eq!(ran[0].streams, Streams::Captured);
    assert!(
        said.contains("Checking that docker runs linux/amd64 programs"),
        "{said}"
    );
}

#[test]
fn require_amd64_pulls_nothing_and_says_nothing_when_pull_is_never() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then(output(0, ""));
    // Act
    let (answer, said) = probe(&runner, LINUX_ARM, None, Pull::Never);
    // Assert
    assert!(answer.is_ok(), "{answer:?}");
    assert_eq!(runner.ran()[0].args, probe_args(17, "never"));
    assert!(said.is_empty(), "{said}");
}

#[test]
fn require_amd64_is_ok_when_the_probe_fails_without_an_exec_format_error() {
    // Arrange
    let absent = Output {
        status: 125,
        stdout: Vec::new().into(),
        stderr: b"docker: Error response from daemon: No such image\n"
            .to_vec()
            .into(),
    };
    let failing = ScriptedProcessRunner::new().then(absent);
    let missing = ScriptedProcessRunner::new();
    // Act
    let answers = [
        probe(&failing, LINUX_ARM, None, Pull::Never).0,
        probe(&missing, LINUX_ARM, None, Pull::Never).0,
    ];
    // Assert
    assert!(answers.iter().all(Result::is_ok), "{answers:?}");
}

#[test]
fn require_amd64_probes_with_the_default_base_when_jdk_has_no_droidless_image() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then(output(0, ""));
    // Act
    let (answer, _) = probe(&runner, LINUX_ARM, Some(25), Pull::Missing);
    // Assert
    assert!(answer.is_ok(), "{answer:?}");
    assert_eq!(runner.ran()[0].args, probe_args(17, "missing"));
}

#[test]
fn image_for_is_exit_10_when_the_image_takes_droidless_s_own_repository_with_a_tag() {
    // Arrange
    let digest = "0".repeat(64);
    let names = [
        "droidless:0.0.0-jdk17-0123456789ab".to_owned(),
        "droidless:1".to_owned(),
        format!("droidless@sha256:{digest}"),
        "library/droidless:1".to_owned(),
        "docker.io/droidless".to_owned(),
        "docker.io/library/droidless:latest".to_owned(),
        "index.docker.io/library/droidless:2".to_owned(),
    ];
    let runner = ScriptedProcessRunner::new();
    let docker = Docker { runner: &runner };
    // Act
    let errors: Vec<(String, String)> = names
        .iter()
        .map(|name| (name, docker.image_for(Some(name), 17).unwrap_err()))
        .map(|(name, error)| (name.clone(), format!("{} {error}", error.exit_code())))
        .collect();
    // Assert
    for (name, error) in &errors {
        assert_eq!(
            error,
            &format!(
                "10 [config] image in droidless.yml names {name}, but only droidless makes \
                 droidless images — write image: droidless for droidless's own, or name an image \
                 of another repository"
            )
        );
    }
    assert!(runner.ran().is_empty());
}

#[test]
fn image_for_names_the_projects_image_when_only_its_name_holds_droidless() {
    // Arrange
    let names = [
        "ghcr.io/me/droidless:1",
        "example.com/droidless",
        "localhost:5000/droidless:2",
        "mydroidless:1",
        "droidless-build:1",
        "me/droidless:1",
    ];
    let runner = ScriptedProcessRunner::new();
    let docker = Docker { runner: &runner };
    // Act
    let choices: Vec<ImageChoice> = names
        .iter()
        .map(|name| docker.image_for(Some(name), 17).unwrap())
        .collect();
    // Assert
    let want: Vec<ImageChoice> = names
        .iter()
        .map(|name| ImageChoice::Project((*name).to_owned()))
        .collect();
    assert_eq!(choices, want);
    assert!(runner.ran().is_empty());
}
