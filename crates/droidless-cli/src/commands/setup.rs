//! `droidless setup`: the Android SDK and the JDK a build uses. Alone it reports and changes
//! nothing (D40); `--sdk` and `--jdk` record a place (D39); `--download` fills an SDK from Google,
//! only once the user has accepted Google's licences (D3, D11).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use droidless_core::{
    Dirs, Error, OutputMode, Random, Result, SdkPins, UserConfig, fs, licence_needed,
};
use droidless_sdk::{
    Installed, Jdk, Licences, Needs, Places as SdkPlaces, Sdk, SdkSource, check_local_properties,
    fetch, find_sdk, install_tools, installed, missing, project_needs, require_jdk,
    require_native_build_host, require_sdk, run_sdkmanager, sdkmanager, tools_download,
};
use serde_json::{Value, json};

use crate::cli::SetupArgs;
use crate::context::Context;

/// The size of the command-line tools download the licence question names, in megabytes: about
/// what Google's download page lists for each system.
const CMDLINE_TOOLS_MB: u32 = 182;
/// The module of a project whose `droidless.yml` names none.
const DEFAULT_MODULE: &str = "app";
const BUILD_FILES: [&str; 2] = ["build.gradle.kts", "build.gradle"];

/// `droidless setup [--sdk <path>] [--jdk <path>] [--download [--accept-licenses]] [--dry-run]`.
///
/// # Errors
///
/// Fails in the `sdk` stage when a place given is not an SDK or a JDK, when `local.properties`
/// names another SDK (D8), when the system cannot build (D11), or when the download or
/// `sdkmanager` fails; in the `input` stage when the licence is not accepted (D3); in the `config`
/// stage when `droidless.yml` or the project's build file cannot be read.
pub(crate) fn setup(context: &mut Context<'_>, args: &SetupArgs) -> Result<()> {
    if args.download {
        download(context, args)
    } else {
        report(context, args)
    }
}

/// D40's report; with `--sdk` or `--jdk`, the place is checked and recorded first (D39).
fn report(context: &mut Context<'_>, args: &SetupArgs) -> Result<()> {
    let pins = (context.seams.sdk_pins)()?;
    let project = context.project_dir();
    let minimum = jdk_minimum(context, &pins)?;
    let runner = Arc::clone(&context.seams.runner);
    let (sdk, jdk) = {
        let places = places(context, &project);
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
        check_local_properties(&project, sdk)?;
    }
    let needs = needs_of(context, &project, &pins)?;
    let have = match &sdk {
        Ok(sdk) => installed(&sdk.path)?,
        Err(_) => Installed::default(),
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

    lines.push(match &sdk {
        Ok(sdk) => format!("SDK: {} (from {})", sdk.path.display(), sdk.source.label()),
        Err(error) => format!("SDK: none — {}", error.cause()),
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
    lines.push(match &needs {
        Some(needs) => format!("Needs: {}", ids(needs).join(", ")),
        None => format!(
            "Needs: nothing, no Android project in {}",
            shown(&project).display()
        ),
    });
    lines.push(if absent.is_empty() {
        "Missing: nothing".to_owned()
    } else {
        format!("Missing: {}", absent.join(", "))
    });
    let ready = sdk.is_ok() && jdk.is_ok() && absent.is_empty();
    lines.push(next(context, &sdk, &jdk, &absent));

    let value = json!({
        "sdk": sdk.as_ref().ok().map(sdk_json),
        "jdk": jdk.as_ref().ok().map(jdk_json),
        "needs": needs.as_ref().map(ids),
        "missing": absent,
        "installed": Vec::<String>::new(),
        "downloaded": false,
        "recorded": recorded,
        "ready": ready,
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
    let project = context.project_dir();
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
    check_local_properties(&project, &chosen)?;
    let minimum = jdk_minimum(context, &pins)?;
    let runner = Arc::clone(&context.seams.runner);
    let (jdk, record_path) = {
        let places = places(context, &project);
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
        if record_path {
            lines.push(record(
                context,
                "sdk.path",
                &target,
                dry,
                UserConfig::set_sdk_path,
            )?);
        }
        outcome.recorded = record_path && !dry;
        outcome.ready = true;
        return context.ui.result(&lines.join("\n"), &outcome.json());
    }

    if dry {
        let mut lines = Vec::new();
        if tools {
            lines.push(format!(
                "Would download the command-line tools ({CMDLINE_TOOLS_MB} MB) into {}.",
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
        if record_path {
            lines.push(record(
                context,
                "sdk.path",
                &target,
                dry,
                UserConfig::set_sdk_path,
            )?);
        }
        return context.ui.result(&lines.join("\n"), &outcome.json());
    }

    // D3: both gates are answered by the user at a terminal or by their --accept-licenses; this
    // refuses before anything is downloaded when neither can answer.
    if !args.accept_licenses {
        let interaction = context.settings.interaction;
        if context.ui.mode() == OutputMode::Json || interaction.no_input || !interaction.terminal {
            return Err(licence_needed());
        }
    }

    let mut lines = Vec::new();
    if tools {
        context.accept_licence(&licence_question(&target), args.accept_licenses)?;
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
        run_sdkmanager(&*runner, &sdkmanager(&target, &jdk, &absent, licences))?;
        lines.push(format!(
            "Installed {} into {}.",
            absent.join(", "),
            target.display()
        ));
    }
    if record_path {
        lines.push(record(
            context,
            "sdk.path",
            &target,
            false,
            UserConfig::set_sdk_path,
        )?);
    }
    outcome.installed = &absent;
    outcome.recorded = record_path;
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
            "jdk": jdk_json(self.jdk),
            "needs": self.needs.map(ids),
            "missing": self.absent,
            "installed": self.installed,
            "downloaded": self.downloaded,
            "recorded": self.recorded,
            "ready": self.ready,
            "dryRun": self.dry,
        })
    }
}

/// D3's first gate.
fn licence_question(target: &Path) -> String {
    format!(
        "Google's Android SDK is under the Android Software Development Kit License Agreement \
         (https://developer.android.com/studio/terms). Accept it and download the command-line \
         tools ({CMDLINE_TOOLS_MB} MB) into {}?",
        target.display()
    )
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

/// The command that comes next after the report: what fixes the first thing wrong.
fn next(context: &Context<'_>, sdk: &Result<Sdk>, jdk: &Result<Jdk>, absent: &[String]) -> String {
    let fix = |error: &Error| format!("Next: {}", error.fix().unwrap_or_else(|| error.cause()));
    match (sdk, jdk) {
        (Err(error), _) | (Ok(_), Err(error)) => fix(error),
        (Ok(sdk), Ok(_)) if !absent.is_empty() => {
            if same(&sdk.path, &context.dirs.data.join("sdk")) {
                "Next: droidless setup --download".to_owned()
            } else {
                format!(
                    "Next: droidless setup --download --sdk {}",
                    sdk.path.display()
                )
            }
        }
        (Ok(_), Ok(_)) => "Ready to build.".to_owned(),
    }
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

/// The SDK packages the project needs, its D5 messages shown; `None` outside an Android project:
/// no `droidless.yml` and no build file in the default module.
fn needs_of(context: &mut Context<'_>, project: &Path, pins: &SdkPins) -> Result<Option<Needs>> {
    let file = context.project_file()?;
    let module = file
        .and_then(|file| file.gradle.as_ref())
        .and_then(|gradle| gradle.module.clone());
    let in_project = file.is_some()
        || BUILD_FILES
            .iter()
            .any(|name| fs::exists(&project.join(DEFAULT_MODULE).join(name)));
    if !in_project {
        return Ok(None);
    }
    let needs = project_needs(project, module.as_deref().unwrap_or(DEFAULT_MODULE), pins)?;
    for message in &needs.defaults {
        context.ui.message(message);
    }
    Ok(Some(needs))
}

/// The JDK the project needs: `jdk:` of `droidless.yml`, else the pin (D10).
fn jdk_minimum(context: &Context<'_>, pins: &SdkPins) -> Result<u32> {
    Ok(context
        .project_file()?
        .and_then(|file| file.jdk)
        .unwrap_or(pins.jdk_min))
}

fn places<'c>(context: &'c Context<'_>, project: &'c Path) -> SdkPlaces<'c> {
    SdkPlaces {
        env: context.env,
        dirs: &context.dirs,
        config: &context.config,
        platform: context.seams.platform,
        project: Some(project),
    }
}

/// Every package `needs` names, as `sdkmanager` names it.
fn ids(needs: &Needs) -> Vec<String> {
    missing(needs, &Installed::default())
}

fn sdk_json(sdk: &Sdk) -> Value {
    json!({"path": sdk.path.display().to_string(), "source": sdk.source.label()})
}

fn jdk_json(jdk: &Jdk) -> Value {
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
