//! `droidless prepare`: the first stage of a build. With `--config` it syncs the overlay's work
//! copy from its source (D3); then it checks the type's native tools (D12) and runs the type's
//! steps, which hold `prepare.run` (D2, D5): a `gradle` project has `prepare.run` alone, a
//! `react-native` one the JS install, `prepare.run` and `expo prebuild` (D8, D9), a `tauri` one
//! the JS install, `prepare.run` and `tauri android init` with the SDK and its NDK (D10), and a
//! `cargo` one `prepare.run`, then `cargo metadata`, whose app the Gradle shell written into the
//! stage loads (D11). With `--docker` the sync and git stay on this system and each step runs in
//! a container of the type's kit, `rustup target add` first for `tauri` and `cargo` (D15, D17).

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use droidless_build::{
    Abi, BuildDir, CargoApp, DEFAULT_ABIS, DEFAULT_MIN_SDK, HostTools, Probe, SHELL_DIR, SRC_TAURI,
    Shell, StageName, StageRecord, Step, TAURI_TARGETS, ToolContainer, ToolStatus, cargo_app,
    cargo_tool_report, check_shell_keys, checkout_root, host_command, install_step, js_project,
    kit, layout, metadata_step, prepare_run_steps, react_native_steps, require_src_tauri,
    require_tools, run_steps, rustup_targets_step, should_install, shown, skipped_line, sync,
    tauri_cli, tauri_steps, tool_container_command, tool_container_failed, tool_report,
    write_shell,
};
use droidless_core::{
    Error, Os, Output, ProcessRunner, Result, SdkPins, Stage, fs, quoted, rfc3339, shell_pins,
};
use droidless_manifest::{PROJECT_FILE, ProjectFile, ProjectType};
use droidless_sdk::{
    Docker, PACK_PATH, Pull, node_modules_volume, project_needs, require_native_build_host,
    require_pack,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::build::{container_user, host_ndk, host_sdk, inside, kit_image};
use super::signing::{key_variables, keyless_runner};
use super::{HeldLock, StageOutcome, in_stage, stage_record};
use crate::cli::PrepareArgs;
use crate::context::Context;

/// Prepare's own `stage.json`: the stage record and the project's type, which `build` reads with
/// `BuildDir::record` (D13).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PrepareRecord {
    #[serde(flatten)]
    pub(crate) stage: StageRecord,
    /// `ProjectType::name`.
    #[serde(rename = "type")]
    pub(crate) kind: String,
    /// Whether prepare ran in Docker: a build in the other mode is refused (D13).
    #[serde(default)]
    pub(crate) docker: bool,
    /// A `cargo` project's app, whose library the shell loads (D11, D13).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) cargo: Option<CargoApp>,
    /// A `cargo` project's `cargo.minSdk`, which the shell's manifest says: `cargo ndk` must build
    /// the libraries for the same level, or Android versions the manifest admits cannot load them.
    #[serde(rename = "minSdk", default, skip_serializing_if = "Option::is_none")]
    pub(crate) min_sdk: Option<u32>,
}

/// Where a tool container mounts the prepare's root.
const WORK: &str = "/work";
/// `docker run`'s own exit when it could not start the container.
const DOCKER_FAILED: i32 = 125;

/// The ABIs a `cargo` project builds: `cargo.abis`, else [`DEFAULT_ABIS`].
pub(super) fn cargo_abis(file: Option<&ProjectFile>) -> Vec<Abi> {
    let named: Vec<Abi> = file
        .and_then(|file| file.cargo.as_ref())
        .and_then(|cargo| cargo.abis.as_ref())
        .map(|abis| abis.iter().filter_map(|abi| Abi::parse(abi)).collect())
        .unwrap_or_default();
    if named.is_empty() {
        DEFAULT_ABIS.to_vec()
    } else {
        named
    }
}

/// The `minSdk` of a `cargo` project: `cargo.minSdk`, else [`DEFAULT_MIN_SDK`].
pub(super) fn cargo_min_sdk(file: Option<&ProjectFile>) -> u32 {
    file.and_then(|file| file.cargo.as_ref())
        .and_then(|cargo| cargo.min_sdk)
        .unwrap_or(DEFAULT_MIN_SDK)
}

/// The native tools of `kind` that `probe` asks about (D12), a `cargo` project's for its own
/// ABIs.
pub(super) fn native_tools(
    kind: ProjectType,
    file: Option<&ProjectFile>,
    probe: Probe<'_>,
    runner: &dyn ProcessRunner,
) -> Vec<ToolStatus> {
    if kind == ProjectType::Cargo {
        cargo_tool_report(&cargo_abis(file), probe, runner)
    } else {
        tool_report(kind, probe, runner)
    }
}

/// The prepare stage, on this system or, with `--docker`, in containers: then no check of this
/// system, whose steps run in an amd64 container on any Linux or macOS host (M7b D12).
///
/// # Errors
///
/// Fails in the `sdk` stage on a system droidless does not build on (D11), and with `--docker` in
/// the `run` stage on Windows; in the `prepare` stage while another droidless holds the work copy,
/// when the sync is refused (D3), a native tool is missing (D12) or a step fails (D5); in the
/// `run` stage when Docker cannot run a step or a Tauri project's pack lacks what it needs; in the
/// `config` stage when `droidless.yml` or the overlay cannot be read.
pub(crate) fn prepare_stage(context: &mut Context<'_>, args: &PrepareArgs) -> Result<StageOutcome> {
    if !args.docker {
        require_native_build_host(context.seams.platform)?;
    } else if context.seams.platform.os == Os::Windows {
        // Docker's own refusal, before anything is read.
        let runner = Arc::clone(&context.seams.runner);
        Docker::require(&*runner, context.seams.platform)?;
    }
    prepared(context, args)
}

/// What the overlay's work copy is synced from and into.
struct WorkCopy {
    /// The overlay file, as given.
    file: PathBuf,
    source: PathBuf,
    /// The project inside the source, relative to it.
    dir: PathBuf,
    path: PathBuf,
}

/// The overlay's work copy, when `--config` names one.
fn work_copy(context: &Context<'_>) -> Result<Option<WorkCopy>> {
    let (Some(overlay), Some(path)) = (context.overlay()?, context.work_copy()?) else {
        return Ok(None);
    };
    Ok(Some(WorkCopy {
        file: overlay.file.clone(),
        source: overlay.source.clone(),
        dir: overlay.dir.clone(),
        path,
    }))
}

/// `base` with each plain part of `dir`, joined one at a time.
pub(super) fn joined(base: &Path, dir: &Path) -> PathBuf {
    dir.components()
        .filter(|part| matches!(part, Component::Normal(_)))
        .fold(base.to_path_buf(), |path, part| path.join(part))
}

/// Syncs the work copy, or says what the sync would do under `--dry-run`; its JSON and the files
/// it holds, relative to the work copy.
fn synced(
    context: &mut Context<'_>,
    work: &WorkCopy,
    dry_run: bool,
) -> Result<(Value, Vec<PathBuf>)> {
    let in_source = joined(&work.source, &work.dir).join(PROJECT_FILE);
    if fs::exists(&in_source) {
        context.ui.message(&format!(
            "{} is not read: {} describes the app.",
            in_source.display(),
            work.file.display()
        ));
    }
    let runner = keyless_runner(context);
    if dry_run {
        context.ui.message(&format!(
            "Would sync from {} into {}.",
            work.source.display(),
            work.path.display()
        ));
    }
    let done = sync(&runner, &work.source, &work.path, dry_run)?;
    for skipped in &done.skipped {
        context.ui.message(&skipped_line(skipped, &work.source));
    }
    if !dry_run {
        context.ui.message(&format!(
            "Synced {} files from {} into {} ({} removed).",
            done.copied,
            work.source.display(),
            work.path.display(),
            done.removed
        ));
    }
    let json = json!({
        "path": work.path.display().to_string(),
        "source": work.source.display().to_string(),
        "copied": done.copied,
        "removed": done.removed,
        "unchanged": done.unchanged,
    });
    Ok((json, done.tracked))
}

/// The prepare's root and steps of a `react-native` project (D5, D8, D9). In a work copy the root
/// is the work copy and the steps decide from the sync's list; a dry run reads the source, which
/// holds what the sync copies, since the work copy may not exist yet, and shows the work copy's
/// paths. In place, the root is the JS root, never above the git checkout's root.
fn react_native(
    context: &mut Context<'_>,
    project: &Path,
    work: Option<(&WorkCopy, &[PathBuf])>,
    commands: &[String],
    args: &PrepareArgs,
) -> Result<(PathBuf, Vec<Step>)> {
    // git, and `cargo tauri --version`, are asked without the upload key's names (D5).
    let runner = keyless_runner(context);
    let (dry_run, docker) = (args.dry.dry_run, args.docker);
    match work {
        Some((work, tracked)) if dry_run => {
            let source = fs::canonicalize(&work.source)?;
            let in_source = joined(&source, &work.dir);
            let mut steps = react_native_steps(
                &runner,
                &source,
                &in_source,
                &source,
                Some(tracked),
                commands,
                docker,
            )?;
            for step in &mut steps {
                if let Ok(inside) = Path::new(&step.tool.program).strip_prefix(&source) {
                    step.tool.program = work.path.join(inside).to_string_lossy().into_owned();
                }
            }
            Ok((work.path.clone(), steps))
        }
        Some((work, tracked)) => {
            let steps = react_native_steps(
                &runner,
                &work.path,
                project,
                &work.path,
                Some(tracked),
                commands,
                docker,
            )?;
            Ok((work.path.clone(), steps))
        }
        None => {
            let app = fs::canonicalize(project)?;
            let stop = checkout_root(&runner, &app)?.unwrap_or_else(|| app.clone());
            let js = js_project(&app, &stop)?;
            let install = js
                .as_ref()
                .map(|js| should_install(js, false, docker))
                .transpose()?;
            if install == Some(false) {
                context.ui.message("Using the project's node_modules.");
            }
            let root = js.map_or_else(|| app.clone(), |js| js.root);
            let steps = react_native_steps(&runner, &root, &app, &stop, None, commands, docker)?;
            Ok((root, steps))
        }
    }
}

/// The prepare's root and steps of a `tauri` project (D5, D8, D10), as [`react_native`] finds
/// them: the JS install when it runs, `prepare.run`, then `tauri android init` when
/// `src-tauri/gen/android` is absent, with the CLI the project names.
fn tauri(
    context: &mut Context<'_>,
    project: &Path,
    work: Option<&WorkCopy>,
    commands: &[String],
    args: &PrepareArgs,
) -> Result<(PathBuf, Vec<Step>)> {
    // git, and `cargo tauri --version`, are asked without the upload key's names (D5).
    let runner = keyless_runner(context);
    let (dry_run, docker) = (args.dry.dry_run, args.docker);
    match work {
        Some(work) if dry_run => {
            let source = fs::canonicalize(&work.source)?;
            let in_source = joined(&source, &work.dir);
            require_src_tauri(&in_source)?;
            let js = js_project(&in_source, &source)?;
            let cli = tauri_cli(&runner, js.as_ref(), docker, &in_source)?;
            let install = js.as_ref().map(|js| install_step(js, &source));
            let mut steps = tauri_steps(&cli, &source, &in_source, commands, install)?;
            for step in &mut steps {
                if let Ok(inside) = Path::new(&step.tool.program).strip_prefix(&source) {
                    step.tool.program = work.path.join(inside).to_string_lossy().into_owned();
                }
            }
            Ok((work.path.clone(), steps))
        }
        Some(work) => {
            require_src_tauri(project)?;
            let js = js_project(project, &work.path)?;
            let cli = tauri_cli(&runner, js.as_ref(), docker, project)?;
            let root = fs::canonicalize(&work.path)?;
            let install = js.as_ref().map(|js| install_step(js, &root));
            let steps = tauri_steps(&cli, &work.path, project, commands, install)?;
            Ok((work.path.clone(), steps))
        }
        None => {
            let app = fs::canonicalize(project)?;
            require_src_tauri(&app)?;
            let stop = checkout_root(&runner, &app)?.unwrap_or_else(|| app.clone());
            let js = js_project(&app, &stop)?;
            let cli = tauri_cli(&runner, js.as_ref(), docker, &app)?;
            // In Docker the container sees the whole checkout, so a Cargo workspace whose root is
            // above the project's builds there as it does natively (D17).
            let root = if docker {
                stop.clone()
            } else {
                js.as_ref()
                    .map_or_else(|| app.clone(), |js| js.root.clone())
            };
            let install = match &js {
                Some(js) if should_install(js, false, docker)? => Some(install_step(js, &root)),
                Some(_) => {
                    context.ui.message("Using the project's node_modules.");
                    None
                }
                None => None,
            };
            let steps = tauri_steps(&cli, &root, &app, commands, install)?;
            Ok((root, steps))
        }
    }
}

/// Where a prepare in Docker runs its steps (D17): the image of the type's kit, whether it is
/// droidless's own, its recipe, the pack's NDK for Tauri, and whom the containers run as.
struct Containers<'r> {
    docker: Docker<'r>,
    image: String,
    own: bool,
    recipe: String,
    ndk: Option<String>,
    user: Option<(u32, u32)>,
}

/// Docker, ready to run a `kind` project's steps: the kit's image, made when it is not here, and
/// for Tauri the pack, which must hold what `tauri android init` needs (D10).
fn containers<'r>(
    context: &Context<'_>,
    runner: &'r dyn ProcessRunner,
    layout: &droidless_build::Layout,
) -> Result<Containers<'r>> {
    let docker = Docker::require(runner, context.seams.platform)?;
    context.require_amd64(&docker, Pull::Missing)?;
    let (image, own, recipe) = kit_image(context, &docker, layout.kind)?;
    let ndk = if layout.kind == ProjectType::Tauri {
        let pins = (context.seams.sdk_pins)()?;
        let needs = project_needs(&layout.gradle_dir, &layout.module, &pins, layout.requires)?;
        let pull = if own { Pull::Never } else { Pull::Missing };
        require_pack(&docker, &image, &needs, pull)?;
        Some(format!(
            "{PACK_PATH}/ndk/{}",
            needs.ndk.unwrap_or_else(|| pins.ndk.clone())
        ))
    } else {
        None
    };
    let user = container_user(context, &docker)?;
    Ok(Containers {
        docker,
        image,
        own,
        recipe,
        ndk,
        user,
    })
}

/// The prepare stage: the overlay's work copy synced under its lock, the type's native tools
/// checked, then the type's steps run in the prepare's root, on this system or in containers,
/// then prepare's record.
fn prepared(context: &mut Context<'_>, args: &PrepareArgs) -> Result<StageOutcome> {
    let dry_run = args.dry.dry_run;
    let project = context.project_dir()?;
    // Owned, so the stage can borrow the context while it reads the file's keys.
    let owned = context.project_file()?.cloned();
    let file = owned.as_ref();
    let layout = layout(file, &project)?;
    let kind = layout.kind;
    let commands = file
        .and_then(|file| file.prepare.as_ref())
        .map(|prepare| prepare.run.clone())
        .unwrap_or_default();
    let env: Vec<(String, String)> = file
        .and_then(|file| file.env.clone())
        .map(|env| env.into_iter().collect())
        .unwrap_or_default();
    let work = work_copy(context)?;
    // Held until the stage ends, on every way out (D3).
    let _lock = match &work {
        Some(work) if !dry_run => Some(HeldLock::take(&work.path)?),
        _ => None,
    };
    let (work_json, tracked) = match &work {
        Some(work) => synced(context, work, dry_run)?,
        None => (Value::Null, Vec::new()),
    };
    // The prepare's root (D5) and the type's steps in it.
    let (root, steps): (PathBuf, Vec<Step>) = match kind {
        ProjectType::Gradle => {
            let (root, in_root) = match &work {
                Some(work) => (work.path.clone(), work.dir.clone()),
                None => (project.clone(), PathBuf::from(".")),
            };
            let steps = prepare_run_steps(&commands)
                .into_iter()
                .map(|mut step| {
                    step.tool.dir.clone_from(&in_root);
                    step
                })
                .collect();
            (root, steps)
        }
        ProjectType::ReactNative => react_native(
            context,
            &project,
            work.as_ref().map(|work| (work, tracked.as_slice())),
            &commands,
            args,
        )?,
        ProjectType::Tauri => tauri(context, &project, work.as_ref(), &commands, args)?,
        ProjectType::Cargo => {
            // The shell's keys are checked before anything runs.
            context.require_app()?;
            check_shell_keys(
                cargo_min_sdk(file),
                cargo_permissions(file),
                &(context.seams.sdk_pins)()?,
                &shown_file(context)?,
            )?;
            // In place in Docker the container sees the whole checkout, so a Cargo workspace whose
            // root is above the project builds there as it does natively (D17).
            let (root, project_in) = match &work {
                Some(work) => (work.path.clone(), project.clone()),
                None if args.docker => {
                    let app = fs::canonicalize(&project)?;
                    let top = checkout_root(&keyless_runner(context), &app)?;
                    (top.unwrap_or_else(|| app.clone()), app)
                }
                None => (project.clone(), project.clone()),
            };
            let metadata = metadata_step(&root, &project_in);
            let mut steps = prepare_run_steps(&commands);
            for step in &mut steps {
                step.tool.dir.clone_from(&metadata.tool.dir);
            }
            steps.push(metadata);
            (root, steps)
        }
    };
    // The project, relative to the root, as a tool's `dir`.
    let in_root = match &work {
        Some(work) => work.dir.clone(),
        None => inside(&fs::canonicalize(&root)?, &fs::canonicalize(&project)?),
    };
    let mut steps = steps;
    if args.docker {
        // In a container a step gets `env:` as its own; `rustup target add` gets none, so no
        // variable steers what it writes into the shared rustup volume (D15).
        for step in &mut steps {
            step.tool.env = env.iter().cloned().chain(step.tool.env.drain(..)).collect();
        }
        // A toolchain the project pins may lack the Android targets (D15). rustup reads the
        // pin from where cargo runs: Tauri's CLI runs it in `src-tauri/`, `cargo ndk` and
        // `cargo metadata` in the project, so the targets are added there.
        let (targets, dir): (Vec<&str>, PathBuf) = match kind {
            ProjectType::Tauri => (TAURI_TARGETS.to_vec(), in_root.join(SRC_TAURI)),
            ProjectType::Cargo => (
                cargo_abis(file).iter().map(|abi| abi.triple()).collect(),
                in_root.clone(),
            ),
            ProjectType::Gradle | ProjectType::ReactNative => (Vec::new(), in_root.clone()),
        };
        if !targets.is_empty() {
            let mut add = rustup_targets_step(&targets);
            add.tool.dir = dir;
            steps.insert(0, add);
        }
    }
    let json = json!({
        "type": kind.name(),
        "dryRun": dry_run,
        "workCopy": work_json,
        "steps": steps
            .iter()
            .map(|step| json!({"what": step.what, "command": shown(&step.tool)}))
            .collect::<Vec<_>>(),
        "gradleDir": layout.gradle_dir.display().to_string(),
    });
    let nothing = work.is_none() && steps.is_empty();
    if dry_run {
        for step in &steps {
            context
                .ui
                .message(&format!("Would run {}: {}.", step.what, shown(&step.tool)));
        }
        let human = if nothing {
            format!("Nothing to prepare for a {} project.", kind.name())
        } else {
            format!("Would prepare the {} project.", kind.name())
        };
        return Ok(StageOutcome {
            stage: StageName::Prepare,
            human,
            json,
        });
    }
    let runner = Arc::clone(&context.seams.runner);
    // In Docker the kit holds the tools, and the pack the SDK (D17).
    let containers = if args.docker && !steps.is_empty() {
        Some(containers(context, &*runner, &layout)?)
    } else {
        None
    };
    if !args.docker {
        require_tools(&native_tools(
            kind,
            file,
            Probe::at(&project),
            &keyless_runner(context),
        ))?;
    }
    // `tauri android init` needs the SDK and its NDK (D10), found on this system.
    let sdk = if kind == ProjectType::Tauri && !args.docker {
        let sdk = host_sdk(context, &layout.gradle_dir, args.sdk.as_deref())?;
        let ndk = host_ndk(context, &sdk, &layout)?;
        Some((sdk, ndk))
    } else {
        None
    };
    let started = rfc3339(context.seams.clock.now());
    let partial = BuildDir::new(&project).begin(StageName::Prepare)?;
    let host = HostTools {
        sdk: sdk.as_ref().map(|(sdk, _)| sdk),
        jdk: None,
        ndk: sdk.as_ref().map(|(_, ndk)| ndk.clone()),
        env: &env,
        scrub: key_variables(context, None),
    };
    // In place, the JS root's packages are the container's own (D15): the JS root is at or below
    // the root, and never above it.
    let modules = match (&work, kind) {
        (None, ProjectType::ReactNative | ProjectType::Tauri) if args.docker => {
            let top = fs::canonicalize(&root)?;
            let js = js_project(&fs::canonicalize(&project)?, &top)?
                .map_or_else(|| top.clone(), |js| js.root);
            Some((node_modules_volume(&js), inside(&top, &js)))
        }
        _ => None,
    };
    let container = containers.as_ref().map(|containers| ToolContainer {
        image: &containers.image,
        own_image: containers.own,
        kit: kit(kind),
        root: &root,
        user: containers.user,
        recipe: &containers.recipe,
        node_modules: modules
            .as_ref()
            .map(|(volume, js)| (volume.as_str(), js.as_path())),
        gradle_init_d: None,
        ndk: containers.ndk.as_deref(),
        pack: containers.ndk.is_some(),
    });
    // A step on this system, or in a container whose start Docker could not make (125).
    let run_one = |step: &Step| -> Result<Output> {
        let (Some(containers), Some(container)) = (&containers, &container) else {
            return runner.run(&host_command(&root, &step.tool, &host));
        };
        let command = tool_container_command(&containers.docker, container, &step.tool)?;
        let ran = runner.run(&command)?;
        if ran.status == DOCKER_FAILED {
            return Err(tool_container_failed(
                StageName::Prepare,
                &step.what,
                ran.status,
            ));
        }
        Ok(ran)
    };
    let cargo = in_stage(&partial, || {
        // A cargo project's last step is `cargo metadata`, whose output is read.
        let (run, metadata) = match steps.split_last() {
            Some((last, rest)) if kind == ProjectType::Cargo => (rest, Some(last)),
            _ => (steps.as_slice(), None),
        };
        run_steps(run, StageName::Prepare, &mut |step| {
            context.ui.message(&format!("Running {} …", step.what));
            run_one(step)
        })?;
        let Some(metadata) = metadata else {
            return Ok(None);
        };
        context.ui.message(&format!("Running {} …", metadata.what));
        let output = run_one(metadata)?;
        if output.status != 0 {
            let said = String::from_utf8_lossy(&output.stderr);
            if !said.trim().is_empty() {
                context.ui.message(said.trim_end());
            }
            return Err(Error::new(
                Stage::Prepare,
                format!("cargo metadata failed with exit {}", output.status),
            )
            .with_fix(
                "install the project's toolchain with rustup toolchain install, then run \
                 droidless run --from prepare",
            ));
        }
        let wanted = file
            .and_then(|file| file.cargo.as_ref())
            .and_then(|cargo| cargo.package.as_deref());
        // cargo names paths as it found them from the project's own directory: canonical, or in
        // a container under `/work`.
        let read_in = if containers.is_some() {
            in_root
                .components()
                .filter(|part| matches!(part, Component::Normal(_)))
                .fold(PathBuf::from(WORK), |path, part| path.join(part))
        } else {
            fs::canonicalize(&project)?
        };
        let app = cargo_app(&output.stdout, wanted, &read_in)?;
        let pins = (context.seams.sdk_pins)()?;
        shell_of(
            context,
            file,
            &project,
            &app,
            &pins,
            &partial.path().join(SHELL_DIR),
        )?;
        context.ui.message(&format!(
            "Wrote the Gradle shell of {} ({}) into the prepare stage.",
            app.package,
            quoted(&app.lib, 64)
        ));
        Ok(Some(app))
    })?;
    let record = PrepareRecord {
        stage: stage_record(context, StageName::Prepare, &started, None, None),
        kind: kind.name().to_owned(),
        docker: args.docker,
        min_sdk: cargo.is_some().then(|| cargo_min_sdk(file)),
        cargo,
    };
    partial.finish(&record)?;
    let human = if nothing {
        format!("Nothing to prepare for a {} project.", kind.name())
    } else {
        format!(
            "Prepared the {} project in {}.",
            kind.name(),
            project.display()
        )
    };
    Ok(StageOutcome {
        stage: StageName::Prepare,
        human,
        json,
    })
}

/// `cargo.permissions`, none when it names none.
fn cargo_permissions(file: Option<&ProjectFile>) -> &[String] {
    file.and_then(|file| file.cargo.as_ref())
        .and_then(|cargo| cargo.permissions.as_deref())
        .unwrap_or_default()
}

/// The file that describes the project, as an error names it: the overlay, else `droidless.yml`.
fn shown_file(context: &Context<'_>) -> Result<String> {
    Ok(context.overlay()?.map_or_else(
        || PROJECT_FILE.to_owned(),
        |overlay| overlay.file.display().to_string(),
    ))
}

/// Writes the Gradle shell of the `cargo` project at `project`, whose app is `app`, into `dir`
/// (D11): the package droidless builds, `cargo.label` (else the Cargo package's name), the
/// library, `cargo.minSdk`, `version:` (else the Cargo package's), `cargo.permissions` and
/// `cargo.res`, a directory of the project.
fn shell_of(
    context: &Context<'_>,
    file: Option<&ProjectFile>,
    project: &Path,
    app: &CargoApp,
    sdk: &SdkPins,
    dir: &Path,
) -> Result<()> {
    let package = context.require_app()?.to_owned();
    let cargo = file.and_then(|file| file.cargo.as_ref());
    let res = cargo
        .and_then(|cargo| cargo.res.as_deref())
        .map(|res| joined(project, Path::new(res)));
    let pins = shell_pins()?;
    write_shell(
        dir,
        &Shell {
            package: &package,
            label: cargo
                .and_then(|cargo| cargo.label.as_deref())
                .unwrap_or(&app.package),
            lib: &app.lib,
            min_sdk: cargo_min_sdk(file),
            version_name: file
                .and_then(|file| file.version.as_deref())
                .unwrap_or(&app.version),
            permissions: cargo_permissions(file),
            res: res.as_deref(),
            pins: &pins,
            sdk,
        },
    )
}

/// `droidless prepare`.
///
/// # Errors
///
/// Fails as [`prepare_stage`] does.
pub(crate) fn prepare(context: &mut Context<'_>, args: &PrepareArgs) -> Result<()> {
    prepare_stage(context, args)?.show(context)
}

#[cfg(test)]
#[path = "prepare_test.rs"]
mod tests;
