//! The Android command-line tools: downloaded from Google, checked against their pin, unpacked
//! into `<sdk>/cmdline-tools/latest`, and `sdkmanager` run from there (D2, D4, D36).

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use droidless_artifact::{ExtractLimits, extract_zip};
use droidless_core::{
    Arch, Command, EnvPolicy, Error, Os, Platform, ProcessRunner, Result, SdkPins, Stage, Streams,
    fs,
};
use droidless_http::{Method, Request, Transport, Url};
use sha2::{Digest, Sha256};

use crate::require_native_build_host;

/// Where Google's SDK repository serves its downloads.
pub const CMDLINE_TOOLS_BASE: &str = "https://dl.google.com/android/repository/";

/// What the unpacked tools may take: the real ones are a few hundred files.
pub(crate) const LIMITS: ExtractLimits = ExtractLimits {
    max_total: 1 << 30,
    max_entries: 20_000,
};

/// How many "y" answers a run of `sdkmanager` is given when the licences are accepted by flag:
/// more than Google has licences.
pub(crate) const ANSWERS: usize = 64;

/// The command-line tools zip for a system, and the SHA-256 it must have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolsDownload {
    pub file: String,
    pub url: String,
    pub sha256: String,
}

/// The pinned download for `platform` (D4).
///
/// # Errors
///
/// Fails in the `sdk` stage on a system Google ships no build-tools for.
pub fn tools_download(platform: Platform, pins: &SdkPins) -> Result<ToolsDownload> {
    require_native_build_host(platform)?;
    // The names are those of https://developer.android.com/studio, "Command line tools only",
    // checked 2026-12-01: `linux`, `mac_x86_64` and `mac_arm64`.
    let (name, sha256) = match (platform.os, platform.arch) {
        (Os::Macos, Arch::Aarch64) => ("mac_arm64", &pins.cmdline_tools_sha256_mac_arm64),
        (Os::Macos, _) => ("mac_x86_64", &pins.cmdline_tools_sha256_mac_x86_64),
        _ => ("linux", &pins.cmdline_tools_sha256_linux),
    };
    let file = format!(
        "commandlinetools-{name}-{}_latest.zip",
        pins.cmdline_tools_build
    );
    Ok(ToolsDownload {
        url: format!("{CMDLINE_TOOLS_BASE}{file}"),
        sha256: sha256.clone(),
        file,
    })
}

/// A sink that hashes what it writes.
struct Hashing<W: Write> {
    inner: W,
    hasher: Sha256,
}

impl<W: Write> Write for Hashing<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.inner.write_all(bytes)?;
        self.hasher.update(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn hex(digest: &[u8]) -> String {
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The SHA-256 of a file, lower-case hex, read a megabyte at a time.
fn file_sha256(path: &Path) -> Result<String> {
    const BLOCK: usize = 1 << 20;
    let mut file = fs::open(path)?;
    let mut hasher = Sha256::new();
    let mut offset = 0;
    while offset < file.len() {
        let bytes = file.read_at(offset, BLOCK)?;
        if bytes.is_empty() {
            break;
        }
        offset += u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        hasher.update(&bytes);
    }
    Ok(hex(&hasher.finalize()))
}

/// Puts the tools zip in `<cache>/downloads/<file>` and returns its path (D36). A file there with
/// the pinned hash is reused with no request; any other is replaced. The body is hashed as it is
/// written to `<file>.partial`, which is renamed when the hash matches and deleted when it does
/// not.
///
/// # Errors
///
/// Fails in the `sdk` stage when Google answers other than 2xx or the hash differs, and in the
/// stage of the failure when the network or the cache fails.
pub fn fetch(transport: &dyn Transport, download: &ToolsDownload, cache: &Path) -> Result<PathBuf> {
    let directory = cache.join("downloads");
    fs::create_dirs(&directory)?;
    let target = directory.join(&download.file);
    if fs::exists(&target) {
        if file_sha256(&target)? == download.sha256 {
            return Ok(target);
        }
        fs::remove(&target)?;
    }
    let partial = directory.join(format!("{}.partial", download.file));
    fs::remove(&partial)?;
    let request = Request::new(Method::Get, Url::parse(&download.url)?);
    let got = match stream_to(transport, &request, &partial, download) {
        Ok(got) => got,
        Err(error) => {
            let _ = fs::remove(&partial);
            return Err(error);
        }
    };
    if got != download.sha256 {
        // Best effort: the mismatch is what the user must hear, whatever the delete did.
        let _ = fs::remove(&partial);
        return Err(Error::new(
            Stage::Sdk,
            format!(
                "the download of {} has SHA-256 {got}, not the pinned {}",
                download.file, download.sha256
            ),
        )
        .with_fix("run it again; if it repeats, report it"));
    }
    fs::rename(&partial, &target)?;
    Ok(target)
}

/// Writes the answer to `partial`, which must not exist, and returns the SHA-256 of what came.
fn stream_to(
    transport: &dyn Transport,
    request: &Request,
    partial: &Path,
    download: &ToolsDownload,
) -> Result<String> {
    let file = fs::create_with_mode(partial, 0o644)?;
    let mut sink = Hashing {
        inner: file,
        hasher: Sha256::new(),
    };
    let response = transport.stream(request, &mut sink).map_err(Error::from)?;
    if !response.ok() {
        return Err(Error::new(
            Stage::Sdk,
            format!(
                "Google answered {} for the download of {}",
                response.status, download.file
            ),
        )
        .with_fix("run it again; if it repeats, report it"));
    }
    sink.inner.sync_all().map_err(|e| {
        Error::new(
            Stage::Sdk,
            format!("{} could not be written: {e}", partial.display()),
        )
        .with_fix("check that the cache has room and can be written")
    })?;
    Ok(hex(&sink.hasher.finalize()))
}

/// Unpacks the tools zip into `<sdk>/cmdline-tools/latest`, dropping the zip's own
/// `cmdline-tools` directory. The destination must not exist.
///
/// # Errors
///
/// Fails in the `sdk` stage when the zip is unreadable or hostile.
pub fn install_tools(zip: &Path, sdk: &Path) -> Result<()> {
    let tools = sdk.join("cmdline-tools");
    fs::create_dirs(&tools)?;
    extract_zip(zip, &tools.join("latest"), 1, LIMITS)?;
    Ok(())
}

/// Where the licences are answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Licences {
    /// `sdkmanager` asks the user at their terminal.
    AtTerminal,
    /// `--accept-licenses`: every question is answered yes.
    AcceptedByFlag,
}

/// The command that installs `packages` into `sdk` with the `sdkmanager` of the tools there,
/// kept from the variables named in `scrub` and their `_FILE` twins.
#[must_use]
pub fn sdkmanager(
    sdk: &Path,
    jdk: &crate::Jdk,
    packages: &[String],
    licences: Licences,
    scrub: &[String],
) -> Command {
    let program = ["cmdline-tools", "latest", "bin", "sdkmanager"]
        .iter()
        .fold(sdk.to_path_buf(), |path, part| path.join(part));
    let mut command = Command::new(program.display().to_string())
        .arg(format!("--sdk_root={}", sdk.display()))
        .arg("--install")
        .env("JAVA_HOME", jdk.home.display().to_string())
        .env_policy(EnvPolicy::Tool)
        .scrub(scrub.iter().cloned());
    for package in packages {
        command = command.arg(package.clone());
    }
    match licences {
        Licences::AtTerminal => command.streams(Streams::Inherited),
        Licences::AcceptedByFlag => command
            .streams(Streams::Stderr)
            .stdin_bytes(b"y\n".repeat(ANSWERS)),
    }
}

/// Runs the command [`sdkmanager`] built.
///
/// # Errors
///
/// Fails in the `sdk` stage when `sdkmanager` exits other than 0 or cannot be started.
pub fn run_sdkmanager(runner: &dyn ProcessRunner, command: &Command) -> Result<()> {
    let output = runner
        .run(command)
        .map_err(|e| e.restaged(Stage::Run, Stage::Sdk))?;
    if output.status == 0 {
        return Ok(());
    }
    Err(Error::new(
        Stage::Sdk,
        format!("sdkmanager failed with exit {}", output.status),
    )
    .with_fix("read its output above; if you declined a licence, nothing was installed"))
}

#[cfg(test)]
#[path = "install_test.rs"]
mod tests;
