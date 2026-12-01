use droidless_core::{Arch, Error, Os, Platform, Result, Stage};

/// Refuses a native build where Google ships no build-tools: Windows, and Linux on ARM.
///
/// # Errors
///
/// Fails in the `sdk` stage on those two hosts.
pub fn require_native_build_host(platform: Platform) -> Result<()> {
    match (platform.os, platform.arch) {
        (Os::Windows, _) => Err(
            Error::new(Stage::Sdk, "droidless builds on Linux and macOS")
                .with_fix("run the build in WSL or on a Mac"),
        ),
        (Os::Linux, Arch::Aarch64) => Err(Error::new(
            Stage::Sdk,
            "Google ships no Android build-tools for Linux arm64",
        )
        .with_fix("use --docker, or build on x86_64 or macOS")),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "build_host_test.rs"]
mod tests;
