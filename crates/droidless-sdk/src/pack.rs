//! The SDK pack (M7b D5–D7): the named volume `droidless-sdk`, which holds a Linux Android SDK and
//! `droidless-pack.json` at its root, and which the containers mount at `/opt/android-sdk`. It is
//! filled in a container with Google's tools, the licences answered by the user (D6), or copied
//! from a Linux SDK the user already has (D7).

use std::path::{Path, PathBuf};
use std::time::Duration;

use droidless_artifact::extract_zip;
use droidless_core::{Command, Error, Output, Result, Stage, Streams, fs, quoted};
use serde::{Deserialize, Serialize};

use crate::docker::ASK_TIMEOUT;
use crate::install::{ANSWERS, LIMITS};
use crate::{Docker, Installed, Licences, Needs, installed, missing};

/// The named volume that holds the SDK pack.
pub const PACK_VOLUME: &str = "droidless-sdk";
/// Where the containers mount the SDK pack.
pub const PACK_PATH: &str = "/opt/android-sdk";

/// The manifest's name, at the pack's root.
const MANIFEST: &str = "droidless-pack.json";
/// The id the manifest gives the command-line tools.
pub const PACK_TOOLS: &str = "cmdline-tools;latest";
/// The droidless that writes a manifest, as its `droidless` says.
pub const PACK_DROIDLESS: &str = env!("CARGO_PKG_VERSION");
/// The most of Docker's or `serde_json`'s words an error quotes.
const QUOTED_MAX: usize = 200;
/// How long a short container (a read or a write of the manifest) may take, emulated.
const SHORT_RUN: Duration = Duration::from_secs(120);

/// `droidless-pack.json`: what the pack holds, as `sdkmanager` ids, and where it came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackManifest {
    pub packages: Vec<String>,
    pub source: PackSource,
    /// RFC 3339, from the command's clock.
    pub created_at: String,
    /// The version of droidless that wrote it: reported, never compared (pre-flight 28).
    pub droidless: String,
}

/// How the pack was filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackSource {
    /// `setup --docker --download`: Google's tools in a container.
    Download,
    /// `setup --docker --sdk <path>`: a Linux SDK copied in.
    Copy,
}

/// What `docker` found of the pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackState {
    /// No volume `droidless-sdk`.
    Absent,
    /// A volume with no manifest: a fill that was interrupted.
    NoManifest,
    Filled(PackManifest),
}

/// Whether the volume `droidless-sdk` exists: `docker volume inspect`, exit 1 meaning absent. It
/// is asked before any `docker run -v droidless-sdk:…`, which would create the volume
/// (pre-flight 10).
///
/// # Errors
///
/// Fails in the `run` stage when `docker` cannot be run or fails otherwise.
pub fn pack_exists(docker: &Docker<'_>) -> Result<bool> {
    let inspect = docker
        .command()
        .arg("volume")
        .arg("inspect")
        .arg(PACK_VOLUME)
        .timeout(ASK_TIMEOUT);
    let output = docker.runner().run(&inspect)?;
    match output.status {
        0 => Ok(true),
        1 => Ok(false),
        status => Err(failed("inspect the SDK pack", status, &output)),
    }
}

/// Whether the container that reads the pack may pull its image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pull {
    /// The image must be here: droidless's own, which it builds and never pulls.
    Never,
    /// Docker pulls the image when it is not here: a project's own `image:`, which the build
    /// container would pull too. The read then has no time limit, as a pull may be long.
    Missing,
}

/// The pack and its manifest, read with `image`, which is built nowhere here and pulled only as
/// `pull` allows. The volume is never created: an absent one is [`PackState::Absent`] with no
/// container run.
///
/// # Errors
///
/// Fails in the `run` stage when `docker` fails or the manifest is not valid.
pub fn pack_state(docker: &Docker<'_>, image: &str, pull: Pull) -> Result<PackState> {
    if !pack_exists(docker)? {
        return Ok(PackState::Absent);
    }
    let mut cat = docker.command().arg("run").arg("--rm");
    if pull == Pull::Never {
        cat = cat.arg("--pull").arg("never").timeout(SHORT_RUN);
    }
    let cat = cat
        .arg("--platform")
        .arg("linux/amd64")
        .arg("-v")
        .arg(format!("{PACK_VOLUME}:{PACK_PATH}:ro"))
        .arg(image)
        .arg("cat")
        .arg(format!("{PACK_PATH}/{MANIFEST}"));
    let output = docker.runner().run(&cat)?;
    match output.status {
        0 => serde_json::from_slice(&output.stdout)
            .map(PackState::Filled)
            .map_err(|e| {
                Error::new(
                    Stage::Run,
                    format!(
                        "the SDK pack's manifest cannot be read: {}",
                        quoted(&e.to_string(), QUOTED_MAX)
                    ),
                )
                .with_fix("run droidless setup --docker --download again")
            }),
        // `cat`'s own exit: the file is not there.
        1 => Ok(PackState::NoManifest),
        status => Err(failed("read the SDK pack", status, &output)),
    }
}

/// The pack's manifest; `None` when there is no pack.
///
/// # Errors
///
/// Fails in the `run` stage when the pack has no manifest, or as [`pack_state`] does.
pub fn read_pack(docker: &Docker<'_>, image: &str, pull: Pull) -> Result<Option<PackManifest>> {
    match pack_state(docker, image, pull)? {
        PackState::Absent => Ok(None),
        PackState::NoManifest => Err(no_manifest()),
        PackState::Filled(manifest) => Ok(Some(manifest)),
    }
}

/// The pack's manifest, once the pack holds every package `needs` names (D5). The packages
/// decide; the droidless that wrote it does not.
///
/// # Errors
///
/// Fails in the `run` stage when there is no pack, when it has no manifest, when it lacks a
/// package, or as [`pack_state`] does.
pub fn require_pack(
    docker: &Docker<'_>,
    image: &str,
    needs: &Needs,
    pull: Pull,
) -> Result<PackManifest> {
    let manifest = read_pack(docker, image, pull)?.ok_or_else(no_pack)?;
    let lacks = missing(needs, &Installed::from_ids(&manifest.packages));
    if !lacks.is_empty() {
        return Err(Error::new(
            Stage::Run,
            format!("the SDK pack lacks {}", lacks.join(", ")),
        )
        .with_fix("run droidless setup --docker --download"));
    }
    Ok(manifest)
}

/// Fails when there is no SDK pack, asking only `docker volume inspect`: for when the pack cannot
/// be read yet, its image not being built.
///
/// # Errors
///
/// Fails in the `run` stage when there is no pack, or as [`pack_exists`] does.
pub fn require_pack_volume(docker: &Docker<'_>) -> Result<()> {
    if pack_exists(docker)? {
        Ok(())
    } else {
        Err(no_pack())
    }
}

/// What the pack's directories hold, as `sdkmanager` ids in [`Installed`]'s order: read from the
/// volume itself, as D7 reads a copied SDK, so a package `sdkmanager` skipped is not claimed. The
/// pack must exist and `image` be there; it is never pulled.
///
/// # Errors
///
/// Fails in the `run` stage when `docker` fails.
pub fn pack_packages(docker: &Docker<'_>, image: &str) -> Result<Vec<String>> {
    let list = docker
        .command()
        .arg("run")
        .arg("--rm")
        .arg("--pull")
        .arg("never")
        .arg("--platform")
        .arg("linux/amd64")
        .arg("-v")
        .arg(format!("{PACK_VOLUME}:{PACK_PATH}:ro"))
        .arg(image)
        .arg("sh")
        .arg("-c")
        .arg(format!(
            "cd {PACK_PATH} && for d in platforms/* build-tools/* ndk/* cmake/*; do if [ -d \"$d\" ]; \
             then echo \"$d\"; fi; done; if [ -e cmdline-tools/latest/bin/sdkmanager ]; then \
             echo cmdline-tools/latest; fi"
        ))
        .timeout(SHORT_RUN);
    let output = docker.runner().run(&list)?;
    if output.status != 0 {
        return Err(failed("list the SDK pack", output.status, &output));
    }
    let listed: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.trim().split_once('/'))
        .map(|(kind, name)| format!("{kind};{name}"))
        .collect();
    Ok(ids(&Installed::from_ids(&listed)))
}

/// Unpacks the Linux tools zip into `<cache>/pack-tools`, removing what an earlier fill left
/// there first (pre-flight 13), and returns that directory.
///
/// # Errors
///
/// Fails in the `sdk` stage when the zip is unreadable or hostile, and when the old directory
/// cannot be removed.
pub fn unpack_tools(zip: &Path, cache: &Path) -> Result<PathBuf> {
    let dest = cache.join("pack-tools");
    fs::remove_tree(&dest)?;
    extract_zip(zip, &dest, 1, LIMITS)?;
    Ok(dest)
}

/// The container that fills the pack (D6): the tools in `tools`, when given, copied to
/// `cmdline-tools/latest`, then `packages` installed by that `sdkmanager`. With the licences at
/// the terminal it shares droidless's streams, so Google's prompt is the user's, and gets `-t` only
/// when droidless's stdout is a terminal too (`stdout_terminal`; stdin is one, or the licences
/// could not be at it); accepted by flag, every question is answered `y` on its stdin and its
/// output goes to droidless's stderr.
///
/// # Errors
///
/// Fails in the `sdk` stage when `tools` cannot be bound.
pub fn fill_pack(
    docker: &Docker<'_>,
    image: &str,
    tools: Option<&Path>,
    packages: &[String],
    licences: Licences,
    stdout_terminal: bool,
) -> Result<Command> {
    let latest = format!("{PACK_PATH}/cmdline-tools/latest");
    let mut steps = Vec::new();
    let mut command = docker
        .command()
        .arg("run")
        .arg("--rm")
        .arg("--platform")
        .arg("linux/amd64")
        .arg("-i");
    if licences == Licences::AtTerminal && stdout_terminal {
        command = command.arg("-t");
    }
    if let Some(tools) = tools {
        command = command.arg("--mount").arg(bind(tools, "/tools", true)?);
        steps.push(format!("mkdir -p {PACK_PATH}/cmdline-tools"));
        steps.push(format!("cp -a /tools/. {latest}"));
    }
    if !packages.is_empty() {
        steps.push(format!(
            "{latest}/bin/sdkmanager --sdk_root={PACK_PATH} --install \"$@\""
        ));
    }
    command = command
        .arg("-v")
        .arg(format!("{PACK_VOLUME}:{PACK_PATH}"))
        .arg(image)
        .arg("sh")
        .arg("-c")
        .arg(steps.join(" && "))
        .arg("sh");
    for package in packages {
        command = command.arg(package.clone());
    }
    Ok(match licences {
        Licences::AtTerminal => command.streams(Streams::Inherited),
        Licences::AcceptedByFlag => command
            .streams(Streams::Stderr)
            .stdin_bytes(b"y\n".repeat(ANSWERS)),
    })
}

/// Writes `manifest` to the pack's root from a short container, the JSON on its stdin (D6).
///
/// # Errors
///
/// Fails in the `run` stage when `docker` fails.
pub fn write_pack_manifest(
    docker: &Docker<'_>,
    image: &str,
    manifest: &PackManifest,
) -> Result<()> {
    let json = serde_json::to_vec_pretty(manifest).map_err(|e| {
        Error::new(
            Stage::Run,
            format!("the SDK pack's manifest cannot be written: {e}"),
        )
        .with_fix("report this as a bug")
    })?;
    let write = docker
        .command()
        .arg("run")
        .arg("--rm")
        .arg("-i")
        .arg("--platform")
        .arg("linux/amd64")
        .arg("-v")
        .arg(format!("{PACK_VOLUME}:{PACK_PATH}"))
        .arg(image)
        .arg("sh")
        .arg("-c")
        .arg(format!("cat > {PACK_PATH}/{MANIFEST}"))
        .stdin_bytes(json)
        .timeout(SHORT_RUN);
    let output = docker.runner().run(&write)?;
    if output.status != 0 {
        return Err(failed(
            "write the SDK pack's manifest",
            output.status,
            &output,
        ));
    }
    Ok(())
}

/// Copies the Linux SDK at `sdk` into the pack and writes its manifest, `created_at` being now
/// (D7). The path is made canonical first: a relative one would name a volume.
///
/// # Errors
///
/// Fails in the `sdk` stage when `sdk` is not a directory, is not a Linux SDK or cannot be bound,
/// and in the `run` stage when `docker` fails.
pub fn copy_into_pack(
    docker: &Docker<'_>,
    image: &str,
    sdk: &Path,
    created_at: &str,
) -> Result<()> {
    let sdk = check_linux_sdk(sdk)?;
    let copy = docker
        .command()
        .arg("run")
        .arg("--rm")
        .arg("--platform")
        .arg("linux/amd64")
        .arg("--mount")
        .arg(bind(&sdk, "/from", true)?)
        .arg("-v")
        .arg(format!("{PACK_VOLUME}:{PACK_PATH}"))
        .arg(image)
        .arg("cp")
        .arg("-a")
        .arg("/from/.")
        .arg(format!("{PACK_PATH}/"))
        .streams(Streams::Stderr);
    let output = docker.runner().run(&copy)?;
    if output.status != 0 {
        return Err(Error::new(
            Stage::Run,
            format!(
                "docker could not copy {} into the SDK pack (exit {})",
                sdk.display(),
                output.status
            ),
        )
        .with_fix("read docker's output above, then run it again"));
    }
    let manifest = PackManifest {
        packages: ids(&installed(&sdk)?),
        source: PackSource::Copy,
        created_at: created_at.to_owned(),
        droidless: PACK_DROIDLESS.to_owned(),
    };
    write_pack_manifest(docker, image, &manifest)
}

/// `sdk`, canonical, once it is a directory holding Linux tools (D7).
///
/// # Errors
///
/// Fails in the `sdk` stage when it is not a directory or not a Linux SDK.
pub fn check_linux_sdk(sdk: &Path) -> Result<PathBuf> {
    if !fs::is_dir(sdk) {
        return Err(
            Error::new(Stage::Sdk, format!("{} is not a directory", sdk.display()))
                .with_fix("pass the directory of a Linux Android SDK"),
        );
    }
    let sdk = fs::canonicalize(sdk)?;
    if !is_linux_sdk(&sdk)? {
        return Err(Error::new(
            Stage::Sdk,
            format!(
                "{} is not a Linux SDK; a container needs Linux tools",
                sdk.display()
            ),
        )
        .with_fix("run droidless setup --docker --download"));
    }
    Ok(sdk)
}

/// Whether the SDK at `sdk` holds Linux tools: at least one `build-tools/<v>/aapt2`, and every
/// one an ELF binary.
///
/// # Errors
///
/// Fails when `build-tools` or an `aapt2` cannot be read.
pub fn is_linux_sdk(sdk: &Path) -> Result<bool> {
    let mut found = false;
    for version in fs::list(&sdk.join("build-tools"))? {
        let aapt2 = version.join("aapt2");
        if !fs::exists(&aapt2) {
            continue;
        }
        if fs::open(&aapt2)?.read_at(0, 4)? != b"\x7fELF" {
            return Ok(false);
        }
        found = true;
    }
    Ok(found)
}

/// What `have` holds, as `sdkmanager` ids: the platforms, the build tools, each NDK, each CMake,
/// then the command-line tools.
fn ids(have: &Installed) -> Vec<String> {
    let mut ids: Vec<String> = have
        .platforms
        .iter()
        .map(|level| format!("platforms;android-{level}"))
        .chain(have.build_tools.iter().map(|v| format!("build-tools;{v}")))
        .chain(have.ndk.iter().map(|v| format!("ndk;{v}")))
        .chain(have.cmake.iter().map(|v| format!("cmake;{v}")))
        .collect();
    if have.cmdline_tools {
        ids.push(PACK_TOOLS.to_owned());
    }
    ids
}

/// `--mount`'s value for `source` at `target`. Docker splits it at `,`, so a path holding one is
/// refused (pre-flight 34).
fn bind(source: &Path, target: &str, readonly: bool) -> Result<String> {
    let shown = source.display().to_string();
    if shown.contains(',') {
        return Err(Error::new(
            Stage::Sdk,
            format!("{shown} holds a comma, which docker's --mount cannot take"),
        )
        .with_fix("move it to a path without one"));
    }
    let mode = if readonly { ",readonly" } else { "" };
    Ok(format!("type=bind,source={shown},target={target}{mode}"))
}

fn no_pack() -> Error {
    Error::new(Stage::Run, "there is no SDK pack").with_fix(
        "run droidless setup --docker --download, or droidless setup --docker --sdk <linux sdk>",
    )
}

fn no_manifest() -> Error {
    Error::new(Stage::Run, "the SDK pack has no manifest")
        .with_fix("run droidless setup --docker --download again")
}

/// A `docker` command that did not do `what`, with the first line it wrote on stderr, quoted so
/// that it can never add a second ` — ` to the error (golden rule 8).
fn failed(what: &str, status: i32, output: &Output) -> Error {
    let said = String::from_utf8_lossy(&output.stderr);
    let first = quoted(said.lines().next().unwrap_or_default(), QUOTED_MAX);
    let cause = if first.is_empty() {
        format!("docker could not {what} (exit {status})")
    } else {
        format!("docker could not {what} (exit {status}): {first}")
    };
    Error::new(Stage::Run, cause).with_fix("check that Docker is running, then run it again")
}

#[cfg(test)]
#[path = "pack_test.rs"]
mod tests;
