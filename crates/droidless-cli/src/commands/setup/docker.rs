//! `droidless setup --docker`: the report of Docker, the build image and the SDK pack; the image
//! alone (M7b D10); the pack filled from Google in a container, the licences answered by the user
//! (M7b D6); a Linux SDK copied into it (M7b D7).

use std::path::Path;
use std::sync::Arc;

use droidless_build::kit;
use droidless_core::{Arch, Error, IMAGE_JDK_DEFAULT, Os, Platform, Result, Stage, rfc3339};
use droidless_manifest::ProjectType;
use droidless_sdk::{
    Docker, Installed, Kit, Licences, Needs, OwnImage, PACK_DROIDLESS, PACK_TOOLS, PACK_VOLUME,
    PackManifest, PackSource, PackState, Pull, cannot_run_amd64, check_linux_sdk, copy_into_pack,
    fetch, fill_pack, missing, pack_exists, pack_packages, pack_state, run_sdkmanager,
    tools_download, unpack_tools, write_pack_manifest,
};
use serde_json::{Value, json};

use super::{ids, licence_question, needs_of, refuse_unanswerable_licences, shown};
use crate::cli::SetupArgs;
use crate::commands::build::pull_unless;
use crate::context::Context;

/// The system the containers run, whose command-line tools fill the SDK pack (M7b D4).
const CONTAINER: Platform = Platform {
    os: Os::Linux,
    arch: Arch::X86_64,
};

/// `setup --docker`: alone, the report of Docker, the image and the SDK pack (M7b pre-flight 10);
/// `--image-only`, the image; `--download`, the pack filled from Google (D6); `--sdk`, a Linux SDK
/// copied into it (D7).
pub(super) fn setup(context: &mut Context<'_>, args: &SetupArgs) -> Result<()> {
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

/// The kit of droidless's image the project's `type:` builds in (M8 D14).
fn project_kit(context: &Context<'_>) -> Result<Kit> {
    Ok(kit(context
        .project_file()?
        .and_then(|file| file.kind)
        .unwrap_or(ProjectType::Gradle)))
}

/// `setup --docker --image-only`: droidless's build image for the project's `jdk:`, with the kit
/// its `type:` builds in (M8 D14), built when it is not there, and nothing else; under
/// `--dry-run` only the line that says it would be built. It reads no SDK of this system.
fn image_only(context: &mut Context<'_>, args: &SetupArgs) -> Result<()> {
    let runner = Arc::clone(&context.seams.runner);
    let docker = Docker::require(&*runner, context.seams.platform)?;
    let dry = args.dry.dry_run;
    context.require_amd64(&docker, pull_unless(dry))?;
    let major = image_major(context)?;
    let kit = project_kit(context)?;
    let image = docker.own_image(major, kit)?;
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
        "kit": (kit != Kit::Base).then(|| kit.name()),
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
    let image = docker.own_image(image_major(context)?, Kit::Base)?;
    // The report pulls nothing, so it checks with an image that is here: droidless's own when it
    // is, else the base, which a prune may have removed.
    let host = context.seams.platform;
    if !image.present {
        context.require_amd64(&docker, Pull::Never)?;
    } else if host.os == Os::Linux
        && host.arch != Arch::X86_64
        && docker.cannot_exec_amd64(&image.tag, Pull::Never)
    {
        return Err(cannot_run_amd64());
    }
    let state = if image.present {
        Some(pack_state(&docker, &image.tag, Pull::Never)?)
    } else if pack_exists(&docker)? {
        None
    } else {
        Some(PackState::Absent)
    };
    let pins = (context.seams.sdk_pins)()?;
    let project = context.project_dir()?;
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
    // D3, before any `docker` (pre-flight 27): whether anything is missing is not known yet.
    if !dry {
        refuse_unanswerable_licences(context, args.accept_licenses)?;
    }
    let pins = (context.seams.sdk_pins)()?;
    let project = context.project_dir()?;
    let needs = needs_of(context, &project, &pins)?;
    let runner = Arc::clone(&context.seams.runner);
    let docker = Docker::require(&*runner, context.seams.platform)?;
    context.require_amd64(&docker, pull_unless(dry))?;
    let image = docker.own_image(image_major(context)?, Kit::Base)?;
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
    let previous = match pack_state(&docker, &image.tag, Pull::Never)? {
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
    context.require_amd64(&docker, pull_unless(dry))?;
    let image = docker.own_image(image_major(context)?, Kit::Base)?;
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
