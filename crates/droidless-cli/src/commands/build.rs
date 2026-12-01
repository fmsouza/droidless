//! `droidless build`: the version code chosen, Gradle run with droidless's init script, and the
//! unsigned bundle it wrote kept in `.droidless/build/build/` (D11–D16).

use std::path::Path;
use std::sync::Arc;

use droidless_artifact::{Attr, BundleInfo, read_bundle};
use droidless_build::{
    BuildDir, FileRecord, GradleBuild, Partial, StageName, bundle_task, find_output,
    gradle_command, gradle_failed, init_script, verify_built,
};
use droidless_core::{Error, Result, Stage, fs, rfc3339};
use droidless_manifest::BuildNumber;
use droidless_sdk::{
    Jdk, Sdk, check_local_properties, require_jdk, require_native_build_host, require_sdk,
};
use droidless_sign::upload_key_variables;
use droidless_store::{codes_on_play, next_code};
use serde_json::{Value, json};

use super::next_build::today;
use super::prepare::require_gradle;
use super::setup::{jdk_json, jdk_minimum, places, sdk_json};
use super::signing::{DEFAULT_ENTRY, key_variables};
use super::{StageOutcome, in_stage, stage_record};
use crate::cli::{BuildStageArgs, ToolFlags};
use crate::context::Context;

/// The module built when `gradle.module` names none.
pub(super) const DEFAULT_MODULE: &str = "app";
/// The variant built when `gradle.variant` names none.
pub(super) const DEFAULT_VARIANT: &str = "release";
/// The init script's name in the stage directory.
const INIT_SCRIPT: &str = "droidless.init.gradle";
/// The bundle a stage keeps, and the record of what the build stage did.
pub(super) const BUNDLE: &str = "app.aab";
const RECORD: &str = "build.json";
/// The kept bundle, as the result names it.
const KEPT: &str = ".droidless/build/build/app.aab";

/// `<package> <versionName> (<versionCode>)` of a bundle, without the name when it sets none.
pub(super) fn described(info: &BundleInfo, code: u32) -> String {
    match &info.manifest.version_name {
        Attr::Value(name) => format!("{} {name} ({code})", info.manifest.package),
        Attr::Absent | Attr::Unresolved(_) => format!("{} ({code})", info.manifest.package),
    }
}

/// The version name a bundle sets, when it is a literal.
pub(super) fn version_name(info: &BundleInfo) -> Option<&str> {
    match &info.manifest.version_name {
        Attr::Value(name) => Some(name),
        Attr::Absent | Attr::Unresolved(_) => None,
    }
}

/// Copies the bundle read as `info` from `from` into the stage's directory, and checks the copy
/// is the file that was read: a bundle changed in between is never kept.
///
/// # Errors
///
/// Fails when the file cannot be copied, and in `stage` when the copy differs from what was read.
pub(super) fn keep_bundle(
    from: &Path,
    partial: &Partial,
    info: &BundleInfo,
    stage: Stage,
) -> Result<FileRecord> {
    let kept = partial.path().join(BUNDLE);
    fs::copy(from, &kept)?;
    let record = FileRecord::of(BUNDLE, &kept)?;
    if !record.sha256.eq_ignore_ascii_case(&info.sha256) {
        return Err(Error::new(
            stage,
            format!("{} changed while droidless read it", from.display()),
        )
        .with_fix("leave it alone while droidless runs, then run this again"));
    }
    Ok(record)
}

/// The version code of this build (D16): `--version-code`, else `build:` of `droidless.yml`
/// (`next` when absent); an integer is used as it is, `next` and `dated` read Play once, in an
/// edit that is deleted.
fn version_code(context: &Context<'_>, flag: Option<u32>) -> Result<u32> {
    if let Some(code) = flag {
        return Ok(code);
    }
    let build = context
        .project_file()?
        .and_then(|file| file.build)
        .unwrap_or(BuildNumber::Next);
    if let BuildNumber::Code(code) = build {
        return Ok(code);
    }
    let app = context.require_app()?.to_owned();
    let today = today(&rfc3339(context.seams.clock.now()));
    let on_play = context.play()?.read(&app, codes_on_play)?;
    next_code(&build, &on_play, today)
}

/// The SDK and the JDK a build of `project` uses, found as `setup` finds them; the SDK must be
/// the one `local.properties` names, when it names one (D8).
///
/// # Errors
///
/// Fails in the `sdk` stage without an SDK or a JDK, or when `local.properties` names another
/// SDK; in the `config` stage when `droidless.yml` cannot be read.
pub(super) fn build_tools(
    context: &Context<'_>,
    project: &Path,
    tools: &ToolFlags,
) -> Result<(Sdk, Jdk)> {
    let pins = (context.seams.sdk_pins)()?;
    let minimum = jdk_minimum(context, &pins)?;
    let scrub = key_variables(context, None);
    let places = places(context, project, &scrub);
    let sdk = require_sdk(&places, tools.sdk.as_deref())?;
    check_local_properties(project, &sdk)?;
    let jdk = require_jdk(
        &places,
        tools.jdk.as_deref(),
        minimum,
        &*context.seams.runner,
    )?;
    Ok((sdk, jdk))
}

/// The build stage.
///
/// # Errors
///
/// Fails in the `sdk` stage on a system droidless does not build on (D11), without an SDK or a
/// JDK, or when `local.properties` names another SDK (D8); in the `usage` stage with `--config`;
/// in the `config` stage for a type other than `gradle` or a module or variant Gradle cannot
/// take; as Play's read does for `next` and `dated`; and in the `build` stage when the project
/// has no wrapper, Gradle fails, or the bundle it wrote is not the one droidless asked for (D13).
pub(crate) fn build_stage(
    context: &mut Context<'_>,
    args: &BuildStageArgs,
) -> Result<StageOutcome> {
    require_native_build_host(context.seams.platform)?;
    context.require_no_overlay()?;
    require_gradle(context)?;
    let file = context.project_file()?;
    let gradle = file.and_then(|file| file.gradle.as_ref());
    let module = gradle
        .and_then(|gradle| gradle.module.clone())
        .unwrap_or_else(|| DEFAULT_MODULE.to_owned());
    let variant = gradle
        .and_then(|gradle| gradle.variant.clone())
        .unwrap_or_else(|| DEFAULT_VARIANT.to_owned());
    let wanted_name = file.and_then(|file| file.version.clone());
    let key = file
        .and_then(|file| file.signing.as_ref())
        .and_then(|signing| signing.upload_key.clone())
        .unwrap_or_else(|| DEFAULT_ENTRY.to_owned());
    let task = bundle_task(&module, &variant)?;
    // Absolute, so the wrapper and the init script are found whatever the current directory.
    let project = fs::canonicalize(&context.project_dir())?;
    let runner = Arc::clone(&context.seams.runner);
    let (sdk, jdk) = build_tools(context, &project, &args.tools)?;
    let code = version_code(context, args.version_code)?;
    // build.json; the result adds the package, the kept bundle and whether it was a dry run.
    let record = |name: Option<&str>| -> Value {
        json!({
            "versionCode": code,
            "versionName": name,
            "module": module,
            "variant": variant,
            "task": task,
            "sdk": sdk_json(&sdk),
            "jdk": jdk_json(&jdk),
        })
    };
    let document = |package: Option<&str>, name: Option<&str>, bundle: Option<&str>| -> Value {
        let mut value = record(name);
        if let Value::Object(fields) = &mut value {
            fields.insert("packageName".to_owned(), json!(package));
            fields.insert("bundle".to_owned(), json!(bundle));
            fields.insert("dryRun".to_owned(), json!(bundle.is_none()));
        }
        value
    };

    if args.dry.dry_run {
        let human = format!(
            "Would run {task} with version code {code}, the SDK {} and the JDK {}.",
            sdk.path.display(),
            jdk.home.display()
        );
        let package = context.require_app().ok();
        let json = document(package, wanted_name.as_deref(), None);
        return Ok(StageOutcome {
            stage: StageName::Build,
            human,
            json,
        });
    }

    let started = rfc3339(context.seams.clock.now());
    let partial = BuildDir::new(&project).begin(StageName::Build)?;
    let (info, output) = in_stage(&partial, || {
        let script = partial.path().join(INIT_SCRIPT);
        let text = init_script(&module, code, wanted_name.as_deref())?;
        fs::create_file(&script, text.as_bytes())?;
        let command = gradle_command(&GradleBuild {
            project: &project,
            module: &module,
            variant: &variant,
            sdk: &sdk,
            jdk: &jdk,
            init_script: &script,
            scrub: upload_key_variables(&key),
        })?;
        context
            .ui
            .message(&format!("Running {task} with version code {code} …"));
        // A wrapper that cannot be started (one unpacked from a ZIP loses its execute bit) is a
        // build failure, not droidless's own.
        let ran = runner.run(&command).map_err(|e| {
            if e.stage() == Stage::Run {
                Error::new(Stage::Build, e.cause().to_owned()).with_fix(
                    "check that gradlew can run (chmod +x gradlew), then run droidless run \
                     --from build",
                )
            } else {
                e
            }
        })?;
        if ran.status != 0 {
            return Err(gradle_failed(ran.status));
        }
        let built = find_output(&project, &module, &variant)?;
        let info = read_bundle(&built)?;
        verify_built(&info, &module, code, wanted_name.as_deref())?;
        let output = keep_bundle(&built, &partial, &info, Stage::Build)?;
        let record = record(version_name(&info));
        fs::create_file(
            &partial.path().join(RECORD),
            format!("{record:#}\n").as_bytes(),
        )?;
        Ok((info, output))
    })?;
    let stage = stage_record(context, StageName::Build, &started, None, Some(output));
    partial.finish(&stage)?;
    Ok(StageOutcome {
        stage: StageName::Build,
        human: format!("Built {} into {KEPT}.", described(&info, code)),
        json: document(
            Some(&info.manifest.package),
            version_name(&info),
            Some(KEPT),
        ),
    })
}

/// `droidless build`.
///
/// # Errors
///
/// Fails as [`build_stage`] does.
pub(crate) fn build(context: &mut Context<'_>, args: &BuildStageArgs) -> Result<()> {
    build_stage(context, args)?.show(context)
}

#[cfg(test)]
#[path = "build_test.rs"]
mod tests;
