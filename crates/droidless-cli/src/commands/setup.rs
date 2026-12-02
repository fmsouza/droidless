//! `droidless setup`: the Android SDK and the JDK a build uses. Alone it reports and changes
//! nothing (D40); `--sdk` and `--jdk` record a place (D39); `--download` fills an SDK from Google,
//! only once the user has accepted Google's licences (D3, D11). `--docker` reports Docker, the
//! build image and the SDK pack; `--docker --image-only` builds the image and nothing else (M7b
//! D10); `--docker --download` fills the SDK pack in a container, the licences answered by the user
//! as on this system (M7b D6); `--docker --sdk <path>` copies a Linux SDK into it (M7b D7).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use droidless_build::{Layout, Probe, ToolStatus, layout, unprepared_cwd};
use droidless_core::{
    Dirs, Error, OutputMode, Random, Result, SdkPins, UserConfig, fs, licence_needed,
};
use droidless_sdk::{
    Installed, Jdk, Licences, Needs, Places as SdkPlaces, Sdk, SdkSource, check_local_properties,
    fetch, find_sdk, install_tools, installed, missing, project_needs, require_jdk,
    require_native_build_host, require_sdk, run_sdkmanager, sdkmanager, tools_download,
};
use serde_json::{Value, json};

mod docker;

use super::prepare::{joined, native_tools};
use super::signing::{key_variables, keyless_runner};
use crate::cli::SetupArgs;
use crate::context::Context;

/// The module of a project whose `droidless.yml` names none.
const DEFAULT_MODULE: &str = "app";
const BUILD_FILES: [&str; 2] = ["build.gradle.kts", "build.gradle"];

/// `droidless setup [--sdk <path>] [--jdk <path>] [--download [--accept-licenses]] [--dry-run]`,
/// and `droidless setup --docker [--image-only | --download [--accept-licenses] | --sdk <path>]
/// [--dry-run]`.
///
/// # Errors
///
/// Fails in the `sdk` stage when a place given is not an SDK or a JDK, when `local.properties`
/// names another SDK (D8), when the system cannot build (D11), or when the download or
/// `sdkmanager` fails; in the `input` stage when the licence is not accepted (D3); in the `config`
/// stage when `droidless.yml` or the project's build file cannot be read; under `--docker`, in the
/// `run` stage when Docker is not running, cannot build the image or fails on the SDK pack, and in
/// the `sdk` stage when `--sdk` is not a Linux SDK.
pub(crate) fn setup(context: &mut Context<'_>, args: &SetupArgs) -> Result<()> {
    // Before `report`, which would look for a JDK and list this system's SDK (M7b pre-flight 5).
    if args.docker {
        return docker::setup(context, args);
    }
    if args.download {
        download(context, args)
    } else {
        report(context, args)
    }
}

/// D40's report, with the project's type and the native tools it needs (M8 D12); with `--sdk` or
/// `--jdk`, the place is checked and recorded first (D39). It exits 0 whatever it finds, but for D8
/// and a place the user named: what it cannot read is a problem it reports.
fn report(context: &mut Context<'_>, args: &SetupArgs) -> Result<()> {
    let pins = (context.seams.sdk_pins)()?;
    let project = context.project_dir()?;
    let (minimum, mut project_problem) = match jdk_minimum(context, &pins) {
        Ok(minimum) => (minimum, None),
        Err(error) => (pins.jdk_min, Some(error)),
    };
    let found = if project_problem.is_some() {
        None
    } else {
        match project_layout(context, &project) {
            Ok(found) => Some(found),
            Err(error) => {
                project_problem = Some(error);
                None
            }
        }
    };
    // The Gradle project's `local.properties` may name the SDK (M8 D6).
    let gradle_dir = found
        .as_ref()
        .map_or_else(|| project.clone(), |found| found.gradle_dir.clone());
    let runner = Arc::clone(&context.seams.runner);
    let scrub = key_variables(context, None);
    let (sdk, jdk) = {
        let places = places(context, &gradle_dir, &scrub);
        (
            require_sdk(&places, args.tools.sdk.as_deref()),
            require_jdk(&places, args.tools.jdk.as_deref(), minimum, &*runner),
        )
    };
    // A place the user named is checked, not reported: a wrong one is their mistake to fix now.
    let sdk = if args.tools.sdk.is_some() {
        Ok(sdk?)
    } else {
        sdk
    };
    let jdk = if args.tools.jdk.is_some() {
        Ok(jdk?)
    } else {
        jdk
    };
    if let Ok(sdk) = &sdk {
        check_local_properties(&gradle_dir, sdk)?;
    }
    let tools = match &found {
        Some(found) => {
            let (files, cwd) = asked_in(context, &project)?;
            let probe = Probe {
                files: &files,
                cwd: &cwd,
            };
            native_tools(
                found.kind,
                context.project_file()?,
                probe,
                &keyless_runner(context),
            )
        }
        None => Vec::new(),
    };
    // droidless.yml is read once: when it failed above, it fails here too.
    let needs = if project_problem.is_some() {
        None
    } else {
        match needs_of(context, &project, &pins) {
            Ok(needs) => needs,
            Err(error) => {
                project_problem = Some(error);
                None
            }
        }
    };
    let (have, listing_problem) = match &sdk {
        Ok(sdk) => match installed(&sdk.path) {
            Ok(have) => (have, None),
            Err(error) => (Installed::default(), Some(error)),
        },
        Err(_) => (Installed::default(), None),
    };
    let absent = needs
        .as_ref()
        .map(|needs| missing(needs, &have))
        .unwrap_or_default();

    let dry = args.dry.dry_run;
    let mut lines = Vec::new();
    let mut recorded = false;
    if let (Some(_), Ok(sdk)) = (&args.tools.sdk, &sdk) {
        lines.push(record(
            context,
            "sdk.path",
            &sdk.path,
            dry,
            UserConfig::set_sdk_path,
        )?);
        recorded = !dry;
    }
    if let (Some(_), Ok(jdk)) = (&args.tools.jdk, &jdk) {
        lines.push(record(
            context,
            "jdk.path",
            &jdk.home,
            dry,
            UserConfig::set_jdk_path,
        )?);
        recorded = !dry;
    }

    let sdk_problem = sdk.as_ref().err().or(listing_problem.as_ref());
    let jdk_problem = jdk.as_ref().err();
    lines.push(match (&sdk, &listing_problem) {
        (Ok(sdk), None) => format!("SDK: {} (from {})", sdk.path.display(), sdk.source.label()),
        (Ok(sdk), Some(error)) => format!(
            "SDK: {} (from {}) — {}",
            sdk.path.display(),
            sdk.source.label(),
            error.cause()
        ),
        (Err(error), _) => format!("SDK: none — {}", error.cause()),
    });
    lines.push(match &jdk {
        Ok(jdk) => format!(
            "JDK: {}, JDK {} (from {})",
            jdk.home.display(),
            jdk.major,
            jdk.source.label()
        ),
        Err(error) => format!("JDK: none — {}", error.cause()),
    });
    if let Some(found) = &found {
        lines.push(format!("Type: {}", found.kind.name()));
    }
    lines.push(match (&needs, &project_problem) {
        (_, Some(error)) => format!("Needs: unknown — {}", error.cause()),
        (Some(needs), None) => format!("Needs: {}", ids(needs).join(", ")),
        (None, None) => format!(
            "Needs: nothing, no Android project in {}",
            shown(&project).display()
        ),
    });
    lines.push(if absent.is_empty() {
        "Missing: nothing".to_owned()
    } else {
        format!("Missing: {}", absent.join(", "))
    });
    if found.is_some() {
        lines.push(tools_line(&tools));
    }
    let next = next(
        context,
        sdk.as_ref().ok(),
        [sdk_problem, jdk_problem, project_problem.as_ref()],
        &tools,
        &absent,
    );
    let ready = next.is_none();
    lines.push(match &next {
        Some(next) => format!("Next: {next}"),
        None => "Ready to build.".to_owned(),
    });

    let value = json!({
        "sdk": sdk.as_ref().ok().map(sdk_json),
        "sdkProblem": sdk_problem.map(ToString::to_string),
        "jdk": jdk.as_ref().ok().map(jdk_json),
        "jdkProblem": jdk_problem.map(ToString::to_string),
        "type": found.as_ref().map(|found| found.kind.name()),
        "needs": needs.as_ref().map(ids),
        "projectProblem": project_problem.as_ref().map(ToString::to_string),
        "missing": absent,
        "tools": tools,
        "installed": Vec::<String>::new(),
        "downloaded": false,
        "recorded": recorded,
        "ready": ready,
        "next": next,
        "dryRun": dry,
    });
    context.ui.result(&lines.join("\n"), &value)
}

/// `setup --download`: the command-line tools into the target when they are not there, after
/// D3's question, then the packages the project lacks through `sdkmanager`.
fn download(context: &mut Context<'_>, args: &SetupArgs) -> Result<()> {
    let platform = context.seams.platform;
    // D11: before anything is read.
    require_native_build_host(platform)?;
    let pins = (context.seams.sdk_pins)()?;
    let project = context.project_dir()?;
    let gradle_dir = project_layout(context, &project)?.gradle_dir;
    // The spec's "droidless's own directory when none is given": never an SDK found elsewhere.
    let chosen = match &args.tools.sdk {
        Some(path) => Sdk {
            path: path.clone(),
            source: SdkSource::Flag,
        },
        None => Sdk {
            path: context.dirs.data.join("sdk"),
            source: SdkSource::DroidlessData,
        },
    };
    let target = chosen.path.clone();
    check_local_properties(&gradle_dir, &chosen)?;
    let minimum = jdk_minimum(context, &pins)?;
    let runner = Arc::clone(&context.seams.runner);
    let scrub = key_variables(context, None);
    let (jdk, record_path) = {
        let places = places(context, &gradle_dir, &scrub);
        let jdk = require_jdk(&places, args.tools.jdk.as_deref(), minimum, &*runner)?;
        (jdk, !chosen_without_flag(&places, &target))
    };
    let needs = needs_of(context, &project, &pins)?;
    let absent = needs
        .as_ref()
        .map(|needs| -> Result<Vec<String>> { Ok(missing(needs, &installed(&target)?)) })
        .transpose()?
        .unwrap_or_default();
    let tools = !fs::is_dir(&target.join("cmdline-tools").join("latest"));
    let dry = args.dry.dry_run;
    let mut outcome = Outcome {
        chosen: &chosen,
        jdk: &jdk,
        needs: needs.as_ref(),
        absent: &absent,
        installed: &[],
        downloaded: false,
        recorded: false,
        ready: false,
        dry,
    };

    if !tools && absent.is_empty() {
        let mut lines = vec![format!(
            "Nothing to install: {} has what {} needs.",
            target.display(),
            shown(&project).display()
        )];
        outcome.recorded = record_places(context, args, &target, record_path, &jdk, &mut lines)?;
        outcome.ready = true;
        return context.ui.result(&lines.join("\n"), &outcome.json());
    }

    if dry {
        let mut lines = Vec::new();
        if tools {
            lines.push(format!(
                "Would download the command-line tools ({} MB) into {}.",
                pins.cmdline_tools_mb,
                target.display()
            ));
        }
        if !absent.is_empty() {
            lines.push(format!(
                "Would install {} into {}.",
                absent.join(", "),
                target.display()
            ));
        }
        record_places(context, args, &target, record_path, &jdk, &mut lines)?;
        return context.ui.result(&lines.join("\n"), &outcome.json());
    }

    refuse_unanswerable_licences(context, args.accept_licenses)?;

    let mut lines = Vec::new();
    if tools {
        context.accept_licence(
            &licence_question(&target.display().to_string(), &pins),
            args.accept_licenses,
        )?;
        let download = tools_download(platform, &pins)?;
        context
            .ui
            .message(&format!("Downloading {} …", download.url));
        let transport = context.transport()?;
        let zip = fetch(&*transport, &download, &context.dirs.cache)?;
        if chosen.source == SdkSource::DroidlessData {
            fs::create_private_dir(&target)?;
        } else {
            fs::create_dirs(&target)?;
        }
        install_tools(&zip, &target)?;
        outcome.downloaded = true;
        lines.push(format!(
            "Downloaded the command-line tools into {}.",
            target.display()
        ));
    }
    if !absent.is_empty() {
        let licences = if args.accept_licenses {
            Licences::AcceptedByFlag
        } else {
            Licences::AtTerminal
        };
        context.ui.message(&format!(
            "Installing {} into {} …",
            absent.join(", "),
            target.display()
        ));
        run_sdkmanager(
            &*runner,
            &sdkmanager(&target, &jdk, &absent, licences, &scrub),
        )?;
        lines.push(format!(
            "Installed {} into {}.",
            absent.join(", "),
            target.display()
        ));
    }
    outcome.installed = &absent;
    outcome.recorded = record_places(context, args, &target, record_path, &jdk, &mut lines)?;
    outcome.ready = true;
    context.ui.result(&lines.join("\n"), &outcome.json())
}

/// What `setup --download` did, as its JSON says it.
struct Outcome<'o> {
    chosen: &'o Sdk,
    jdk: &'o Jdk,
    needs: Option<&'o Needs>,
    absent: &'o [String],
    installed: &'o [String],
    downloaded: bool,
    recorded: bool,
    ready: bool,
    dry: bool,
}

impl Outcome<'_> {
    fn json(&self) -> Value {
        json!({
            "sdk": sdk_json(self.chosen),
            "sdkProblem": null,
            "jdk": jdk_json(self.jdk),
            "jdkProblem": null,
            "needs": self.needs.map(ids),
            "projectProblem": null,
            "missing": self.absent,
            "installed": self.installed,
            "downloaded": self.downloaded,
            "recorded": self.recorded,
            "ready": self.ready,
            "next": null,
            "dryRun": self.dry,
        })
    }
}

/// D3: both gates are answered by the user at a terminal or by their `--accept-licenses`; this
/// refuses, before anything is downloaded, when neither can answer: no terminal, `--no-input` or
/// `--json` without `--accept-licenses`.
fn refuse_unanswerable_licences(context: &Context<'_>, accept_licenses: bool) -> Result<()> {
    let interaction = context.settings.interaction;
    if !accept_licenses
        && (context.ui.mode() == OutputMode::Json || interaction.no_input || !interaction.terminal)
    {
        return Err(licence_needed());
    }
    Ok(())
}

/// D3's first gate, naming the pinned download's size.
fn licence_question(target: &str, pins: &SdkPins) -> String {
    format!(
        "Google's Android SDK is under the Android Software Development Kit License Agreement \
         (https://developer.android.com/studio/terms). Accept it and download the command-line \
         tools ({} MB) into {}?",
        pins.cmdline_tools_mb, target
    )
}

/// `setup --download`'s records (D39): `sdk.path` when D7 would not choose the target, and
/// `jdk.path` when `--jdk` names the JDK; under `--dry-run` only the lines that say so. Whether
/// anything was written.
fn record_places(
    context: &Context<'_>,
    args: &SetupArgs,
    target: &Path,
    record_path: bool,
    jdk: &Jdk,
    lines: &mut Vec<String>,
) -> Result<bool> {
    let dry = args.dry.dry_run;
    let mut recorded = false;
    if record_path {
        lines.push(record(
            context,
            "sdk.path",
            target,
            dry,
            UserConfig::set_sdk_path,
        )?);
        recorded = !dry;
    }
    if args.tools.jdk.is_some() {
        lines.push(record(
            context,
            "jdk.path",
            &jdk.home,
            dry,
            UserConfig::set_jdk_path,
        )?);
        recorded = !dry;
    }
    Ok(recorded)
}

/// Records `path` under `key` with `set`, unless it is a dry run; the line that says so.
fn record(
    context: &Context<'_>,
    key: &str,
    path: &Path,
    dry: bool,
    set: fn(&Dirs, &Path, &dyn Random) -> Result<()>,
) -> Result<String> {
    if dry {
        return Ok(format!("Would set {key} to {}.", path.display()));
    }
    let absolute = absolute(path)?;
    set(&context.dirs, &absolute, &*context.seams.random)?;
    Ok(format!("{key} is now {}.", absolute.display()))
}

/// What comes next after the report: the fix of the first problem, else that of the first tool
/// not found, else the download of what is missing; `None` when the SDK, the JDK and the tools
/// have what the project needs.
fn next(
    context: &Context<'_>,
    sdk: Option<&Sdk>,
    problems: [Option<&Error>; 3],
    tools: &[ToolStatus],
    absent: &[String],
) -> Option<String> {
    if let Some(error) = problems.into_iter().flatten().next() {
        return Some(error.fix().unwrap_or_else(|| error.cause()).to_owned());
    }
    if let Some(tool) = tools.iter().find(|tool| !tool.found) {
        return Some(
            tool.fix
                .clone()
                .unwrap_or_else(|| format!("install {}", tool.name)),
        );
    }
    let sdk = sdk?;
    if absent.is_empty() {
        return None;
    }
    Some(if same(&sdk.path, &context.dirs.data.join("sdk")) {
        "droidless setup --download".to_owned()
    } else {
        format!("droidless setup --download --sdk {}", sdk.path.display())
    })
}

/// Whether D7, asked again without `--sdk` once `target` is an SDK, would choose it (D39).
fn chosen_without_flag(places: &SdkPlaces<'_>, target: &Path) -> bool {
    match find_sdk(places, None) {
        // An explicit place comes before droidless's own directory.
        Ok(Some(sdk))
            if !matches!(
                sdk.source,
                SdkSource::DroidlessData | SdkSource::AndroidStudio
            ) =>
        {
            same(&sdk.path, target)
        }
        // Otherwise droidless's own directory, once it is an SDK, comes first.
        Ok(_) => same(&places.dirs.data.join("sdk"), target),
        // A place that is not an SDK: sdk.path will replace it, or stand behind it.
        Err(_) => false,
    }
}

/// Where the report asks the project's tools (M8 D12): the project's files and the directory the
/// version questions run in. Both are the project, but for an overlay whose work copy no prepare
/// has made yet: then the source's files, which the sync copies, and a directory that exists
/// ([`unprepared_cwd`]), since no command can start in one that does not.
fn asked_in(context: &Context<'_>, project: &Path) -> Result<(PathBuf, PathBuf)> {
    match context.overlay()? {
        Some(overlay) if !fs::is_dir(project) => {
            let files = joined(&overlay.source, &overlay.dir);
            let cwd = unprepared_cwd(&files, &overlay.source, project);
            Ok((files, cwd))
        }
        _ => Ok((project.to_path_buf(), project.to_path_buf())),
    }
}

/// The project's layout (M8 D6): its type, where its Gradle project is, and what the type needs.
fn project_layout(context: &Context<'_>, project: &Path) -> Result<Layout> {
    layout(context.project_file()?, project)
}

/// The SDK packages the project needs, in its type's Gradle project and with what its type
/// requires (M8 D7), its D5 messages shown; `None` outside an Android project: no `droidless.yml`
/// and no build file in the default module.
fn needs_of(context: &mut Context<'_>, project: &Path, pins: &SdkPins) -> Result<Option<Needs>> {
    let found = project_layout(context, project)?;
    let in_project = context.project_file()?.is_some()
        || BUILD_FILES
            .iter()
            .any(|name| fs::exists(&found.gradle_dir.join(DEFAULT_MODULE).join(name)));
    if !in_project {
        return Ok(None);
    }
    let needs = project_needs(&found.gradle_dir, &found.module, pins, found.requires)?;
    for message in &needs.defaults {
        context.ui.message(message);
    }
    Ok(Some(needs))
}

/// The JDK the project needs: `jdk:` of `droidless.yml`, else the pin (D10).
pub(super) fn jdk_minimum(context: &Context<'_>, pins: &SdkPins) -> Result<u32> {
    Ok(context
        .project_file()?
        .and_then(|file| file.jdk)
        .unwrap_or(pins.jdk_min))
}

/// Where the SDK and the JDK of `project` are looked for; every tool the search runs is kept from
/// the variables `scrub` names (see [`key_variables`]).
pub(super) fn places<'c>(
    context: &'c Context<'_>,
    project: &'c Path,
    scrub: &'c [String],
) -> SdkPlaces<'c> {
    SdkPlaces {
        env: context.env,
        dirs: &context.dirs,
        config: &context.config,
        platform: context.seams.platform,
        project: Some(project),
        scrub,
    }
}

/// The report's line of the tools the project's type needs (M8 D12).
fn tools_line(tools: &[ToolStatus]) -> String {
    if tools.is_empty() {
        return "Tools: none needed".to_owned();
    }
    let each: Vec<String> = tools
        .iter()
        .map(|tool| match (&tool.version, tool.found) {
            (Some(version), true) => format!("{} {version}", tool.name),
            (None, true) => tool.name.clone(),
            (_, false) => format!("{} not found", tool.name),
        })
        .collect();
    format!("Tools: {}", each.join(", "))
}

/// Every package `needs` names, as `sdkmanager` names it.
fn ids(needs: &Needs) -> Vec<String> {
    missing(needs, &Installed::default())
}

pub(super) fn sdk_json(sdk: &Sdk) -> Value {
    json!({"path": sdk.path.display().to_string(), "source": sdk.source.label()})
}

pub(super) fn jdk_json(jdk: &Jdk) -> Value {
    json!({
        "path": jdk.home.display().to_string(),
        "major": jdk.major,
        "source": jdk.source.label(),
    })
}

/// `path` as the config records it: a relative one resolved against the current directory.
fn absolute(path: &Path) -> Result<PathBuf> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        fs::canonicalize(path)
    }
}

/// The project as a message names it: `.` is shown as the directory it is.
fn shown(project: &Path) -> PathBuf {
    if project.is_absolute() {
        project.to_path_buf()
    } else {
        fs::canonicalize(project).unwrap_or_else(|_| project.to_path_buf())
    }
}

/// Whether two paths name one directory once their symlinks are resolved.
fn same(a: &Path, b: &Path) -> bool {
    let resolved = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    resolved(a) == resolved(b)
}

#[cfg(test)]
#[path = "setup_test.rs"]
mod tests;
