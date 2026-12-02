//! `droidless inspect`: what a bundle or an APK holds, or what the project has and needs for a
//! build (D28). It changes nothing and never asks; the upload key is found by name, never read.

use std::path::Path;

use droidless_artifact::{ApkInfo, Artifact, Attr, BundleInfo, Manifest, Sdk, read_artifact};
use droidless_build::{BuildDir, bundle_task};
use droidless_core::{Error, Result, Stage};
use droidless_manifest::{BuildNumber, ProjectType};
use droidless_sdk::{require_jdk, require_sdk};
use serde_json::{Value, json};

use super::build::{DEFAULT_MODULE, DEFAULT_VARIANT};
use super::setup::{jdk_json, jdk_minimum, places, sdk_json};
use super::sign::origin;
use super::signing::{key_variables, names, resolver};
use crate::cli::InspectArgs;
use crate::context::Context;

/// `droidless inspect [<file>]`.
///
/// # Errors
///
/// Fails in the `check` stage when `<file>` is neither a readable `.aab` nor a readable `.apk`;
/// in the `usage` stage with no file outside a project; in the `config` stage when
/// `droidless.yml` cannot be read.
pub(crate) fn inspect(context: &mut Context<'_>, args: &InspectArgs) -> Result<()> {
    match &args.file {
        Some(file) => artifact(context, file),
        None => project(context, args),
    }
}

/// The file, read as the kind it is.
fn artifact(context: &mut Context<'_>, file: &Path) -> Result<()> {
    let (human, kind, mut json) = match read_artifact(file)? {
        Artifact::Bundle(info) => (bundle_text(&info), "bundle", to_json(&info)?),
        Artifact::Apk(info) => (apk_text(&info), "apk", to_json(&info)?),
    };
    if let Value::Object(fields) = &mut json {
        fields.insert("kind".to_owned(), json!(kind));
    }
    context.ui.result(&human, &json)
}

fn to_json(info: &impl serde::Serialize) -> Result<Value> {
    serde_json::to_value(info).map_err(|e| {
        Error::new(Stage::Run, format!("cannot show it: {e}")).with_fix("report this as a bug")
    })
}

fn bundle_text(info: &BundleInfo) -> String {
    let mut lines = vec![format!("Bundle {}", info.path.display())];
    lines.extend(manifest_lines(&info.manifest));
    lines.push(format!("Modules: {}", info.modules.join(", ")));
    lines.push(abis_line(&info.abis));
    lines.push(page_line(info.page_size.passes()));
    lines.push(signer_line(info.signer.as_ref(), &[]));
    lines.push(format!("SHA-256: {}", info.sha256));
    lines.join("\n")
}

fn apk_text(info: &ApkInfo) -> String {
    let mut lines = vec![format!("APK {}", info.path.display())];
    lines.extend(manifest_lines(&info.manifest));
    lines.push(abis_line(&info.abis));
    lines.push(page_line(
        info.page_size.passes() && info.misaligned_libraries.is_empty(),
    ));
    lines.push(signer_line(info.signer.as_ref(), &info.schemes));
    lines.push(format!("SHA-256: {}", info.sha256));
    lines.join("\n")
}

fn manifest_lines(manifest: &Manifest) -> Vec<String> {
    vec![
        format!("Package: {}", manifest.package),
        format!(
            "Version: {} ({})",
            attr(&manifest.version_name, ToString::to_string),
            attr(&manifest.version_code, ToString::to_string)
        ),
        format!(
            "SDK: min {}, target {}, debuggable: {}",
            attr(&manifest.min_sdk, sdk),
            attr(&manifest.target_sdk, sdk),
            if manifest.debuggable { "yes" } else { "no" }
        ),
    ]
}

fn attr<T>(value: &Attr<T>, show: impl FnOnce(&T) -> String) -> String {
    match value {
        Attr::Absent => "not set".to_owned(),
        Attr::Value(value) => show(value),
        Attr::Unresolved(name) => format!("a reference ({name})"),
    }
}

fn sdk(level: &Sdk) -> String {
    match level {
        Sdk::Level(level) => level.to_string(),
        Sdk::Preview(name) => name.clone(),
    }
}

fn abis_line(abis: &[String]) -> String {
    if abis.is_empty() {
        "ABIs: none".to_owned()
    } else {
        format!("ABIs: {}", abis.join(", "))
    }
}

fn page_line(passes: bool) -> String {
    format!(
        "16 KB pages: {}",
        if passes { "supported" } else { "not supported" }
    )
}

fn signer_line(signer: Option<&droidless_artifact::Signer>, schemes: &[u8]) -> String {
    match signer {
        None => "Signer: unsigned".to_owned(),
        Some(signer) if schemes.is_empty() => {
            format!("Signer: certificate SHA-256 {}", signer.certificate_sha256)
        }
        Some(signer) => {
            let versions: Vec<String> = schemes.iter().map(|s| format!("v{s}")).collect();
            format!(
                "Signer: certificate SHA-256 {} ({})",
                signer.certificate_sha256,
                versions.join(", ")
            )
        }
    }
}

/// The project: the SDK and JDK a build would use, how it would build, whether the upload key
/// is there, and which stages are complete.
fn project(context: &mut Context<'_>, args: &InspectArgs) -> Result<()> {
    let dir = context.project_dir()?;
    let Some(file) = context.project_file()? else {
        return Err(
            Error::new(Stage::Usage, format!("no droidless.yml in {}", dir.display())).with_fix(
                "run droidless inspect <file> for a bundle or an APK, or run it in a project (or pass --project)",
            ),
        );
    };
    let kind = file.kind.unwrap_or(ProjectType::Gradle).name();
    let env: Vec<String> = file
        .env
        .as_ref()
        .map(|env| env.keys().cloned().collect())
        .unwrap_or_default();
    let gradle = file.gradle.as_ref();
    let module = gradle
        .and_then(|gradle| gradle.module.clone())
        .unwrap_or_else(|| DEFAULT_MODULE.to_owned());
    let variant = gradle
        .and_then(|gradle| gradle.variant.clone())
        .unwrap_or_else(|| DEFAULT_VARIANT.to_owned());
    let (scheme, scheme_text) = match file.build.unwrap_or(BuildNumber::Next) {
        BuildNumber::Next => (json!("next"), "next".to_owned()),
        BuildNumber::Dated => (json!("dated"), "dated".to_owned()),
        BuildNumber::Code(code) => (json!(code), format!("version code {code}")),
    };
    let task = bundle_task(&module, &variant);
    let overlay = match (context.overlay()?, context.work_copy()?) {
        (Some(overlay), Some(work)) => json!({
            "file": overlay.file.display().to_string(),
            "source": overlay.source.display().to_string(),
            "workCopy": work.display().to_string(),
        }),
        _ => Value::Null,
    };

    let pins = (context.seams.sdk_pins)()?;
    let minimum = jdk_minimum(context, &pins)?;
    let runner = std::sync::Arc::clone(&context.seams.runner);
    let scrub = key_variables(context, None);
    let (sdk, jdk) = {
        let places = places(context, &dir, &scrub);
        (
            require_sdk(&places, args.tools.sdk.as_deref()),
            require_jdk(&places, args.tools.jdk.as_deref(), minimum, &*runner),
        )
    };

    let (base, developer, _) = names(context, None)?;
    let located = {
        let resolver = resolver(context);
        resolver
            .locate(&base, developer.as_deref())
            .and_then(|key| {
                let password =
                    resolver.locate(&format!("{base}_PASSWORD"), developer.as_deref())?;
                Ok((key, password))
            })
    };
    let (key_line, key) = match &located {
        Ok((Some(key), password)) => (
            format!(
                "Upload key: found, from {}; password {}",
                origin(key),
                if password.is_some() {
                    "found"
                } else {
                    "not found"
                }
            ),
            json!({
                "entry": base,
                "found": true,
                "origin": origin(key),
                "passwordFound": password.is_some(),
            }),
        ),
        Ok((None, _)) => (
            format!("Upload key: {base} not found"),
            json!({"entry": base, "found": false, "origin": null, "passwordFound": false}),
        ),
        Err(error) => (
            format!("Upload key: not looked for — {}", error.cause()),
            json!({"entry": base, "found": false, "origin": null, "passwordFound": false,
                   "problem": error.to_string()}),
        ),
    };

    let stages: Vec<&str> = BuildDir::new(&dir)
        .complete()?
        .into_iter()
        .map(|stage| stage.as_str())
        .collect();

    let mut lines = vec![
        match &sdk {
            Ok(sdk) => format!("SDK: {} (from {})", sdk.path.display(), sdk.source.label()),
            Err(error) => format!("SDK: none — {}", error.cause()),
        },
        match &jdk {
            Ok(jdk) => format!(
                "JDK: {}, JDK {} (from {})",
                jdk.home.display(),
                jdk.major,
                jdk.source.label()
            ),
            Err(error) => format!("JDK: none — {}", error.cause()),
        },
        format!("Type: {kind}, module {module}, variant {variant}"),
        match &task {
            Ok(task) => format!("Gradle task: {task}"),
            Err(error) => format!("Gradle task: none — {}", error.cause()),
        },
        format!("Version: {scheme_text}"),
        key_line,
    ];
    lines.push(if stages.is_empty() {
        "Stages complete: none".to_owned()
    } else {
        format!("Stages complete: {}", stages.join(", "))
    });
    let value = json!({
        "kind": "project",
        "sdk": sdk.as_ref().ok().map(sdk_json),
        "sdkProblem": sdk.as_ref().err().map(ToString::to_string),
        "jdk": jdk.as_ref().ok().map(jdk_json),
        "jdkProblem": jdk.as_ref().err().map(ToString::to_string),
        "type": kind,
        "overlay": overlay,
        "env": env,
        "module": module,
        "variant": variant,
        "task": task.as_ref().ok(),
        "taskProblem": task.as_ref().err().map(ToString::to_string),
        "versionScheme": scheme,
        "uploadKey": key,
        "stages": stages,
    });
    context.ui.result(&lines.join("\n"), &value)
}

#[cfg(test)]
#[path = "inspect_test.rs"]
mod tests;
