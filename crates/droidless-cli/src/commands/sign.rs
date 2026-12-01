//! `droidless sign`: the checked bundle signed with the upload key (D18, D20, D21). The keystore
//! is written to a short-lived private file, passed to `jarsigner` by path with its passwords in
//! the environment, and removed when the stage ends, however it ends.

use droidless_build::{BuildDir, FileRecord, StageName};
use droidless_core::{Error, Result, Stage, fs, rfc3339};
use droidless_secrets::{Located, Source};
use droidless_sign::{
    certificate, keystore_dir, resolve_upload_key, sign_bundle, sweep_stale, write_keystore,
};
use serde_json::json;

use super::signing::{jdk, key_variables, names, no_upload_key, project_alias, resolver};
use super::{StageOutcome, in_stage, stage_record};
use crate::cli::SignArgs;
use crate::context::Context;

const RECORD: &str = "sign.json";
const BUNDLE: &str = "app.aab";
/// The signed bundle, as the result names it.
const KEPT: &str = ".droidless/build/sign/app.aab";

/// The sign stage.
///
/// # Errors
///
/// Fails in the `sign` stage when the check stage did not finish or its bundle changed since,
/// when no upload key or no password is found, when the bundle is signed already, when `keytool`
/// or `jarsigner` fails, or when the signed bundle's signer is not the upload key; in the `sdk`
/// stage without a JDK.
pub(crate) fn sign_stage(context: &mut Context<'_>, args: &SignArgs) -> Result<StageOutcome> {
    context.require_no_overlay()?;
    let keys = keystore_dir(&context.dirs)?;
    sweep_stale(&keys)?;
    let dir = BuildDir::new(&context.project_dir());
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
        let jdk = jdk(context, &args.tools, &scrub)?;
        let shown = alias.as_deref().unwrap_or("upload");
        let human = format!(
            "Would sign the checked bundle with the upload key {shown} from {}, with the JDK {}.",
            key.entry,
            jdk.home.display()
        );
        return Ok(StageOutcome {
            stage: StageName::Sign,
            human,
            json: json!({
                "alias": alias,
                "keyOrigin": origin(&key),
                "passwordHeld": password.is_some(),
                "bundle": null,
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
    let jdk = jdk(context, &args.tools, &scrub)?;
    let received = FileRecord::of(BUNDLE, &input)?;
    let started = rfc3339(context.seams.clock.now());
    let partial = dir.begin(StageName::Sign)?;
    let (output, fingerprint) = in_stage(&partial, || {
        let keystore = write_keystore(&keys, &key.keystore, &*context.seams.random)?;
        let (parsed, _) = certificate(&*context.seams.runner, &jdk.home, &keystore, &key, &scrub)?;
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
        let record = json!({
            "alias": key.alias,
            "certificateSha256": parsed.sha256,
            "keyOrigin": key.origin,
        });
        fs::create_file(
            &partial.path().join(RECORD),
            format!("{record:#}\n").as_bytes(),
        )?;
        Ok((FileRecord::of(BUNDLE, &kept)?, parsed.sha256))
    })?;
    let stage = stage_record(
        context,
        StageName::Sign,
        &started,
        Some(received),
        Some(output),
    );
    partial.finish(&stage)?;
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
            "dryRun": false,
        }),
    })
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
