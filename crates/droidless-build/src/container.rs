//! The build container (M7b D9): the project's Gradle wrapper run in a `linux/amd64` image with the
//! SDK pack mounted read-only, Gradle's cache in a volume of its own, and nothing secret. Everything
//! after Gradle (finding the bundle, checking it, keeping it) stays on the host.

use std::path::{Component, Path};
use std::time::Duration;

use droidless_core::{Arch, Command, Error, Os, Platform, Result, Stage, Streams, fs};
use droidless_sdk::{Docker, PACK_PATH, PACK_VOLUME};

use crate::gradle::{bundle_task, gradle_failed};

/// Where the project is mounted, and the container's working directory.
const WORK: &str = "/work";
/// The named volume that holds Gradle's cache: never the host's `~/.gradle`, which may hold
/// another system's files and credentials.
const GRADLE_VOLUME: &str = "droidless-gradle";
/// Where [`GRADLE_VOLUME`] is mounted: the image's `GRADLE_USER_HOME`.
const GRADLE_HOME: &str = "/gradle";
/// `docker run`'s own exit when it could not start the container at all.
const DOCKER_FAILED: i32 = 125;
/// The container's init's exit when the command it runs cannot be executed.
const CANNOT_EXECUTE: i32 = 126;
/// How long the check that the system runs `linux/amd64` programs may take, emulated.
const PROBE_TIMEOUT: Duration = Duration::from_secs(120);

/// What the build container runs.
#[derive(Debug)]
pub struct BuildContainer<'a> {
    /// The image: droidless's own, or the one `droidless.yml` names.
    pub image: &'a str,
    pub project: &'a Path,
    pub module: &'a str,
    pub variant: &'a str,
    /// The init script, written under the project before the build.
    pub init_script: &'a Path,
    /// The user and group ids the container runs as: Linux's own, so the files Gradle writes are
    /// the user's; `None` elsewhere and under rootless Docker.
    pub user: Option<(u32, u32)>,
}

/// The `docker run` that builds the bundle (D9). Docker's CLI gets only the variables that reach
/// its daemon, and the container only the SDK's and Gradle's places: no secret, no host SDK or
/// JDK. Its output goes to droidless's stderr.
///
/// # Errors
///
/// Fails in the `run` stage when the project's path holds a `,` (pre-flight 34) or the init script
/// is not in the project, in the `build` stage when the project has no wrapper, and in the
/// `config` stage when the module or the variant is not a name Gradle takes.
pub fn build_container_command(docker: &Docker<'_>, build: &BuildContainer<'_>) -> Result<Command> {
    let task = bundle_task(build.module, build.variant)?;
    let project = fs::canonicalize(build.project)?;
    let script = in_work(&project, &fs::canonicalize(build.init_script)?)?;
    if !fs::exists(&project.join("gradlew")) {
        return Err(Error::new(
            Stage::Build,
            format!("{} has no Gradle wrapper (gradlew)", project.display()),
        )
        .with_fix("add one with gradle wrapper"));
    }
    let mut command = docker
        .command()
        .arg("run")
        .arg("--rm")
        .arg("--init")
        .arg("--platform")
        .arg("linux/amd64")
        .arg("--network")
        .arg("bridge")
        .arg("--mount")
        .arg(bind(&project, WORK)?)
        .arg("-w")
        .arg(WORK)
        .arg("-v")
        .arg(format!("{PACK_VOLUME}:{PACK_PATH}:ro"))
        .arg("-v")
        .arg(format!("{GRADLE_VOLUME}:{GRADLE_HOME}"))
        .arg("-e")
        .arg(format!("ANDROID_HOME={PACK_PATH}"))
        .arg("-e")
        .arg(format!("ANDROID_SDK_ROOT={PACK_PATH}"))
        .arg("-e")
        .arg(format!("GRADLE_USER_HOME={GRADLE_HOME}"))
        .arg("-e")
        .arg("HOME=/tmp");
    if let Some((user, group)) = build.user {
        command = command.arg("--user").arg(format!("{user}:{group}"));
    }
    Ok(command
        .arg(build.image)
        .arg("./gradlew")
        .arg("--no-daemon")
        .arg("--init-script")
        .arg(script)
        .arg("--console=plain")
        .arg("-Pandroid.builder.sdkDownload=false")
        .arg(task)
        .streams(Streams::Stderr))
}

/// The error for a build container that exited with `status`: Docker's own failure to start it,
/// a wrapper the container cannot execute, a Linux system that cannot run `linux/amd64` programs
/// (D12, pre-flight 32), else Gradle's failure. On a Linux host that is not x86-64 a short
/// container of `image` tells the third from the fourth; macOS's Docker always emulates amd64.
#[must_use]
pub fn build_container_failed(
    docker: &Docker<'_>,
    image: &str,
    status: i32,
    host: Platform,
) -> Error {
    if status == DOCKER_FAILED {
        return Error::new(
            Stage::Run,
            format!("docker could not start the build container (exit {status})"),
        )
        .with_fix("read docker's output above, then run it again");
    }
    if status == CANNOT_EXECUTE {
        // As on the host: a wrapper unpacked from a ZIP loses its execute bit.
        return Error::new(
            Stage::Build,
            format!("the build container could not run ./gradlew (exit {status})"),
        )
        .with_fix(
            "check that gradlew can run (chmod +x gradlew), then run droidless run --from build",
        );
    }
    if host.os == Os::Linux && host.arch != Arch::X86_64 && cannot_exec_amd64(docker, image) {
        return Error::new(
            Stage::Run,
            "this system's docker cannot run linux/amd64 programs (exec format error)",
        )
        .with_fix(
            "install amd64 emulation for docker with binfmt (docker run --privileged --rm \
             tonistiigi/binfmt --install amd64), then run it again",
        );
    }
    gradle_failed(status)
}

/// Whether `image` fails to run `true` with an `exec format error`. A check that cannot itself be
/// run says no: it only names the cause of a failure already seen.
fn cannot_exec_amd64(docker: &Docker<'_>, image: &str) -> bool {
    let probe = docker
        .command()
        .arg("run")
        .arg("--rm")
        .arg("--pull")
        .arg("never")
        .arg("--platform")
        .arg("linux/amd64")
        .arg("--network")
        .arg("none")
        .arg(image)
        .arg("true")
        .timeout(PROBE_TIMEOUT);
    docker.runner().run(&probe).is_ok_and(|output| {
        output.status != 0
            && String::from_utf8_lossy(&output.stderr)
                .to_ascii_lowercase()
                .contains("exec format error")
    })
}

/// `file`, under `project`, as the container sees it under [`WORK`].
fn in_work(project: &Path, file: &Path) -> Result<String> {
    let outside = || {
        Error::new(
            Stage::Run,
            format!(
                "the init script {} is not in the project {}",
                file.display(),
                project.display()
            ),
        )
        .with_fix("report this")
    };
    let relative = file.strip_prefix(project).map_err(|_| outside())?;
    let mut path = WORK.to_owned();
    for part in relative.components() {
        let Component::Normal(name) = part else {
            return Err(outside());
        };
        path.push('/');
        path.push_str(&name.to_string_lossy());
    }
    Ok(path)
}

/// `--mount`'s value binding `source` at `target`. Docker splits it at `,`, so a path holding one
/// cannot be bound; a `:` it takes (pre-flight 34).
fn bind(source: &Path, target: &str) -> Result<String> {
    let shown = source.display().to_string();
    if shown.contains(',') {
        return Err(
            Error::new(Stage::Run, format!("{shown} cannot be mounted by docker"))
                .with_fix("move the project"),
        );
    }
    Ok(format!("type=bind,source={shown},target={target}"))
}

#[cfg(test)]
#[path = "container_test.rs"]
mod tests;
