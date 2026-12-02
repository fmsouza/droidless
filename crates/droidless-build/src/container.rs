//! The two containers of `--docker` (M7b D8). The build container (D9): the project's Gradle
//! wrapper run in a `linux/amd64` image with the SDK pack mounted read-only, Gradle's cache in a
//! volume of its own, and nothing secret; everything after Gradle (finding the bundle, checking
//! it, keeping it) stays on the host. The sign container (D11): droidless's own image, no network,
//! a read-only root, the upload key on its stdin only, and the stage's directory its one mount;
//! the host checks what it printed and what it signed.

use std::fmt::Write as _;
use std::path::{Component, Path};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use droidless_artifact::Certificate;
use droidless_core::{
    Arch, Command, Error, Os, Output, Platform, Random, Result, Secret, Stage, Streams, fs,
};
use droidless_sdk::{Docker, PACK_PATH, PACK_VOLUME, Pull, cannot_run_amd64};
use droidless_sign::{Signed, UploadKey, check_signed, sigalg, tool_failed};

use crate::gradle::{bundle_task, gradle_failed};

/// Where the project is mounted, and the container's working directory.
const WORK: &str = "/work";
/// The named volume that holds Gradle's cache: never the host's `~/.gradle`, which may hold
/// another system's files and credentials.
pub const GRADLE_VOLUME: &str = "droidless-gradle";
/// Where [`GRADLE_VOLUME`] is mounted: the image's `GRADLE_USER_HOME`.
const GRADLE_HOME: &str = "/gradle";
/// `docker run`'s own exit when it could not start the container at all.
const DOCKER_FAILED: i32 = 125;
/// The container's init's exit when the command it runs cannot be executed.
const CANNOT_EXECUTE: i32 = 126;
/// The container's init's exit when the command it runs is not there.
const NOT_FOUND: i32 = 127;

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
    /// Whether `image` is droidless's own, which is run only when it is here (`--pull never`),
    /// as the sign container's: never one pulled under its name.
    pub own_image: bool,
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
    let mut command = docker.command().arg("run").arg("--rm").arg("--init");
    if build.own_image {
        command = command.arg("--pull").arg("never");
    }
    command = command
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
/// a wrapper the container cannot execute or cannot see (on macOS, a directory Docker does not
/// share with its virtual machine is empty in the container), a Linux system that cannot run `linux/amd64`
/// programs (D12, pre-flight 32), else Gradle's failure. On a Linux host that is not x86-64 a
/// short container of `image` tells the third from the fourth, as [`Docker::require_amd64`] did
/// with the base before anything ran: a project's `image:` may still be one the system cannot
/// run. macOS's Docker always emulates amd64.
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
    if status == NOT_FOUND {
        // The host has a wrapper (the command checked): the container saw another directory, or
        // could not start the wrapper's shell. Only macOS's Docker runs in a virtual machine.
        let fix = if host.os == Os::Macos {
            "check that docker shares the project's directory with its virtual machine (colima \
             shares only your home directory by default), then run droidless run --from build"
        } else {
            "the image has no /bin/sh for gradlew's shebang, or the project directory is not \
             visible to docker; check both, then run droidless run --from build"
        };
        return Error::new(
            Stage::Run,
            format!("the build container found no ./gradlew to run (exit {status})"),
        )
        .with_fix(fix);
    }
    if host.os == Os::Linux
        && host.arch != Arch::X86_64
        && docker.cannot_exec_amd64(image, Pull::Never)
    {
        return cannot_run_amd64();
    }
    gradle_failed(status)
}

/// What the sign container runs (D11, pre-flight 1, 41): the store password (first line), the key
/// password (second line, empty when the key has none) and the keystore in base64 (the rest) read
/// from stdin; the keystore written to `/tmp/k.p12` only, a tmpfs, under `umask 077`; the passwords
/// exported inside the container for `-storepass:env` and `-keypass:env`. It prints the
/// certificate (`keytool -exportcert -rfc`), chooses the algorithm from `keytool -list -v`'s
/// English text (RSA or EC, any other exits 3) and prints it on a `droidless-sigalg:` line, then
/// signs `/out/unsigned.aab` into `/out/app.aab` and verifies it, both on stderr, so stdout holds
/// only the certificate and that line. `$1` is the alias. It holds no secret and no project
/// value.
pub const SIGN_SCRIPT: &str = r#"set -eu
umask 077
IFS= read -r storepass
IFS= read -r keypass
base64 -d > /tmp/k.p12
export DROIDLESS_JARSIGNER_STOREPASS="$storepass"
if [ -n "$keypass" ]; then export DROIDLESS_JARSIGNER_KEYPASS="$keypass"; fi
unset storepass keypass
keytool -exportcert -rfc -keystore /tmp/k.p12 -storepass:env DROIDLESS_JARSIGNER_STOREPASS -alias "$1"
key=$(keytool -list -v -J-Duser.language=en -keystore /tmp/k.p12 -storepass:env DROIDLESS_JARSIGNER_STOREPASS -alias "$1" | sed -n '/^Subject Public Key Algorithm: /{s///p;q;}')
case "$key" in
  *"-bit RSA key") sigalg=SHA256withRSA ;;
  *"-bit EC key"|*"-bit EC ("*") key") sigalg=SHA256withECDSA ;;
  *) exit 3 ;;
esac
echo "droidless-sigalg: $sigalg"
if [ -n "${DROIDLESS_JARSIGNER_KEYPASS:-}" ]; then
  jarsigner -keystore /tmp/k.p12 -storepass:env DROIDLESS_JARSIGNER_STOREPASS -keypass:env DROIDLESS_JARSIGNER_KEYPASS -digestalg SHA-256 -sigalg "$sigalg" -signedjar /out/app.aab /out/unsigned.aab "$1" >&2
else
  jarsigner -keystore /tmp/k.p12 -storepass:env DROIDLESS_JARSIGNER_STOREPASS -digestalg SHA-256 -sigalg "$sigalg" -signedjar /out/app.aab /out/unsigned.aab "$1" >&2
fi
jarsigner -verify /out/app.aab >&2
"#;

/// The name the sign container's input has in the sign stage's directory: a copy of the checked
/// bundle, so no `check/` is ever mounted (pre-flight 14).
pub const SIGN_INPUT: &str = "unsigned.aab";
/// The stage's directory, as the sign container sees it.
const SIGN_OUT: &str = "/out";
/// How long the sign container may take: three emulated JVM starts on Apple silicon.
const SIGN_TIMEOUT: Duration = Duration::from_secs(300);
/// The sign script's exit for a key that is neither RSA nor EC.
const NOT_RSA_OR_EC: i32 = 3;
/// The start of the line on which the sign script names the algorithm it chose.
const SIGALG_LINE: &str = "droidless-sigalg: ";
/// What the sign container's errors are named.
const SIGN_CONTAINER: &str = "the sign container";
/// The random part of a sign container's name: 8 bytes, 16 hex digits.
const NAME_BYTES: usize = 8;

/// A name for one sign container: `droidless-sign-<pid>-<16 hex>`, so droidless can remove the
/// container it started after a failure or a timeout (pre-flight 23).
///
/// # Errors
///
/// Fails when the random source does.
pub fn sign_container_name(random: &dyn Random) -> Result<String> {
    let mut bytes = [0u8; NAME_BYTES];
    random.fill(&mut bytes)?;
    let mut name = format!("droidless-sign-{}-", std::process::id());
    for byte in bytes {
        let _ = write!(name, "{byte:02x}");
    }
    Ok(name)
}

/// Fails unless Docker's daemon is on this machine: the current context's endpoint, which honours
/// `DOCKER_HOST`, must be a `unix://` socket. droidless sends the upload key only to such a daemon;
/// a `tcp://` one would see it cross the network, an `ssh://` one land on another machine
/// (pre-flight 4).
///
/// # Errors
///
/// `[sign]` (14) when the daemon is elsewhere or `docker` cannot say where it is.
pub fn require_local_daemon(docker: &Docker<'_>) -> Result<()> {
    let inspect = docker
        .command()
        .arg("context")
        .arg("inspect")
        .arg("--format")
        .arg("{{.Endpoints.docker.Host}}")
        .timeout(Duration::from_secs(15));
    let output = docker
        .runner()
        .run(&inspect)
        .map_err(|e| e.restaged(Stage::Run, Stage::Sign))?;
    let host = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if output.status != 0 {
        return Err(Error::new(
            Stage::Sign,
            format!(
                "docker could not say where its daemon is (exit {})",
                output.status
            ),
        )
        .with_fix("use a local docker context, or sign without --docker"));
    }
    if host.starts_with("unix://") {
        return Ok(());
    }
    Err(Error::new(
        Stage::Sign,
        format!(
            "the docker daemon at {} is not on this machine; droidless sends the upload key only \
             to a local daemon",
            droidless_core::quoted(&host, 200)
        ),
    )
    .with_fix("use a local docker context, or sign without --docker"))
}

/// Refuses an upload key whose passwords cannot be sent line by line: one holding `\n` or `\r`
/// (pre-flight 41). The error never quotes the password.
///
/// # Errors
///
/// `[sign]` (14) when a password holds a line break.
pub fn require_sendable(key: &UploadKey) -> Result<()> {
    let broken = |secret: &Secret| secret.expose().iter().any(|b| *b == b'\n' || *b == b'\r');
    if broken(&key.password) || key.key_password.as_ref().is_some_and(broken) {
        return Err(Error::new(
            Stage::Sign,
            "a password of the upload key holds a line break, which the sign container cannot \
             read",
        )
        .with_fix(
            "sign without --docker, or store the key again with droidless signing upload-key \
             import, which gives it a new password",
        ));
    }
    Ok(())
}

/// The `docker run` that signs `<project>/.droidless/build/sign.partial/unsigned.aab` into
/// `app.aab` beside it (D11): droidless's own `image`, which the caller chose and never the
/// project's, never pulled, so the image that receives the key is the one just inspected; no
/// network, a read-only root with a small private `/tmp`, no capability, no log, a
/// bounded number of processes, the name `name`, and that directory its only mount. The upload
/// key goes on its stdin and nowhere else: not in an argument, not in `-e`, not on the host's
/// disk. `user` is the user and group it runs as, as the build container's (pre-flight 9).
///
/// # Errors
///
/// `[sign]` when a password holds a line break; `[run]` when the project's path holds a `,`.
pub fn sign_container_command(
    docker: &Docker<'_>,
    image: &str,
    project: &Path,
    key: &UploadKey,
    name: &str,
    user: Option<(u32, u32)>,
) -> Result<Command> {
    require_sendable(key)?;
    let out = project
        .join(".droidless")
        .join("build")
        .join("sign.partial");
    let mut command = docker
        .command()
        .arg("run")
        .arg("--rm")
        .arg("-i")
        .arg("--pull")
        .arg("never")
        .arg("--platform")
        .arg("linux/amd64")
        .arg("--name")
        .arg(name)
        .arg("--network")
        .arg("none")
        .arg("--read-only")
        .arg("--log-driver")
        .arg("none")
        .arg("--cap-drop")
        .arg("ALL")
        .arg("--security-opt")
        .arg("no-new-privileges")
        .arg("--pids-limit")
        .arg("256");
    if let Some((user, group)) = user {
        command = command.arg("--user").arg(format!("{user}:{group}"));
    }
    Ok(command
        .arg("-e")
        .arg("HOME=/tmp")
        .arg("--tmpfs")
        .arg("/tmp:rw,noexec,nosuid,size=16m,mode=1777")
        .arg("--mount")
        .arg(bind(&out, SIGN_OUT)?)
        .arg(image)
        .arg("sh")
        .arg("-c")
        .arg(SIGN_SCRIPT)
        .arg("sh")
        .arg(&key.alias)
        .stdin_secret(&key_on_stdin(key)?)
        .streams(Streams::Captured)
        .timeout(SIGN_TIMEOUT))
}

/// The sign script's stdin: the store password, the key password (or nothing) and the keystore in
/// base64, a line each. Built in one buffer of its final size, so no unwiped copy is left behind.
fn key_on_stdin(key: &UploadKey) -> Result<Secret> {
    let keystore = key.keystore.expose();
    let store = key.password.expose();
    let own = key.key_password.as_ref().map_or(&[][..], Secret::expose);
    let encoded = base64::encoded_len(keystore.len(), true).ok_or_else(too_big)?;
    let mut bytes = Vec::with_capacity(store.len() + own.len() + encoded + 3);
    bytes.extend_from_slice(store);
    bytes.push(b'\n');
    bytes.extend_from_slice(own);
    bytes.push(b'\n');
    let start = bytes.len();
    // The base64 and the last line's end, filled in place: the buffer never grows.
    bytes.resize(start + encoded + 1, b'\n');
    let written = bytes
        .get_mut(start..start + encoded)
        .and_then(|tail| STANDARD.encode_slice(keystore, tail).ok());
    // Taken over as it is, so it is wiped however this returns.
    let secret = Secret::new(bytes);
    match written {
        Some(written) if written == encoded => Ok(secret),
        _ => Err(too_big()),
    }
}

/// Runs the sign container `command`, named `name`, and checks what it did: its printed
/// certificate, the algorithm it chose against that certificate's key, and the signer of
/// `output` (`/out/app.aab` on the host) against that certificate. A container that fails or
/// overruns its time is removed with `docker rm -f`; its output is quoted only when none of the
/// key's passwords could show through it (pre-flight 2). `output` is deleted when a check fails.
///
/// # Errors
///
/// `[sign]` (14) when the container fails or overruns its time, the key is neither RSA nor EC, the
/// certificate it printed cannot be read or does not match the algorithm it chose, or the signer
/// is not that certificate.
pub fn sign_in_container(
    docker: &Docker<'_>,
    command: &Command,
    name: &str,
    key: &UploadKey,
    output: &Path,
) -> Result<(Certificate, Signed)> {
    let ran = match docker.runner().run(command) {
        Ok(ran) => ran,
        Err(error) => {
            remove_container(docker, name);
            return Err(error.restaged(Stage::Run, Stage::Sign));
        }
    };
    if ran.status != 0 {
        remove_container(docker, name);
        return Err(sign_failed(&ran, key));
    }
    let certificate = match printed_certificate(&ran.stdout) {
        Ok(certificate) => certificate,
        Err(error) => {
            let _ = fs::remove(output);
            return Err(error);
        }
    };
    let signed = check_signed(output, &certificate)?;
    Ok((certificate, signed))
}

/// The error of a sign container that exited with a failure: `sigalg`'s own refusal when the
/// script found a key that is neither RSA nor EC, else its output through [`tool_failed`].
fn sign_failed(ran: &Output, key: &UploadKey) -> Error {
    if ran.status == NOT_RSA_OR_EC {
        let refused = Certificate::from_pem(&String::from_utf8_lossy(&ran.stdout))
            .ok()
            .and_then(|certificate| sigalg(&certificate.key_algorithm).err());
        if let Some(refused) = refused {
            return refused;
        }
    }
    let mut passwords = vec![&key.password];
    if let Some(own) = &key.key_password {
        passwords.push(own);
    }
    tool_failed(
        SIGN_CONTAINER,
        ran,
        &passwords,
        "check signing.alias and the upload key's passwords (a JKS whose key has its own \
         password needs DROIDLESS_UPLOAD_KEY_PASSWORD), and that docker runs droidless's image",
    )
}

/// The certificate the sign container printed, once the algorithm it chose is the one its key
/// needs.
fn printed_certificate(stdout: &[u8]) -> Result<Certificate> {
    let text = String::from_utf8_lossy(stdout);
    let certificate = Certificate::from_pem(&text)?;
    let needed = sigalg(&certificate.key_algorithm)?;
    let chosen = text
        .lines()
        .find_map(|line| line.strip_prefix(SIGALG_LINE))
        .map(str::trim)
        .unwrap_or("none");
    if chosen != needed {
        return Err(Error::new(
            Stage::Sign,
            format!(
                "the sign container signed with {}, not {needed} as the upload key's certificate \
                 needs",
                droidless_core::quoted(chosen, 40)
            ),
        )
        .with_fix("report this as a bug"));
    }
    Ok(certificate)
}

/// `docker rm -f name`: the container a failure or a timeout left running, with the key in its
/// tmpfs, since a timeout kills only the CLI. Its own failure (the container gone already) is not
/// reported: the error that led here is.
fn remove_container(docker: &Docker<'_>, name: &str) {
    let remove = docker
        .command()
        .arg("rm")
        .arg("-f")
        .arg(name)
        .timeout(Duration::from_secs(60));
    let _ = docker.runner().run(&remove);
}

fn too_big() -> Error {
    Error::new(
        Stage::Sign,
        "the upload key is too large to send to the sign container",
    )
    .with_fix("sign without --docker")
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
