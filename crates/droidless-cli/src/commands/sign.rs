//! `droidless sign`: the checked bundle signed with the upload key (D18, D20, D21). The keystore
//! is written to a short-lived private file, passed to `jarsigner` by path with its passwords in
//! the environment, and removed when the stage ends, however it ends. With `--docker` the key goes
//! instead, on its stdin only, to a container of droidless's own image with no network, which
//! signs a copy of the checked bundle in the stage's directory (M7b D11): this system needs no
//! JDK, and the keystore is never written to its disk.

use std::path::Path;
use std::sync::Arc;

use droidless_artifact::read_bundle;
use droidless_build::{
    BuildDir, FileRecord, Partial, SIGN_INPUT, StageName, require_local_daemon, require_sendable,
    sign_container_command, sign_container_name, sign_in_container,
};
use droidless_core::{Error, IMAGE_JDK_DEFAULT, Os, Result, Stage, fs, rfc3339};
use droidless_sdk::{Docker, Kit, OwnImage};
use droidless_secrets::{Located, Source};
use droidless_sign::{
    UploadKey, certificate, keystore_dir, resolve_upload_key, sign_bundle, sweep_stale,
    write_keystore,
};
use serde_json::{Value, json};

use super::build::pull_unless;
use super::signing::{jdk, key_variables, names, no_upload_key, project_alias, resolver};
use super::{StageOutcome, in_stage, stage_record};
use crate::cli::SignArgs;
use crate::context::Context;

const RECORD: &str = "sign.json";
const BUNDLE: &str = "app.aab";
/// The JDK of droidless's other image, which signs for a `jdk:` above 17.
const NEWER_SIGN_JDK: u32 = 21;
/// The signed bundle, as the result names it.
const KEPT: &str = ".droidless/build/sign/app.aab";

/// The sign stage, on this system or, with `--docker`, in a container (M7b D11).
///
/// # Errors
///
/// Fails in the `sign` stage when the check stage did not finish or its bundle changed since,
/// when no upload key or no password is found, when the bundle is signed already, when `keytool`,
/// `jarsigner` or the sign container fails, or when the signed bundle's signer is not the upload
/// key; with `--docker` also when Docker's daemon is not on this machine or a password holds a
/// line break. In the `sdk` stage without a JDK; in the `run` stage with `--docker` on Windows,
/// without Docker, or when droidless's image cannot be built.
pub(crate) fn sign_stage(context: &mut Context<'_>, args: &SignArgs) -> Result<StageOutcome> {
    let runner = Arc::clone(&context.seams.runner);
    // Docker comes first: `--docker` on Windows is refused before anything is read (D12).
    let docker = if args.docker {
        let docker = Docker::require(&*runner, context.seams.platform)?;
        context.require_amd64(&docker, pull_unless(args.dry.dry_run))?;
        Some(docker)
    } else {
        None
    };
    let keys = keystore_dir(&context.dirs)?;
    sweep_stale(&keys)?;
    let dir = BuildDir::new(&context.project_dir()?);
    if !dir.complete()?.contains(&StageName::Check) {
        return Err(
            Error::new(Stage::Sign, "no checked bundle in .droidless/build/check")
                .with_fix("run droidless check"),
        );
    }
    let input = dir.input(StageName::Sign)?;
    let (base, developer, _) = names(context, None)?;
    let alias = project_alias(context)?;
    let scrub = key_variables(context, None);

    if args.dry.dry_run {
        let (key, password) = located_key(context, &base, developer.as_deref())?;
        let (with, docker_json) = match &docker {
            Some(docker) => {
                let image = sign_image(context, docker)?;
                (
                    format!("in Docker, {}", image_described(&image)),
                    image_json(&image),
                )
            }
            None => {
                let jdk = jdk(context, &args.tools, &scrub)?;
                (format!("with the JDK {}", jdk.home.display()), Value::Null)
            }
        };
        let shown = alias.as_deref().unwrap_or("upload");
        let human = format!(
            "Would sign the checked bundle with the upload key {shown} from {}, {with}.",
            key.entry
        );
        return Ok(StageOutcome {
            stage: StageName::Sign,
            human,
            json: json!({
                "alias": alias,
                "keyOrigin": origin(&key),
                "passwordHeld": password.is_some(),
                "bundle": null,
                "docker": docker_json,
                "dryRun": true,
            }),
        });
    }

    let key = resolve_upload_key(
        &resolver(context),
        &base,
        developer.as_deref(),
        alias.as_deref(),
    )?;
    let (fingerprint, docker_json) = match &docker {
        Some(docker) => sign_in_docker(context, docker, &dir, &input, &key)?,
        None => {
            let jdk = jdk(context, &args.tools, &scrub)?;
            let received = FileRecord::of(BUNDLE, &input)?;
            let started = rfc3339(context.seams.clock.now());
            let partial = dir.begin(StageName::Sign)?;
            let (output, fingerprint) = in_stage(&partial, || {
                let keystore = write_keystore(&keys, &key.keystore, &*context.seams.random)?;
                let (parsed, _) =
                    certificate(&*context.seams.runner, &jdk.home, &keystore, &key, &scrub)?;
                let kept = partial.path().join(BUNDLE);
                sign_bundle(
                    &*context.seams.runner,
                    &jdk.home,
                    &key,
                    &keystore,
                    &parsed,
                    &input,
                    &kept,
                )?;
                // The keystore file goes before the stage's directory is finished.
                drop(keystore);
                write_record(&partial, &key, &parsed.sha256, &Value::Null)?;
                Ok((FileRecord::of(BUNDLE, &kept)?, parsed.sha256))
            })?;
            finish(context, partial, &started, received, output)?;
            (fingerprint, Value::Null)
        }
    };
    Ok(StageOutcome {
        stage: StageName::Sign,
        human: format!(
            "Signed the checked bundle with the upload key {} (certificate SHA-256 {fingerprint}).",
            key.alias
        ),
        json: json!({
            "alias": key.alias,
            "certificateSha256": fingerprint,
            "keyOrigin": key.origin,
            "bundle": KEPT,
            "docker": docker_json,
            "dryRun": false,
        }),
    })
}

/// Signs the checked bundle `input` in the sign container (D11): the bundle refused when it is
/// signed already, the daemon required to be on this machine, droidless's own image made when it
/// is not here (never `droidless.yml`'s `image:`, pre-flight 3), then a copy of exactly the bytes
/// the check stage vouches for put in the stage's directory, the only one mounted (pre-flight 14).
/// Returns the certificate's fingerprint and the `docker` field of the record.
fn sign_in_docker(
    context: &mut Context<'_>,
    docker: &Docker<'_>,
    dir: &BuildDir,
    input: &Path,
    key: &UploadKey,
) -> Result<(String, Value)> {
    require_sendable(key)?;
    let received = FileRecord::of(BUNDLE, input)?;
    let unsigned = read_bundle(input).map_err(|e| e.restaged(Stage::Check, Stage::Sign))?;
    if unsigned.signer.is_some() {
        return Err(Error::new(
            Stage::Sign,
            format!("{} is signed already", input.display()),
        )
        .with_fix(
            "sign the unsigned bundle droidless check kept, with droidless run --from check",
        ));
    }
    if !unsigned.sha256.eq_ignore_ascii_case(&received.sha256) {
        return Err(changed(input));
    }
    require_local_daemon(docker)?;
    // The sign container runs droidless's build image, never a kit (M8 D14).
    let image = docker.ensure_image(None, sign_jdk(context)?, Kit::Base, &context.ui)?;
    let user = if context.seams.platform.os == Os::Linux && !docker.rootless()? {
        Some((context.seams.user_id, context.seams.group_id))
    } else {
        None
    };
    let project = fs::canonicalize(&context.project_dir()?)?;
    let docker_json = json!({"image": image});
    let started = rfc3339(context.seams.clock.now());
    let partial = dir.begin(StageName::Sign)?;
    let (output, fingerprint) = in_stage(&partial, || {
        let copy = partial.path().join(SIGN_INPUT);
        fs::copy(input, &copy)?;
        if !FileRecord::of(SIGN_INPUT, &copy)?
            .sha256
            .eq_ignore_ascii_case(&received.sha256)
        {
            return Err(changed(input));
        }
        let name = sign_container_name(&*context.seams.random)?;
        let command = sign_container_command(docker, &image, &project, key, &name, user)?;
        context
            .ui
            .message(&format!("Signing the checked bundle in {image} …"));
        let kept = partial.path().join(BUNDLE);
        let (parsed, _) = sign_in_container(docker, &command, &name, key, &kept)?;
        // The copy goes before the stage's directory is finished.
        fs::remove(&copy)?;
        write_record(&partial, key, &parsed.sha256, &docker_json)?;
        Ok((FileRecord::of(BUNDLE, &kept)?, parsed.sha256))
    })?;
    finish(context, partial, &started, received, output)?;
    Ok((fingerprint, docker_json))
}

/// The JDK of droidless's image for `jdk:` of `droidless.yml` (`jdk`): 17, or 21 when it asks for
/// more. Signing needs only `keytool` and `jarsigner`, and the sign container never runs `image:`,
/// so a `jdk:` with no droidless image of its own (built with a project's `image:`) still signs.
pub(crate) fn jdk_major(jdk: Option<u32>) -> u32 {
    match jdk {
        Some(major) if major > IMAGE_JDK_DEFAULT => NEWER_SIGN_JDK,
        _ => IMAGE_JDK_DEFAULT,
    }
}

/// [`jdk_major`] for the project's `droidless.yml`.
fn sign_jdk(context: &Context<'_>) -> Result<u32> {
    Ok(jdk_major(context.project_file()?.and_then(|file| file.jdk)))
}

/// The image a sign in Docker would run, asked and never built: the daemon must be on this
/// machine, and the image is droidless's own (pre-flight 3, 15).
///
/// # Errors
///
/// Fails in the `sign` stage when the daemon is elsewhere; in the `config` stage when
/// `droidless.yml` cannot be read; in the `run` stage when `docker` cannot be run.
pub(super) fn sign_image(context: &Context<'_>, docker: &Docker<'_>) -> Result<OwnImage> {
    require_local_daemon(docker)?;
    docker.own_image(sign_jdk(context)?, Kit::Base)
}

/// `with the image <tag>`, saying when it is built first.
pub(super) fn image_described(image: &OwnImage) -> String {
    let built = if image.present { "" } else { ", built first" };
    format!("with the image {}{built}", image.tag)
}

/// The `docker` field of a dry run: the image and whether it is here.
pub(super) fn image_json(image: &OwnImage) -> Value {
    json!({"image": image.tag, "present": image.present})
}

/// Writes `sign.json`: the alias, the certificate and where the key came from, and the image
/// when Docker signed.
fn write_record(
    partial: &Partial,
    key: &UploadKey,
    fingerprint: &str,
    docker: &Value,
) -> Result<()> {
    let record = json!({
        "alias": key.alias,
        "certificateSha256": fingerprint,
        "keyOrigin": key.origin,
        "docker": docker,
    });
    fs::create_file(
        &partial.path().join(RECORD),
        format!("{record:#}\n").as_bytes(),
    )
}

/// Finishes the stage with what it received and kept.
fn finish(
    context: &Context<'_>,
    partial: Partial,
    started: &str,
    received: FileRecord,
    output: FileRecord,
) -> Result<()> {
    let stage = stage_record(
        context,
        StageName::Sign,
        started,
        Some(received),
        Some(output),
    );
    partial.finish(&stage)?;
    Ok(())
}

fn changed(input: &Path) -> Error {
    Error::new(
        Stage::Sign,
        format!("{} changed while droidless read it", input.display()),
    )
    .with_fix("leave it alone while droidless runs, then run this again")
}

/// The upload key `base` and its password, located and never read: presence only.
///
/// # Errors
///
/// Fails in the `sign` stage when no upload key is found, and as the store does when it cannot
/// be opened.
pub(super) fn located_key(
    context: &Context<'_>,
    base: &str,
    developer: Option<&str>,
) -> Result<(Located, Option<Located>)> {
    let resolver = resolver(context);
    let key = resolver
        .locate(base, developer)?
        .ok_or_else(|| no_upload_key(base))?;
    let password = resolver.locate(&format!("{base}_PASSWORD"), developer)?;
    Ok((key, password))
}

/// Where a located key is, as `signing.json` names an origin.
pub(super) fn origin(key: &Located) -> String {
    match &key.source {
        Source::Env(name) => name.clone(),
        Source::File(_) => key.entry.clone(),
        Source::Store(name) => format!("the store entry {}", name.as_str()),
    }
}

/// `droidless sign`.
///
/// # Errors
///
/// Fails as [`sign_stage`] does.
pub(crate) fn sign(context: &mut Context<'_>, args: &SignArgs) -> Result<()> {
    sign_stage(context, args)?.show(context)
}

#[cfg(test)]
#[path = "sign_test.rs"]
mod tests;
