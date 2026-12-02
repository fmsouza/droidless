use droidless_core::{Arch, Os, Platform, Stage};

use super::*;

fn platform(os: Os, arch: Arch) -> Platform {
    Platform { os, arch }
}

#[test]
fn require_native_build_host_is_exit_11_when_on_windows() {
    // Arrange
    let host = platform(Os::Windows, Arch::X86_64);

    // Act
    let error = require_native_build_host(host).unwrap_err();

    // Assert
    assert_eq!(error.stage(), Stage::Sdk);
    assert_eq!(error.exit_code(), 11);
    assert_eq!(error.cause(), "droidless builds on Linux and macOS");
    assert_eq!(error.fix(), Some("run the build in WSL or on a Mac"));
}

#[test]
fn require_native_build_host_is_exit_11_naming_docker_when_on_linux_aarch64() {
    // Arrange
    let host = platform(Os::Linux, Arch::Aarch64);

    // Act
    let error = require_native_build_host(host).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 11);
    assert_eq!(
        error.cause(),
        "Google ships no Android build-tools for Linux arm64"
    );
    assert_eq!(
        error.fix(),
        Some("use --docker, or build on x86_64 or macOS")
    );
}

#[test]
fn require_native_build_host_passes_when_on_linux_x86_64_or_macos_arm64() {
    // Arrange
    let hosts = [
        platform(Os::Linux, Arch::X86_64),
        platform(Os::Macos, Arch::Aarch64),
        platform(Os::Macos, Arch::X86_64),
    ];

    // Act
    let results: Vec<_> = hosts.into_iter().map(require_native_build_host).collect();

    // Assert
    assert!(results.iter().all(Result::is_ok));
}
