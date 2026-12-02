use std::path::{Path, PathBuf};

use droidless_core::{Arch, Command, Os, Output, Platform, Streams, fs};
use droidless_testkit::{ScriptedProcessRunner, fake_sdk};

use super::*;
use crate::{Docker, Licences, Needs};

const LINUX: Platform = Platform {
    os: Os::Linux,
    arch: Arch::X86_64,
};
const IMAGE: &str = "droidless:0.0.0-jdk17-0123456789ab";
const CREATED: &str = "2023-11-14T22:13:20Z";
/// D6's script when the tools come from `/tools`.
const FILL: &str = "mkdir -p /opt/android-sdk/cmdline-tools && cp -a /tools/. \
                    /opt/android-sdk/cmdline-tools/latest && \
                    /opt/android-sdk/cmdline-tools/latest/bin/sdkmanager \
                    --sdk_root=/opt/android-sdk --install \"$@\"";
/// The first bytes of a 64-bit Mach-O binary, as macOS's `aapt2` starts.
const MACH_O: &[u8] = b"\xcf\xfa\xed\xfe\x07\x00\x00\x01";
/// The first bytes of an ELF binary, as Linux's `aapt2` starts.
const ELF: &[u8] = b"\x7fELF\x02\x01\x01\x00";

fn output(status: i32, stdout: &str) -> Output {
    Output {
        status,
        stdout: stdout.as_bytes().to_vec().into(),
        stderr: Vec::new().into(),
    }
}

/// A runner whose daemon answers `docker version`, then each of `answers` in turn.
fn runner(answers: &[(i32, &str)]) -> ScriptedProcessRunner {
    answers.iter().fold(
        ScriptedProcessRunner::new().then(output(0, "linux\n")),
        |runner, (status, stdout)| runner.then(output(*status, stdout)),
    )
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

fn needs(platform: u32) -> Needs {
    Needs {
        platform,
        build_tools: "36.0.0".to_owned(),
        ndk: None,
        cmake: None,
        defaults: Vec::new(),
    }
}

fn manifest(packages: &[&str], droidless: &str) -> String {
    serde_json::json!({
        "packages": packages,
        "source": "download",
        "createdAt": CREATED,
        "droidless": droidless,
    })
    .to_string()
}

/// An SDK at `dir` with `platforms;android-36` and `build-tools;36.0.0`, whose `aapt2` starts
/// with `head`.
fn sdk_with_aapt2(dir: &Path, head: &[u8]) {
    fake_sdk(dir, &["platforms;android-36", "build-tools;36.0.0"]).unwrap();
    let aapt2 = dir.join("build-tools").join("36.0.0").join("aapt2");
    fs::create_file(&aapt2, head).unwrap();
}

fn tools() -> PathBuf {
    Path::new("/cache").join("pack-tools")
}

fn stdin_of(command: &Command) -> Vec<u8> {
    command
        .stdin
        .as_ref()
        .map(|bytes| bytes.to_vec())
        .unwrap_or_default()
}

#[test]
fn fill_pack_runs_interactive_with_a_terminal_when_licences_are_at_the_terminal() {
    // Arrange
    let runner = runner(&[]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    let packages = strings(&["platforms;android-36", "build-tools;36.0.0"]);
    // Act
    let command = fill_pack(
        &docker,
        IMAGE,
        Some(&tools()),
        &packages,
        Licences::AtTerminal,
        true,
    )
    .unwrap();
    // Assert
    assert_eq!(command.program, "docker");
    let mut want = strings(&["run", "--rm", "--platform", "linux/amd64", "-i", "-t"]);
    want.push("--mount".to_owned());
    want.push(format!(
        "type=bind,source={},target=/tools,readonly",
        tools().display()
    ));
    want.extend(strings(&[
        "-v",
        "droidless-sdk:/opt/android-sdk",
        IMAGE,
        "sh",
        "-c",
        FILL,
        "sh",
        "platforms;android-36",
        "build-tools;36.0.0",
    ]));
    assert_eq!(command.args, want);
    assert_eq!(command.streams, Streams::Inherited);
    assert!(command.stdin.is_none());
}

#[test]
fn fill_pack_runs_without_t_when_stdout_is_not_a_terminal() {
    // Arrange
    let runner = runner(&[]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    let packages = strings(&["platforms;android-36"]);
    // Act
    let command = fill_pack(
        &docker,
        IMAGE,
        Some(&tools()),
        &packages,
        Licences::AtTerminal,
        false,
    )
    .unwrap();
    // Assert
    assert!(command.args.contains(&"-i".to_owned()), "{command:?}");
    assert!(!command.args.contains(&"-t".to_owned()), "{command:?}");
    assert_eq!(command.streams, Streams::Inherited);
    assert!(command.stdin.is_none());
}

#[test]
fn fill_pack_answers_on_stdin_without_t_when_accepted_by_flag() {
    // Arrange
    let runner = runner(&[]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    let packages = strings(&["platforms;android-36"]);
    // Act
    let command = fill_pack(
        &docker,
        IMAGE,
        Some(&tools()),
        &packages,
        Licences::AcceptedByFlag,
        true,
    )
    .unwrap();
    // Assert
    assert!(command.args.contains(&"-i".to_owned()), "{command:?}");
    assert!(!command.args.contains(&"-t".to_owned()), "{command:?}");
    assert_eq!(command.streams, Streams::Stderr);
    assert_eq!(stdin_of(&command), b"y\n".repeat(64));
}

#[test]
fn fill_pack_runs_the_pack_s_own_sdkmanager_when_given_no_tools() {
    // Arrange
    let runner = runner(&[]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    let packages = strings(&["platforms;android-37"]);
    // Act
    let command = fill_pack(&docker, IMAGE, None, &packages, Licences::AtTerminal, true).unwrap();
    // Assert
    let want = strings(&[
        "run",
        "--rm",
        "--platform",
        "linux/amd64",
        "-i",
        "-t",
        "-v",
        "droidless-sdk:/opt/android-sdk",
        IMAGE,
        "sh",
        "-c",
        "/opt/android-sdk/cmdline-tools/latest/bin/sdkmanager --sdk_root=/opt/android-sdk \
         --install \"$@\"",
        "sh",
        "platforms;android-37",
    ]);
    assert_eq!(command.args, want);
}

#[test]
fn fill_pack_only_copies_the_tools_when_no_package_is_missing() {
    // Arrange
    let runner = runner(&[]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let command = fill_pack(
        &docker,
        IMAGE,
        Some(&tools()),
        &[],
        Licences::AtTerminal,
        true,
    )
    .unwrap();
    // Assert
    let script = command
        .args
        .iter()
        .skip_while(|arg| *arg != "-c")
        .nth(1)
        .unwrap();
    assert_eq!(
        script,
        "mkdir -p /opt/android-sdk/cmdline-tools && cp -a /tools/. \
         /opt/android-sdk/cmdline-tools/latest"
    );
    assert_eq!(command.args.last().unwrap(), "sh");
}

#[test]
fn fill_pack_is_exit_11_when_the_tools_path_holds_a_comma() {
    // Arrange
    let runner = runner(&[]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    let tools = Path::new("/cache,x").join("pack-tools");
    // Act
    let error = fill_pack(
        &docker,
        IMAGE,
        Some(&tools),
        &[],
        Licences::AtTerminal,
        true,
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 11);
    assert_eq!(
        error.to_string(),
        format!(
            "[sdk] {} holds a comma, which docker's --mount cannot take — move it to a path \
             without one",
            tools.display()
        )
    );
}

#[test]
fn write_pack_manifest_sends_the_json_on_stdin_when_writing() {
    // Arrange
    let runner = runner(&[(0, "")]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    let written = PackManifest {
        packages: strings(&["cmdline-tools;latest", "platforms;android-36"]),
        source: PackSource::Download,
        created_at: CREATED.to_owned(),
        droidless: "0.0.0".to_owned(),
    };
    // Act
    write_pack_manifest(&docker, IMAGE, &written).unwrap();
    // Assert
    let ran = runner.ran();
    assert_eq!(ran.len(), 2);
    let want = strings(&[
        "run",
        "--rm",
        "-i",
        "--platform",
        "linux/amd64",
        "-v",
        "droidless-sdk:/opt/android-sdk",
        IMAGE,
        "sh",
        "-c",
        "cat > /opt/android-sdk/droidless-pack.json",
    ]);
    assert_eq!(ran[1].args, want);
    let sent: serde_json::Value = serde_json::from_slice(&stdin_of(&ran[1])).unwrap();
    assert_eq!(
        sent,
        serde_json::json!({
            "packages": ["cmdline-tools;latest", "platforms;android-36"],
            "source": "download",
            "createdAt": CREATED,
            "droidless": "0.0.0",
        })
    );
}

#[test]
fn copy_into_pack_is_exit_11_when_the_sdk_has_macos_tools() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    sdk_with_aapt2(dir.path(), MACH_O);
    let runner = runner(&[]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let error = copy_into_pack(&docker, IMAGE, dir.path(), CREATED).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 11);
    assert!(
        error.to_string().ends_with(
            " is not a Linux SDK; a container needs Linux tools — run droidless setup --docker \
             --download"
        ),
        "{error}"
    );
    assert_eq!(runner.ran().len(), 1);
}

#[test]
fn copy_into_pack_binds_the_canonical_path_when_the_path_is_relative() {
    // Arrange
    let dir = tempfile::tempdir_in(".").unwrap();
    sdk_with_aapt2(dir.path(), ELF);
    let relative = Path::new(dir.path().file_name().unwrap());
    let canonical = fs::canonicalize(dir.path()).unwrap();
    let runner = runner(&[(0, ""), (0, "")]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    copy_into_pack(&docker, IMAGE, relative, CREATED).unwrap();
    // Assert
    let ran = runner.ran();
    assert_eq!(ran.len(), 3, "{ran:?}");
    let mut want = strings(&["run", "--rm", "--platform", "linux/amd64", "--mount"]);
    want.push(format!(
        "type=bind,source={},target=/from,readonly",
        canonical.display()
    ));
    want.extend(strings(&[
        "-v",
        "droidless-sdk:/opt/android-sdk",
        IMAGE,
        "cp",
        "-a",
        "/from/.",
        "/opt/android-sdk/",
    ]));
    assert_eq!(ran[1].args, want);
    assert_eq!(ran[1].streams, Streams::Stderr);
    let sent: serde_json::Value = serde_json::from_slice(&stdin_of(&ran[2])).unwrap();
    assert_eq!(sent["source"], "copy");
    assert_eq!(sent["createdAt"], CREATED);
    assert_eq!(
        sent["packages"],
        serde_json::json!(["platforms;android-36", "build-tools;36.0.0"])
    );
}

#[test]
fn is_linux_sdk_is_true_when_aapt2_is_elf() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    sdk_with_aapt2(dir.path(), ELF);
    // Act
    let linux = is_linux_sdk(dir.path()).unwrap();
    // Assert
    assert!(linux);
}

#[test]
fn is_linux_sdk_is_false_when_there_are_no_build_tools() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    fake_sdk(dir.path(), &["platforms;android-36"]).unwrap();
    // Act
    let linux = is_linux_sdk(dir.path()).unwrap();
    // Assert
    assert!(!linux);
}

#[test]
fn pack_exists_is_false_when_the_volume_is_absent() {
    // Arrange
    let runner = runner(&[(1, "")]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let exists = pack_exists(&docker).unwrap();
    // Assert
    assert!(!exists);
    let ran = runner.ran();
    assert_eq!(ran[1].args, ["volume", "inspect", "droidless-sdk"]);
}

#[test]
fn pack_exists_is_true_when_the_volume_is_there() {
    // Arrange
    let runner = runner(&[(0, "[]")]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let exists = pack_exists(&docker).unwrap();
    // Assert
    assert!(exists);
}

#[test]
fn require_pack_is_exit_2_naming_setup_when_a_platform_is_missing() {
    // Arrange
    let read = manifest(&["platforms;android-35", "build-tools;36.0.0"], "0.0.0");
    let runner = runner(&[(0, "[]"), (0, &read)]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let error = require_pack(&docker, IMAGE, &needs(36), Pull::Never).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 2);
    assert_eq!(
        error.to_string(),
        "[run] the SDK pack lacks platforms;android-36 — run droidless setup --docker --download"
    );
    let ran = runner.ran();
    let want = strings(&[
        "run",
        "--rm",
        "--pull",
        "never",
        "--platform",
        "linux/amd64",
        "-v",
        "droidless-sdk:/opt/android-sdk:ro",
        IMAGE,
        "cat",
        "/opt/android-sdk/droidless-pack.json",
    ]);
    assert_eq!(ran[2].args, want);
}

#[test]
fn require_pack_reads_with_pull_never_and_a_limit_when_the_image_is_droidless_own() {
    // Arrange
    let read = manifest(&["platforms;android-36", "build-tools;36.0.0"], "0.0.0");
    let runner = runner(&[(0, "[]"), (0, &read)]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    require_pack(&docker, IMAGE, &needs(36), Pull::Never).unwrap();
    // Assert
    let ran = runner.ran();
    assert_eq!(ran[2].args[2..4], strings(&["--pull", "never"]));
    assert_eq!(ran[2].timeout, Some(std::time::Duration::from_secs(120)));
}

#[test]
fn require_pack_reads_without_pull_never_when_the_image_may_be_pulled() {
    // Arrange
    let image = "ghcr.io/me/android-build:1.0";
    let read = manifest(&["platforms;android-36", "build-tools;36.0.0"], "0.0.0");
    let runner = runner(&[(0, "[]"), (0, &read)]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let pack = require_pack(&docker, image, &needs(36), Pull::Missing).unwrap();
    // Assert
    assert_eq!(pack.packages.len(), 2);
    let ran = runner.ran();
    let want = strings(&[
        "run",
        "--rm",
        "--platform",
        "linux/amd64",
        "-v",
        "droidless-sdk:/opt/android-sdk:ro",
        image,
        "cat",
        "/opt/android-sdk/droidless-pack.json",
    ]);
    assert_eq!(ran[2].args, want);
    // A pull can take longer than a read of a local image.
    assert_eq!(ran[2].timeout, None);
}

#[test]
fn require_pack_is_exit_2_when_there_is_no_pack() {
    // Arrange
    let runner = runner(&[(1, "")]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let error = require_pack(&docker, IMAGE, &needs(36), Pull::Never).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 2);
    assert_eq!(
        error.to_string(),
        "[run] there is no SDK pack — run droidless setup --docker --download, or droidless \
         setup --docker --sdk <linux sdk>"
    );
    // No `docker run -v droidless-sdk:…`, which would create the volume.
    assert_eq!(runner.ran().len(), 2);
}

#[test]
fn require_pack_volume_is_exit_2_and_runs_no_container_when_there_is_no_pack() {
    // Arrange
    let runner = runner(&[(1, "")]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let error = require_pack_volume(&docker).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 2);
    assert_eq!(
        error.to_string(),
        "[run] there is no SDK pack — run droidless setup --docker --download, or droidless \
         setup --docker --sdk <linux sdk>"
    );
    let ran = runner.ran();
    assert_eq!(ran.len(), 2);
    assert_eq!(ran[1].args, ["volume", "inspect", "droidless-sdk"]);
}

#[test]
fn require_pack_volume_is_ok_when_the_volume_is_there() {
    // Arrange
    let runner = runner(&[(0, "[]")]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let answer = require_pack_volume(&docker);
    // Assert
    assert!(answer.is_ok(), "{answer:?}");
    assert_eq!(runner.ran().len(), 2);
}

#[test]
fn require_pack_is_exit_2_when_the_pack_has_no_manifest() {
    // Arrange
    let runner = runner(&[(0, "[]"), (1, "")]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let error = require_pack(&docker, IMAGE, &needs(36), Pull::Never).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 2);
    assert_eq!(
        error.to_string(),
        "[run] the SDK pack has no manifest — run droidless setup --docker --download again"
    );
}

#[test]
fn require_pack_accepts_a_pack_of_another_droidless_version_when_the_packages_match() {
    // Arrange
    let read = manifest(&["platforms;android-36", "build-tools;36.0.0"], "9.9.9");
    let runner = runner(&[(0, "[]"), (0, &read)]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let pack = require_pack(&docker, IMAGE, &needs(36), Pull::Never).unwrap();
    // Assert
    assert_eq!(pack.droidless, "9.9.9");
    assert_eq!(
        pack.packages,
        strings(&["platforms;android-36", "build-tools;36.0.0"])
    );
}

#[test]
fn read_pack_is_exit_2_when_the_manifest_is_not_json() {
    // Arrange
    let runner = runner(&[(0, "[]"), (0, "not json")]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let error = read_pack(&docker, IMAGE, Pull::Never).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 2);
    assert!(
        error
            .to_string()
            .starts_with("[run] the SDK pack's manifest cannot be read"),
        "{error}"
    );
}

#[test]
fn read_pack_is_none_and_runs_no_container_when_there_is_no_pack() {
    // Arrange
    let runner = runner(&[(1, "")]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let pack = read_pack(&docker, IMAGE, Pull::Never).unwrap();
    // Assert
    assert!(pack.is_none());
    assert_eq!(runner.ran().len(), 2);
}

#[test]
fn unpack_tools_replaces_an_old_pack_tools_directory_when_unpacking_again() {
    // Arrange
    let cache = tempfile::tempdir().unwrap();
    let zip = cache.path().join("tools.zip");
    fs::create_file(&zip, &droidless_testkit::tools_zip()).unwrap();
    let old = cache.path().join("pack-tools").join("stale");
    fs::create_dirs(&old).unwrap();
    // Act
    let unpacked = unpack_tools(&zip, cache.path()).unwrap();
    // Assert
    assert_eq!(unpacked, cache.path().join("pack-tools"));
    assert!(!fs::exists(&old));
    assert!(fs::exists(&unpacked.join("bin").join("sdkmanager")));
}

#[test]
fn pack_packages_lists_what_the_volume_holds_when_read() {
    // Arrange
    let listing = "build-tools/36.0.0\nplatforms/android-36\nplatforms/android-x\nndk/30.0.1\n\
                   cmdline-tools/latest\n";
    let runner = runner(&[(0, listing)]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let packages = pack_packages(&docker, IMAGE).unwrap();
    // Assert
    assert_eq!(
        packages,
        strings(&[
            "platforms;android-36",
            "build-tools;36.0.0",
            "ndk;30.0.1",
            "cmdline-tools;latest",
        ])
    );
    let ran = runner.ran();
    assert_eq!(
        ran[1].args[..9],
        strings(&[
            "run",
            "--rm",
            "--pull",
            "never",
            "--platform",
            "linux/amd64",
            "-v",
            "droidless-sdk:/opt/android-sdk:ro",
            IMAGE,
        ])
    );
}

#[test]
fn pack_exists_keeps_one_dash_in_its_error_when_docker_stderr_holds_one() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(output(0, "linux\n"))
        .then(Output {
            status: 2,
            stdout: Vec::new().into(),
            stderr: b"error \xe2\x80\x94 the daemon \xe2\x80\x94 went away\nmore\n"
                .to_vec()
                .into(),
        });
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let error = pack_exists(&docker).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[run] docker could not inspect the SDK pack (exit 2): error; the daemon; went away — \
         check that Docker is running, then run it again"
    );
}

#[test]
fn read_pack_keeps_one_dash_in_its_error_when_the_manifest_error_quotes_one() {
    // Arrange
    let foreign = serde_json::json!({
        "packages": [],
        "source": "a \u{2014} b",
        "createdAt": CREATED,
        "droidless": "0.0.0",
    })
    .to_string();
    let runner = runner(&[(0, "[]"), (0, &foreign)]);
    let docker = Docker::require(&runner, LINUX).unwrap();
    // Act
    let error = read_pack(&docker, IMAGE, Pull::Never).unwrap_err();
    // Assert
    let text = error.to_string();
    assert_eq!(text.matches(" \u{2014} ").count(), 1, "{text}");
    assert!(text.contains("unknown variant `a; b`"), "{text}");
}
