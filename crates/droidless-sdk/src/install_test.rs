use std::path::{Path, PathBuf};

use droidless_core::{
    Arch, Env, EnvPolicy, Os, Output, Platform, SdkPins, Stage, Streams, child_env, fs, sdk_pins,
};
use droidless_http::{Failure, Response};
use droidless_testkit::{ScriptedProcessRunner, ScriptedTransport, sha256_hex, tools_zip};
use tempfile::TempDir;
use zeroize::Zeroizing;

use super::*;
use crate::{Jdk, JdkSource};

const FILE: &str = "commandlinetools-linux-1_latest.zip";

fn download() -> ToolsDownload {
    ToolsDownload {
        file: FILE.to_owned(),
        url: format!("{CMDLINE_TOOLS_BASE}{FILE}"),
        sha256: sha256_hex(&tools_zip()),
    }
}

fn ok(body: Vec<u8>) -> Response {
    Response {
        status: 200,
        headers: Vec::new(),
        body,
    }
}

fn jdk() -> Jdk {
    Jdk {
        home: PathBuf::from("jdk-home"),
        major: 17,
        version: "17.0.9".to_owned(),
        source: JdkSource::JavaHome,
    }
}

fn names(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

fn downloads(cache: &TempDir) -> PathBuf {
    cache.path().join("downloads")
}

fn exited(status: i32) -> Output {
    Output {
        status,
        stdout: Zeroizing::new(Vec::new()),
        stderr: Zeroizing::new(Vec::new()),
    }
}

fn pins() -> SdkPins {
    sdk_pins().unwrap()
}

fn one_package() -> Vec<String> {
    names(&["platforms;android-36"])
}

#[test]
fn fetch_streams_to_the_cache_and_renames_when_the_hash_matches() {
    // Arrange
    let cache = tempfile::tempdir().unwrap();
    let transport = ScriptedTransport::new();
    transport.then(ok(tools_zip()));

    // Act
    let path = fetch(&transport, &download(), cache.path()).unwrap();

    // Assert
    assert_eq!(path, downloads(&cache).join(FILE));
    assert_eq!(fs::read(&path).unwrap(), tools_zip());
    assert!(!downloads(&cache).join(format!("{FILE}.partial")).exists());
    let sent = transport.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].url.as_str(), download().url);
    assert!(sent[0].bearer.is_none());
}

#[test]
fn fetch_replaces_a_leftover_partial_when_a_killed_run_left_one() {
    // Arrange
    let cache = tempfile::tempdir().unwrap();
    fs::create_dirs(&downloads(&cache)).unwrap();
    let partial = downloads(&cache).join(format!("{FILE}.partial"));
    fs::create_file(&partial, b"half a download").unwrap();
    let transport = ScriptedTransport::new();
    transport.then(ok(tools_zip()));

    // Act
    let path = fetch(&transport, &download(), cache.path()).unwrap();

    // Assert
    assert_eq!(fs::read(&path).unwrap(), tools_zip());
    assert!(!partial.exists());
}

#[test]
fn fetch_deletes_the_file_and_is_exit_11_when_the_hash_differs() {
    // Arrange
    let cache = tempfile::tempdir().unwrap();
    let transport = ScriptedTransport::new();
    let wrong = b"not the tools".to_vec();
    transport.then(ok(wrong.clone()));

    // Act
    let error = fetch(&transport, &download(), cache.path()).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 11);
    assert_eq!(
        error.to_string(),
        format!(
            "[sdk] the download of {FILE} has SHA-256 {}, not the pinned {} — run it again; if it repeats, report it",
            sha256_hex(&wrong),
            download().sha256
        )
    );
    assert!(fs::list(&downloads(&cache)).unwrap().is_empty());
}

/// Writes `body` as a 2xx answer, then makes `directory` read-only, so that the `.partial` in it
/// cannot be deleted. `ScriptedTransport` has no hook between the stream and the answer.
#[cfg(unix)]
#[derive(Debug)]
struct ReadOnlyAfterStream {
    body: Vec<u8>,
    directory: PathBuf,
}

#[cfg(unix)]
impl droidless_http::Transport for ReadOnlyAfterStream {
    fn send(&self, _request: &droidless_http::Request) -> core::result::Result<Response, Failure> {
        Err(Failure::Network(droidless_core::Error::new(
            Stage::Run,
            "fetch streams; it never sends",
        )))
    }

    fn stream(
        &self,
        _request: &droidless_http::Request,
        sink: &mut dyn std::io::Write,
    ) -> core::result::Result<Response, Failure> {
        use std::os::unix::fs::PermissionsExt;
        sink.write_all(&self.body).unwrap();
        std::fs::set_permissions(&self.directory, std::fs::Permissions::from_mode(0o555)).unwrap();
        Ok(ok(Vec::new()))
    }
}

// A read-only directory does not stop root: under root (CI's Linux containers) the delete
// succeeds, and the failed delete is not exercised there.
#[cfg(unix)]
#[test]
fn fetch_reports_the_hash_mismatch_when_the_partial_cannot_be_deleted() {
    // Arrange
    use std::os::unix::fs::PermissionsExt;
    let cache = tempfile::tempdir().unwrap();
    fs::create_dirs(&downloads(&cache)).unwrap();
    let wrong = b"not the tools".to_vec();
    let transport = ReadOnlyAfterStream {
        body: wrong.clone(),
        directory: downloads(&cache),
    };

    // Act
    let result = fetch(&transport, &download(), cache.path());

    // Assert
    std::fs::set_permissions(downloads(&cache), std::fs::Permissions::from_mode(0o755)).unwrap();
    let error = result.unwrap_err();
    assert_eq!(error.exit_code(), 11);
    assert_eq!(
        error.to_string(),
        format!(
            "[sdk] the download of {FILE} has SHA-256 {}, not the pinned {} — run it again; if it repeats, report it",
            sha256_hex(&wrong),
            download().sha256
        )
    );
}

#[test]
fn fetch_reuses_a_cached_file_when_its_hash_matches() {
    // Arrange
    let cache = tempfile::tempdir().unwrap();
    fs::create_dirs(&downloads(&cache)).unwrap();
    let cached = downloads(&cache).join(FILE);
    fs::create_file(&cached, &tools_zip()).unwrap();
    let transport = ScriptedTransport::new();

    // Act
    let path = fetch(&transport, &download(), cache.path()).unwrap();

    // Assert
    assert_eq!(path, cached);
    assert!(transport.sent().is_empty());
}

#[test]
fn fetch_downloads_again_when_the_cached_file_has_another_hash() {
    // Arrange
    let cache = tempfile::tempdir().unwrap();
    fs::create_dirs(&downloads(&cache)).unwrap();
    fs::create_file(&downloads(&cache).join(FILE), b"damaged").unwrap();
    let transport = ScriptedTransport::new();
    transport.then(ok(tools_zip()));

    // Act
    let path = fetch(&transport, &download(), cache.path()).unwrap();

    // Assert
    assert_eq!(fs::read(&path).unwrap(), tools_zip());
    assert_eq!(transport.sent().len(), 1);
}

#[test]
fn fetch_is_exit_11_and_leaves_nothing_when_google_answers_an_error() {
    // Arrange
    let cache = tempfile::tempdir().unwrap();
    let transport = ScriptedTransport::new();
    transport.then(Response {
        status: 404,
        headers: Vec::new(),
        body: b"gone".to_vec(),
    });

    // Act
    let error = fetch(&transport, &download(), cache.path()).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 11);
    assert!(error.cause().contains("404"), "{}", error.cause());
    assert!(fs::list(&downloads(&cache)).unwrap().is_empty());
}

#[test]
fn fetch_leaves_nothing_when_the_network_fails() {
    // Arrange
    let cache = tempfile::tempdir().unwrap();
    let transport = ScriptedTransport::new();
    transport.then_failure(Failure::Network(droidless_core::Error::new(
        Stage::Run,
        "the network failed",
    )));

    // Act
    let error = fetch(&transport, &download(), cache.path()).unwrap_err();

    // Assert
    assert_eq!(error.cause(), "the network failed");
    assert!(fs::list(&downloads(&cache)).unwrap().is_empty());
}

#[test]
fn tools_download_picks_the_arm64_mac_zip_when_on_apple_silicon() {
    // Arrange
    let pins = pins();
    let platform = Platform {
        os: Os::Macos,
        arch: Arch::Aarch64,
    };

    // Act
    let download = tools_download(platform, &pins).unwrap();

    // Assert
    assert_eq!(download.sha256, pins.cmdline_tools_sha256_mac_arm64);
    assert_eq!(
        download.file,
        "commandlinetools-mac_arm64-15859902_latest.zip"
    );
    assert_eq!(
        download.url,
        "https://dl.google.com/android/repository/commandlinetools-mac_arm64-15859902_latest.zip"
    );
}

#[test]
fn tools_download_picks_the_other_zips_when_on_linux_or_an_intel_mac() {
    // Arrange
    let pins = pins();
    let linux = Platform {
        os: Os::Linux,
        arch: Arch::X86_64,
    };
    let intel = Platform {
        os: Os::Macos,
        arch: Arch::X86_64,
    };

    // Act
    let on_linux = tools_download(linux, &pins).unwrap();
    let on_intel = tools_download(intel, &pins).unwrap();

    // Assert
    assert_eq!(on_linux.sha256, pins.cmdline_tools_sha256_linux);
    assert_eq!(on_linux.file, "commandlinetools-linux-15859902_latest.zip");
    assert_eq!(on_intel.sha256, pins.cmdline_tools_sha256_mac_x86_64);
    assert_eq!(
        on_intel.url,
        "https://dl.google.com/android/repository/commandlinetools-mac_x86_64-15859902_latest.zip"
    );
}

#[test]
fn tools_download_is_refused_when_the_host_has_no_build_tools() {
    // Arrange
    let windows = Platform {
        os: Os::Windows,
        arch: Arch::X86_64,
    };

    // Act
    let error = tools_download(windows, &pins()).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 11);
    assert_eq!(error.cause(), "droidless builds on Linux and macOS");
}

#[test]
fn install_tools_puts_the_tools_in_cmdline_tools_latest_when_given_the_zip() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let zip = dir.path().join("tools.zip");
    fs::create_file(&zip, &tools_zip()).unwrap();
    let sdk = dir.path().join("sdk");

    // Act
    install_tools(&zip, &sdk).unwrap();

    // Assert
    let latest = sdk.join("cmdline-tools").join("latest");
    let sdkmanager = latest.join("bin").join("sdkmanager");
    assert_eq!(fs::read(&sdkmanager).unwrap(), b"#!/bin/sh\n");
    assert!(latest.join("source.properties").exists());
    #[cfg(unix)]
    assert!(fs::is_executable_file(&sdkmanager));
}

#[test]
fn sdkmanager_inherits_the_terminal_when_licences_are_at_the_terminal() {
    // Arrange
    let sdk = Path::new("sdk");

    // Act
    let command = sdkmanager(sdk, &jdk(), &one_package(), Licences::AtTerminal, &[]);

    // Assert
    assert_eq!(command.streams, Streams::Inherited);
    assert!(command.stdin.is_none());
    assert_eq!(command.env_policy, EnvPolicy::Tool);
    assert_eq!(
        command.env,
        vec![("JAVA_HOME".to_owned(), "jdk-home".to_owned())]
    );
}

#[test]
fn sdkmanager_answers_y_on_stdin_and_streams_to_stderr_when_accepted_by_flag() {
    // Arrange
    let sdk = Path::new("sdk");

    // Act
    let command = sdkmanager(sdk, &jdk(), &one_package(), Licences::AcceptedByFlag, &[]);

    // Assert
    assert_eq!(command.streams, Streams::Stderr);
    let stdin = command.stdin.as_ref().map(|bytes| bytes.to_vec());
    assert_eq!(stdin, Some(b"y\n".repeat(64)));
}

#[test]
fn sdkmanager_passes_sdk_root_and_packages_when_two_are_missing() {
    // Arrange
    let sdk = Path::new("sdk");
    let packages = names(&["platforms;android-36", "build-tools;36.0.0"]);

    // Act
    let command = sdkmanager(sdk, &jdk(), &packages, Licences::AtTerminal, &[]);

    // Assert
    let program = Path::new("sdk")
        .join("cmdline-tools")
        .join("latest")
        .join("bin")
        .join("sdkmanager");
    assert_eq!(command.program, program.display().to_string());
    assert_eq!(
        command.args,
        vec![
            format!("--sdk_root={}", sdk.display()),
            "--install".to_owned(),
            "platforms;android-36".to_owned(),
            "build-tools;36.0.0".to_owned(),
        ]
    );
}

#[test]
fn sdkmanager_never_sees_a_custom_upload_key_name_when_it_is_exported() {
    // Arrange
    let scrub = ["MY_KEY".to_owned(), "MY_KEY_PASSWORD".to_owned()];
    let parent = Env::from_pairs([
        ("MY_KEY", "a2V5c3RvcmU="),
        ("MY_KEY_FILE", "/keys/upload.p12"),
        ("MY_KEY_PASSWORD", "hunter2-store-password"),
        ("MY_KEY_PASSWORD_FILE", "/keys/password"),
        ("PATH", "/bin"),
    ]);

    // Act
    let commands = [Licences::AtTerminal, Licences::AcceptedByFlag]
        .map(|licences| sdkmanager(Path::new("sdk"), &jdk(), &one_package(), licences, &scrub));

    // Assert
    for command in &commands {
        let names: Vec<String> = child_env(&parent, command)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(names, ["DROIDLESS_NO_SECRET_STORE", "JAVA_HOME", "PATH"]);
    }
}

#[test]
fn run_sdkmanager_is_ok_when_it_exits_zero() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then(exited(0));
    let command = sdkmanager(
        Path::new("sdk"),
        &jdk(),
        &one_package(),
        Licences::AtTerminal,
        &[],
    );

    // Act
    let result = run_sdkmanager(&runner, &command);

    // Assert
    assert!(result.is_ok());
    assert_eq!(runner.ran(), vec![command]);
}

#[test]
fn run_sdkmanager_is_exit_11_when_it_cannot_be_started() {
    // Arrange: nothing scripted, so the run cannot start.
    let runner = ScriptedProcessRunner::new();
    let command = sdkmanager(
        Path::new("sdk"),
        &jdk(),
        &one_package(),
        Licences::AtTerminal,
        &[],
    );
    // Act
    let error = run_sdkmanager(&runner, &command).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 11, "{error}");
    assert!(
        error.to_string().starts_with("[sdk] could not run "),
        "{error}"
    );
}

#[test]
fn run_sdkmanager_is_exit_11_when_it_fails() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then(exited(1));
    let command = sdkmanager(
        Path::new("sdk"),
        &jdk(),
        &one_package(),
        Licences::AtTerminal,
        &[],
    );

    // Act
    let error = run_sdkmanager(&runner, &command).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 11);
    assert_eq!(
        error.to_string(),
        "[sdk] sdkmanager failed with exit 1 — read its output above; if you declined a licence, nothing was installed"
    );
}
