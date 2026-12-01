//! `droidless setup`: the Android SDK and the JDK a build uses. Alone it reports and changes
//! nothing (D40); `--sdk` and `--jdk` record a place (D39); `--download` fills an SDK from Google,
//! only once the user has accepted Google's licences (D3, D11). `--docker` reports Docker, the
//! build image and the SDK pack; `--docker --image-only` builds the image and nothing else (M7b
//! D10); `--docker --download` fills the SDK pack in a container, the licences answered by the user
//! as on this system (M7b D6); `--docker --sdk <path>` copies a Linux SDK into it (M7b D7).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use droidless_core::{
    Arch, Dirs, Error, IMAGE_JDK_DEFAULT, Os, OutputMode, Platform, Random, Result, SdkPins, Stage,
    UserConfig, fs, licence_needed, rfc3339,
};
use droidless_sdk::{
    Docker, Installed, Jdk, Licences, Needs, OwnImage, PACK_DROIDLESS, PACK_TOOLS, PACK_VOLUME,
    PackManifest, PackSource, PackState, Places as SdkPlaces, Sdk, SdkSource, check_linux_sdk,
    check_local_properties, copy_into_pack, fetch, fill_pack, find_sdk, install_tools, installed,
    missing, pack_exists, pack_packages, pack_state, project_needs, require_jdk,
    require_native_build_host, require_sdk, run_sdkmanager, sdkmanager, tools_download,
    unpack_tools, write_pack_manifest,
};
use serde_json::{Value, json};

use super::signing::key_variables;
use crate::cli::SetupArgs;
use crate::context::Context;

/// The module of a project whose `droidless.yml` names none.
const DEFAULT_MODULE: &str = "app";
const BUILD_FILES: [&str; 2] = ["build.gradle.kts", "build.gradle"];
/// The system the containers run, whose command-line tools fill the SDK pack (M7b D4).
const CONTAINER: Platform = Platform {
    os: Os::Linux,
    arch: Arch::X86_64,
};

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
        return docker(context, args);
    }
    if args.download {
        download(context, args)
    } else {
        report(context, args)
    }
}

/// `setup --docker`: alone, the report of Docker, the image and the SDK pack (M7b pre-flight 10);
/// `--image-only`, the image; `--download`, the pack filled from Google (D6); `--sdk`, a Linux SDK
/// copied into it (D7).
fn docker(context: &mut Context<'_>, args: &SetupArgs) -> Result<()> {
    if args.image_only {
        return image_only(context, args);
    }
    // Pre-flight 21: clap has no conflict that holds only under --docker.
    if args.download && args.tools.sdk.is_some() {
        return Err(Error::new(
            Stage::Usage,
            "setup --docker takes --download or --sdk, not both",
        )
        .with_fix(
            "pass --download to fill the SDK pack from Google, or --sdk to copy a Linux SDK into it",
        ));
    }
    if args.download {
        docker_download(context, args)
    } else if let Some(sdk) = &args.tools.sdk {
        docker_copy(context, args, sdk)
    } else {
        docker_report(context, args)
    }
}

/// The JDK major of droidless's image for the project: `jdk:` of `droidless.yml`, else 17.
fn image_major(context: &Context<'_>) -> Result<u32> {
    Ok(context
        .project_file()?
        .and_then(|file| file.jdk)
        .unwrap_or(IMAGE_JDK_DEFAULT))
}

/// `setup --docker --image-only`: droidless's build image for the project's `jdk:`, built when it
/// is not there, and nothing else; under `--dry-run` only the line that says it would be built.
fn image_only(context: &mut Context<'_>, args: &SetupArgs) -> Result<()> {
    let runner = Arc::clone(&context.seams.runner);
    let docker = Docker::require(&*runner, context.seams.platform)?;
    let major = image_major(context)?;
    let image = docker.own_image(major)?;
    let dry = args.dry.dry_run;
    let built = !image.present && !dry;
    if built {
        docker.build_image(&image, &context.ui)?;
    }
    let line = if image.present {
        format!("The droidless image {} is built.", image.tag)
    } else if dry {
        would_build(&image)
    } else {
        format!("Built the droidless image {}.", image.tag)
    };
    let value = json!({
        "image": image.tag,
        "jdk": major,
        "built": built,
        "dryRun": dry,
    });
    context.ui.result(&line, &value)
}

fn would_build(image: &OwnImage) -> String {
    format!(
        "Would build the droidless image {} (JDK {}).",
        image.tag, image.jdk_major
    )
}

/// The pack as `setup --docker` names it.
fn pack_named() -> String {
    format!("the SDK pack {PACK_VOLUME}")
}

/// `setup --docker` alone: Docker, the image and the pack, and what the project needs of it. It
/// never builds, pulls or creates anything: with no image the pack is reported unread.
fn docker_report(context: &mut Context<'_>, args: &SetupArgs) -> Result<()> {
    let runner = Arc::clone(&context.seams.runner);
    let docker = Docker::require(&*runner, context.seams.platform)?;
    let image = docker.own_image(image_major(context)?)?;
    let state = if image.present {
        Some(pack_state(&docker, &image.tag)?)
    } else if pack_exists(&docker)? {
        None
    } else {
        Some(PackState::Absent)
    };
    let pins = (context.seams.sdk_pins)()?;
    let project = context.project_dir();
    let (needs, project_problem) = match needs_of(context, &project, &pins) {
        Ok(needs) => (needs, None),
        Err(error) => (None, Some(error)),
    };
    let manifest = match &state {
        Some(PackState::Filled(manifest)) => Some(manifest),
        _ => None,
    };
    let absent = match (&needs, &state) {
        (Some(needs), Some(PackState::Filled(manifest))) => {
            Some(missing(needs, &Installed::from_ids(&manifest.packages)))
        }
        (Some(needs), Some(_)) => Some(ids(needs)),
        (None, _) => Some(Vec::new()),
        (Some(_), None) => None,
    };

    let mut lines = vec![
        "Docker: running".to_owned(),
        if image.present {
            format!("Image: {}", image.tag)
        } else {
            format!(
                "Image: {}, not built yet — droidless builds it when it is first needed",
                image.tag
            )
        },
        match &state {
            None => format!(
                "SDK pack: {PACK_VOLUME}, there and unread: droidless reads it with its image"
            ),
            Some(PackState::Absent) => "SDK pack: none".to_owned(),
            Some(PackState::NoManifest) => {
                format!("SDK pack: {PACK_VOLUME}, with no manifest: a fill did not finish")
            }
            Some(PackState::Filled(manifest)) => format!(
                "SDK pack: {PACK_VOLUME} ({}, {}, droidless {}): {}",
                source_label(manifest.source),
                manifest.created_at,
                manifest.droidless,
                manifest.packages.join(", ")
            ),
        },
        match (&needs, &project_problem) {
            (_, Some(error)) => format!("Needs: unknown — {}", error.cause()),
            (Some(needs), None) => format!("Needs: {}", ids(needs).join(", ")),
            (None, None) => format!(
                "Needs: nothing, no Android project in {}",
                shown(&project).display()
            ),
        },
        match &absent {
            None => "Missing: unknown until the pack is read".to_owned(),
            Some(absent) if absent.is_empty() => "Missing: nothing".to_owned(),
            Some(absent) => format!("Missing: {}", absent.join(", ")),
        },
    ];
    let next = if let Some(error) = &project_problem {
        Some(error.fix().unwrap_or_else(|| error.cause()).to_owned())
    } else {
        match (&state, &absent) {
            (None, _) => Some(
                "droidless setup --docker --image-only, then droidless setup --docker".to_owned(),
            ),
            (Some(PackState::Absent), _) => Some(
                "droidless setup --docker --download, or droidless setup --docker --sdk <linux sdk>"
                    .to_owned(),
            ),
            (Some(PackState::NoManifest), _) => {
                Some("droidless setup --docker --download".to_owned())
            }
            (Some(PackState::Filled(_)), Some(absent)) if !absent.is_empty() => {
                Some("droidless setup --docker --download".to_owned())
            }
            (Some(PackState::Filled(_)), _) => None,
        }
    };
    lines.push(match &next {
        Some(next) => format!("Next: {next}"),
        None => "Ready to build in Docker.".to_owned(),
    });
    let value = json!({
        "docker": true,
        "image": {"tag": image.tag, "present": image.present},
        "pack": {
            "volume": PACK_VOLUME,
            "present": !matches!(state, Some(PackState::Absent)),
            "read": state.is_some(),
            "manifest": manifest,
        },
        "needs": needs.as_ref().map(ids),
        "projectProblem": project_problem.as_ref().map(ToString::to_string),
        "missing": absent,
        "ready": next.is_none(),
        "next": next,
        "dryRun": args.dry.dry_run,
    });
    context.ui.result(&lines.join("\n"), &value)
}

fn source_label(source: PackSource) -> &'static str {
    match source {
        PackSource::Download => "downloaded",
        PackSource::Copy => "copied",
    }
}

/// `setup --docker --download`: the image when it is not there, then, in a container, Google's
/// Linux tools and the packages the project needs that the pack lacks, the licences answered by
/// the user (D6). Under `--dry-run` it only asks Docker about the image and the volume.
fn docker_download(context: &mut Context<'_>, args: &SetupArgs) -> Result<()> {
    let dry = args.dry.dry_run;
    // D3, before any `docker` (pre-flight 27): no terminal, --no-input or --json, and the licences
    // can be answered only by --accept-licenses. Whether anything is missing is not known yet.
    if !dry && !args.accept_licenses {
        let interaction = context.settings.interaction;
        if context.ui.mode() == OutputMode::Json || interaction.no_input || !interaction.terminal {
            return Err(licence_needed());
        }
    }
    let pins = (context.seams.sdk_pins)()?;
    let project = context.project_dir();
    let needs = needs_of(context, &project, &pins)?;
    let runner = Arc::clone(&context.seams.runner);
    let docker = Docker::require(&*runner, context.seams.platform)?;
    let image = docker.own_image(image_major(context)?)?;
    let pack = pack_named();
    let mut outcome = PackOutcome {
        image: &image,
        image_built: false,
        needs: needs.as_ref(),
        absent: None,
        downloaded: false,
        installed: &[],
        ready: false,
        dry,
    };

    if dry {
        let mut lines = Vec::new();
        if !image.present {
            lines.push(would_build(&image));
        }
        let wanted = needs.as_ref().map(ids).unwrap_or_default();
        if pack_exists(&docker)? {
            lines.push(format!(
                "Would read {pack}, then download the command-line tools ({} MB) for Linux if \
                 it lacks them{}.",
                pins.cmdline_tools_mb,
                if wanted.is_empty() {
                    String::new()
                } else {
                    format!(" and install those of {} it lacks", wanted.join(", "))
                }
            ));
        } else {
            lines.push(format!(
                "Would download the command-line tools ({} MB) for Linux into {pack}.",
                pins.cmdline_tools_mb
            ));
            if !wanted.is_empty() {
                lines.push(format!("Would install {} into {pack}.", wanted.join(", ")));
            }
            outcome.absent = Some(wanted);
        }
        return context.ui.result(&lines.join("\n"), &outcome.json());
    }

    if !image.present {
        docker.build_image(&image, &context.ui)?;
        outcome.image_built = true;
    }
    let previous = match pack_state(&docker, &image.tag)? {
        PackState::Filled(manifest) => Some(manifest),
        PackState::Absent | PackState::NoManifest => None,
    };
    let have = previous
        .as_ref()
        .map(|manifest| Installed::from_ids(&manifest.packages))
        .unwrap_or_default();
    let absent = needs
        .as_ref()
        .map(|needs| missing(needs, &have))
        .unwrap_or_default();
    let tools = !have.cmdline_tools;
    outcome.absent = Some(absent.clone());

    if !tools && absent.is_empty() {
        outcome.ready = true;
        let line = format!(
            "Nothing to install: {pack} has what {} needs.",
            shown(&project).display()
        );
        return context.ui.result(&line, &outcome.json());
    }

    let mut lines = Vec::new();
    let unpacked = if tools {
        context.accept_licence(&licence_question(&pack, &pins), args.accept_licenses)?;
        // The containers' system, whatever this one is (D4, pre-flight 27).
        let download = tools_download(CONTAINER, &pins)?;
        context
            .ui
            .message(&format!("Downloading {} …", download.url));
        let transport = context.transport()?;
        let zip = fetch(&*transport, &download, &context.dirs.cache)?;
        let unpacked = unpack_tools(&zip, &context.dirs.cache)?;
        outcome.downloaded = true;
        lines.push(format!(
            "Downloaded the command-line tools for Linux into {pack}."
        ));
        Some(unpacked)
    } else {
        None
    };
    let licences = if args.accept_licenses {
        Licences::AcceptedByFlag
    } else {
        Licences::AtTerminal
    };
    if !absent.is_empty() {
        context
            .ui
            .message(&format!("Installing {} into {pack} …", absent.join(", ")));
    }
    let fill = fill_pack(
        &docker,
        &image.tag,
        unpacked.as_deref(),
        &absent,
        licences,
        context.settings.stdout_terminal,
    )?;
    run_sdkmanager(&*runner, &fill)?;
    // The manifest says what the volume holds, read back from its directories as D7 reads a copy:
    // sdkmanager can end with 0 having skipped a package whose licence was declined.
    let packages = pack_packages(&docker, &image.tag)?;
    let manifest = PackManifest {
        packages,
        source: PackSource::Download,
        created_at: rfc3339(context.seams.clock.now()),
        droidless: PACK_DROIDLESS.to_owned(),
    };
    write_pack_manifest(&docker, &image.tag, &manifest)?;
    let wanted = tools.then(|| PACK_TOOLS.to_owned());
    let skipped: Vec<&String> = absent
        .iter()
        .chain(wanted.as_ref())
        .filter(|id| !manifest.packages.contains(id))
        .collect();
    if !skipped.is_empty() {
        let skipped: Vec<&str> = skipped.iter().map(|id| id.as_str()).collect();
        return Err(Error::new(
            Stage::Sdk,
            format!(
                "sdkmanager did not install {} into {pack}; a licence may have been declined or \
                 the package not found",
                skipped.join(", ")
            ),
        )
        .with_fix("run droidless setup --docker --download again"));
    }
    if !absent.is_empty() {
        lines.push(format!("Installed {} into {pack}.", absent.join(", ")));
    }
    outcome.installed = &absent;
    outcome.ready = true;
    context.ui.result(&lines.join("\n"), &outcome.json())
}

/// What `setup --docker --download` did, as its JSON says it.
struct PackOutcome<'o> {
    image: &'o OwnImage,
    image_built: bool,
    needs: Option<&'o Needs>,
    /// What the pack lacks; `None` when the pack was not read.
    absent: Option<Vec<String>>,
    downloaded: bool,
    installed: &'o [String],
    ready: bool,
    dry: bool,
}

impl PackOutcome<'_> {
    fn json(&self) -> Value {
        json!({
            "image": self.image.tag,
            "imageBuilt": self.image_built,
            "pack": PACK_VOLUME,
            "needs": self.needs.map(ids),
            "missing": self.absent,
            "downloaded": self.downloaded,
            "installed": self.installed,
            "ready": self.ready,
            "dryRun": self.dry,
        })
    }
}

/// `setup --docker --sdk <path>`: the Linux SDK at `sdk` copied into the pack (D7); under
/// `--dry-run` the SDK is checked and Docker asked about the image only.
fn docker_copy(context: &mut Context<'_>, args: &SetupArgs, sdk: &Path) -> Result<()> {
    let dry = args.dry.dry_run;
    let checked = check_linux_sdk(sdk)?;
    let runner = Arc::clone(&context.seams.runner);
    let docker = Docker::require(&*runner, context.seams.platform)?;
    let image = docker.own_image(image_major(context)?)?;
    let pack = pack_named();
    let mut lines = Vec::new();
    let image_built = !image.present && !dry;
    if dry {
        if !image.present {
            lines.push(would_build(&image));
        }
        lines.push(format!("Would copy {} into {pack}.", checked.display()));
    } else {
        if image_built {
            docker.build_image(&image, &context.ui)?;
        }
        context
            .ui
            .message(&format!("Copying {} into {pack} …", checked.display()));
        copy_into_pack(
            &docker,
            &image.tag,
            &checked,
            &rfc3339(context.seams.clock.now()),
        )?;
        lines.push(format!("Copied {} into {pack}.", checked.display()));
    }
    let value = json!({
        "image": image.tag,
        "imageBuilt": image_built,
        "pack": PACK_VOLUME,
        "copied": checked.display().to_string(),
        "dryRun": dry,
    });
    context.ui.result(&lines.join("\n"), &value)
}

/// D40's report; with `--sdk` or `--jdk`, the place is checked and recorded first (D39). It exits 0
/// whatever it finds, but for D8 and a place the user named: what it cannot read is a problem
/// it reports.
fn report(context: &mut Context<'_>, args: &SetupArgs) -> Result<()> {
    let pins = (context.seams.sdk_pins)()?;
    let project = context.project_dir();
    let (minimum, mut project_problem) = match jdk_minimum(context, &pins) {
        Ok(minimum) => (minimum, None),
        Err(error) => (pins.jdk_min, Some(error)),
    };
    let runner = Arc::clone(&context.seams.runner);
    let scrub = key_variables(context, None);
    let (sdk, jdk) = {
        let places = places(context, &project, &scrub);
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
    let next = next(
        context,
        sdk.as_ref().ok(),
        [sdk_problem, jdk_problem, project_problem.as_ref()],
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
        "needs": needs.as_ref().map(ids),
        "projectProblem": project_problem.as_ref().map(ToString::to_string),
        "missing": absent,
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
    let scrub = key_variables(context, None);
    let (jdk, record_path) = {
        let places = places(context, &project, &scrub);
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

/// What comes next after the report: the fix of the first problem, else the download of what is
/// missing; `None` when the SDK and the JDK have what the project needs.
fn next(
    context: &Context<'_>,
    sdk: Option<&Sdk>,
    problems: [Option<&Error>; 3],
    absent: &[String],
) -> Option<String> {
    if let Some(error) = problems.into_iter().flatten().next() {
        return Some(error.fix().unwrap_or_else(|| error.cause()).to_owned());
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
