//! `droidless build`: the version code chosen, Gradle run with droidless's init script in the
//! type's Gradle project (on this system, or with `--docker` in droidless's image, M7b D9), and the
//! unsigned bundle it wrote kept in `.droidless/build/build/` (D11–D16). A Tauri project's Gradle
//! is run by `tauri android build`, which reaches the init script through droidless's Gradle home
//! (M8 D10); a Cargo project's library is built by `cargo ndk` into the shell prepare wrote, whose
//! wrapper then runs (M8 D11). Every type but `gradle` in place, and every overlay, builds only
//! after its prepare (M8 D13).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use droidless_artifact::{Attr, BundleInfo, read_bundle};
use droidless_build::{
    BuildContainer, BuildDir, CargoApp, FileRecord, GradleBuild, HostTools, Layout, Partial,
    StageName, build_container_command, build_container_failed, bundle_task, checkout_root,
    find_output, gradle_command, gradle_failed, host_command, init_script, js_project, kit, layout,
    ndk_step, step_failed, tauri_build_step, tauri_cli, verify_built, write_gradle_home,
};
use droidless_core::{Error, IMAGE_JDK_DEFAULT, Os, Result, Stage, fs, rfc3339};
use droidless_manifest::{BuildNumber, ProjectType};
use droidless_sdk::{
    Docker, ImageChoice, Jdk, PACK_VOLUME, Pull, Sdk, check_local_properties, local_properties_sdk,
    project_needs, require_jdk, require_native_build_host, require_pack, require_pack_volume,
    require_sdk,
};
use droidless_sign::upload_key_variables;
use droidless_store::{codes_on_play, next_code};
use serde_json::{Value, json};

use super::next_build::today;
use super::prepare::{PrepareRecord, cargo_abis, cargo_min_sdk};
use super::setup::{jdk_json, jdk_minimum, places, sdk_json};
use super::signing::{DEFAULT_ENTRY, key_variables};
use super::{HeldLock, StageOutcome, in_stage, stage_record};
use crate::cli::{BuildStageArgs, ToolFlags};
use crate::context::Context;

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

/// The SDK and the JDK a build of the Gradle project at `gradle_dir` uses, found as `setup` finds
/// them; the SDK must be the one its `local.properties` names, when it names one (D8, M8 D6).
///
/// # Errors
///
/// Fails in the `sdk` stage without an SDK or a JDK, or when `local.properties` names another
/// SDK; in the `config` stage when `droidless.yml` cannot be read.
pub(super) fn build_tools(
    context: &Context<'_>,
    gradle_dir: &Path,
    tools: &ToolFlags,
) -> Result<(Sdk, Jdk)> {
    let pins = (context.seams.sdk_pins)()?;
    let minimum = jdk_minimum(context, &pins)?;
    let sdk = host_sdk(context, gradle_dir, tools)?;
    let scrub = key_variables(context, None);
    let places = places(context, gradle_dir, &scrub);
    let jdk = require_jdk(
        &places,
        tools.jdk.as_deref(),
        minimum,
        &*context.seams.runner,
    )?;
    Ok((sdk, jdk))
}

/// The SDK the tools of the Gradle project at `gradle_dir` run with on this system, found as
/// `setup` finds it; it must be the one its `local.properties` names, when it names one.
///
/// # Errors
///
/// Fails in the `sdk` stage without an SDK, or when `local.properties` names another SDK.
pub(super) fn host_sdk(context: &Context<'_>, gradle_dir: &Path, tools: &ToolFlags) -> Result<Sdk> {
    let scrub = key_variables(context, None);
    let places = places(context, gradle_dir, &scrub);
    let sdk = require_sdk(&places, tools.sdk.as_deref())?;
    check_local_properties(gradle_dir, &sdk)?;
    Ok(sdk)
}

/// The NDK of `sdk` that `layout`'s project needs, `<sdk>/ndk/<version>` (M8 D10): the version
/// its module names, else the pin; the pin too before its Gradle project exists.
///
/// # Errors
///
/// Fails in the `sdk` stage when `sdk` does not hold it; in the `config` stage when the module
/// cannot be read.
pub(super) fn host_ndk(context: &Context<'_>, sdk: &Sdk, layout: &Layout) -> Result<PathBuf> {
    let pins = (context.seams.sdk_pins)()?;
    let needs = project_needs(&layout.gradle_dir, &layout.module, &pins, layout.requires)?;
    let version = needs.ndk.unwrap_or(pins.ndk);
    let ndk = sdk.path.join("ndk").join(&version);
    if fs::is_dir(&ndk) {
        return Ok(ndk);
    }
    Err(Error::new(
        Stage::Sdk,
        format!("the NDK {version} is not in {}", sdk.path.display()),
    )
    .with_fix("run droidless setup --download"))
}

/// The directory above which a project's JavaScript root is never looked for (M8 D8): the work
/// copy of an overlay, else the git checkout's root, else the project itself.
///
/// # Errors
///
/// Fails when git cannot be run, and when the overlay cannot be read.
fn js_stop(context: &Context<'_>, project: &Path) -> Result<PathBuf> {
    if let Some(work) = context.work_copy()? {
        return Ok(work);
    }
    let runner = Arc::clone(&context.seams.runner);
    Ok(checkout_root(&*runner, project)?.unwrap_or_else(|| project.to_path_buf()))
}

/// Where Gradle runs: on this system with its SDK and JDK (D11), or in a container with the SDK
/// pack (M7b D9).
enum Builder<'r> {
    Host { sdk: Sdk, jdk: Jdk },
    Docker(InDocker<'r>),
}

/// A build in Docker: the image, the pack's packages, and whom the container runs as.
struct InDocker<'r> {
    docker: Docker<'r>,
    image: String,
    /// How the image comes here when it is not: only a dry run leaves it so.
    fetched: Option<Fetch>,
    /// What the SDK pack holds; `None` when a dry run could not read it, the image not being
    /// here.
    packages: Option<Vec<String>>,
    /// Linux's user and group, unless the daemon is rootless (pre-flight 7, 8).
    user: Option<(u32, u32)>,
    /// Whether the image is droidless's own, which the build container never pulls.
    own_image: bool,
}

/// How an image that is not here comes: droidless builds its own, Docker pulls the project's.
#[derive(Debug, Clone, Copy)]
enum Fetch {
    Build,
    Pull,
}

impl Builder<'_> {
    /// `sdk`, `jdk` and `docker` of the build's record: the host's tools, or the image and the
    /// pack with no host SDK or JDK (pre-flight 30).
    fn fields(&self) -> [(&'static str, Value); 3] {
        match self {
            Self::Host { sdk, jdk } => [
                ("sdk", sdk_json(sdk)),
                ("jdk", jdk_json(jdk)),
                ("docker", Value::Null),
            ],
            Self::Docker(docker) => [
                ("sdk", Value::Null),
                ("jdk", Value::Null),
                (
                    "docker",
                    json!({
                        "image": docker.image,
                        "pack": {"volume": PACK_VOLUME, "packages": docker.packages},
                    }),
                ),
            ],
        }
    }

    /// What a dry run would build with, as the end of its sentence.
    fn described(&self) -> String {
        match self {
            Self::Host { sdk, jdk } => format!(
                ", the SDK {} and the JDK {}",
                sdk.path.display(),
                jdk.home.display()
            ),
            Self::Docker(docker) => {
                let built = match docker.fetched {
                    None => "",
                    Some(Fetch::Build) => ", built first,",
                    Some(Fetch::Pull) => ", pulled first,",
                };
                let pack = match &docker.packages {
                    Some(packages) => format!("{PACK_VOLUME} ({})", packages.join(", ")),
                    None => format!("{PACK_VOLUME}, read once the image is here"),
                };
                format!(
                    " in Docker, with the image {}{built} and the SDK pack {pack}",
                    docker.image
                )
            }
        }
    }
}

/// Stops a Docker build whose `local.properties` names an SDK: the container's is the pack, and
/// droidless never changes the file or lays another over it (M7b D9, pre-flight 18).
fn refuse_local_sdk(gradle_dir: &Path) -> Result<()> {
    let Some(named) = local_properties_sdk(gradle_dir)? else {
        return Ok(());
    };
    Err(Error::new(
        Stage::Sdk,
        format!(
            "local.properties names the SDK {}; the container uses the SDK pack",
            named.display()
        ),
    )
    .with_fix(
        "remove sdk.dir from local.properties (Android Studio writes it again when it opens the \
         project)",
    ))
}

/// What a Docker build of `layout` runs with: the image, made when it is not there, and the SDK
/// pack, which must hold what its module needs. The pack is read with the build's own image: a
/// project's `image:` may be pulled for it, as the build container would; droidless's own never
/// is. A dry run builds and pulls nothing, and reads the pack only with an image that is here.
///
/// # Errors
///
/// Fails in the `sdk` stage when `local.properties` names an SDK; in the `config` stage when
/// `droidless.yml`'s `image:` is not an image name or its `jdk:` has no droidless image, or the
/// module has no build file; in the `run` stage when the image cannot be built, there is no pack
/// or it lacks a package.
fn in_docker<'r>(
    context: &mut Context<'_>,
    docker: Docker<'r>,
    layout: &Layout,
    dry: bool,
) -> Result<InDocker<'r>> {
    refuse_local_sdk(&layout.gradle_dir)?;
    let file = context.project_file()?;
    let major = file.and_then(|file| file.jdk).unwrap_or(IMAGE_JDK_DEFAULT);
    let project_image = file.and_then(|file| file.image.clone());
    let project_image = project_image.as_deref();
    let needs = project_needs(
        &layout.gradle_dir,
        &layout.module,
        &(context.seams.sdk_pins)()?,
        layout.requires,
    )?;
    if dry {
        let choice = docker.image_for(project_image, major, kit(layout.kind))?;
        let fetched = match &choice {
            ImageChoice::Own(image) => (!image.present).then_some(Fetch::Build),
            ImageChoice::Project(name) => (!docker.has_image(name)?).then_some(Fetch::Pull),
        };
        let packages = if fetched.is_some() {
            require_pack_volume(&docker)?;
            None
        } else {
            Some(require_pack(&docker, choice.name(), &needs, Pull::Never)?.packages)
        };
        return Ok(InDocker {
            image: choice.name().to_owned(),
            own_image: matches!(choice, ImageChoice::Own(_)),
            docker,
            fetched,
            packages,
            user: None,
        });
    }
    // As `ensure_image`, knowing whose image it is: the project's own is pulled by the pack's read
    // when it is not here, as the build container would pull it; droidless's own is built when
    // it is not here, and never pulled.
    let (image, pull, own_image) = match docker.image_for(project_image, major, kit(layout.kind))? {
        ImageChoice::Project(name) => {
            context.ui.message(&format!(
                "Reading the SDK pack with {name}, which docker pulls first if it is not here …"
            ));
            (name, Pull::Missing, false)
        }
        ImageChoice::Own(own) => {
            if !own.present {
                docker.build_image(&own, &context.ui)?;
            }
            (own.tag, Pull::Never, true)
        }
    };
    let pack = require_pack(&docker, &image, &needs, pull)?;
    let user = if context.seams.platform.os == Os::Linux && !docker.rootless()? {
        Some((context.seams.user_id, context.seams.group_id))
    } else {
        None
    };
    Ok(InDocker {
        docker,
        image,
        fetched: None,
        packages: Some(pack.packages),
        user,
        own_image,
    })
}

/// What `run --dry-run --docker` says of the build stage: Docker found, the image here or to be
/// made, and the SDK pack holding what the module needs; no host SDK or JDK (pre-flight 15). It
/// builds and pulls nothing, and reads the pack only with an image that is here.
///
/// # Errors
///
/// Fails as [`build_stage`]'s Docker dry run does.
pub(super) fn planned_in_docker(context: &mut Context<'_>) -> Result<(String, Value)> {
    let runner = Arc::clone(&context.seams.runner);
    let docker = Docker::require(&*runner, context.seams.platform)?;
    context.require_amd64(&docker, Pull::Never)?;
    let buildable = buildable(context, true)?;
    refuse_docker_layout(&buildable.layout, &buildable.project)?;
    let builder = Builder::Docker(in_docker(context, docker, &buildable.layout, true)?);
    let fields: serde_json::Map<String, Value> = builder
        .fields()
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect();
    Ok((
        format!("Would build{}.", builder.described()),
        Value::Object(fields),
    ))
}

/// What a `--docker` command lets Docker pull: nothing under `--dry-run`.
pub(super) fn pull_unless(dry_run: bool) -> Pull {
    if dry_run { Pull::Never } else { Pull::Missing }
}

/// Refuses to build an overlay whose project is not in its work copy yet: `prepare` makes it.
///
/// # Errors
///
/// Fails in the `build` stage when `--config` names an overlay and its project does not exist.
fn require_work_copy(context: &Context<'_>) -> Result<()> {
    let Some(file) = context.overlay()?.map(|overlay| overlay.file.clone()) else {
        return Ok(());
    };
    let project = context.project_dir()?;
    if fs::is_dir(&project) {
        return Ok(());
    }
    Err(Error::new(
        Stage::Build,
        format!(
            "{} does not exist yet; droidless prepare makes the work copy",
            project.display()
        ),
    )
    .with_fix(format!("run droidless prepare --config {}", file.display())))
}

/// Refuses to build a project of another type than `gradle`, or any overlay, without a finished
/// prepare of its type (M8 D13): its Gradle project, or what Gradle reads, is prepare's work. A
/// `cargo` project's prepare must have recorded its app, which is returned.
///
/// # Errors
///
/// Fails in the `build` stage without such a prepare; in the `prepare` stage when prepare's
/// record cannot be read; in the `config` stage when the overlay cannot be read.
fn require_prepared(
    context: &Context<'_>,
    layout: &Layout,
    project: &Path,
) -> Result<Option<CargoApp>> {
    if layout.kind == ProjectType::Gradle && context.overlay()?.is_none() {
        return Ok(None);
    }
    let record: Option<PrepareRecord> = BuildDir::new(project).record(StageName::Prepare)?;
    if let Some(record) = record.filter(|record| record.kind == layout.kind.name()) {
        if layout.kind != ProjectType::Cargo {
            return Ok(None);
        }
        if let Some(app) = record.cargo {
            return Ok(Some(app));
        }
    }
    Err(Error::new(
        Stage::Build,
        format!(
            "droidless prepare has not finished for this {} project",
            layout.kind.name()
        ),
    )
    .with_fix("run droidless run --from prepare"))
}

/// Refuses a Docker build of a Gradle project that is not the project itself: the build container
/// binds the project and runs its wrapper there, and the types' tools run in containers from
/// milestone 8's last step.
///
/// # Errors
///
/// Fails in the `build` stage for a type other than `gradle`, and for a `gradle.dir` that is not
/// the project.
fn refuse_docker_layout(layout: &Layout, project: &Path) -> Result<()> {
    let what = if layout.kind != ProjectType::Gradle {
        format!("a {} project", layout.kind.name())
    } else if layout.gradle_dir != project {
        "a project whose gradle.dir is set".to_owned()
    } else {
        return Ok(());
    };
    Err(Error::new(
        Stage::Build,
        format!("droidless builds {what} in Docker from milestone 8's last step"),
    )
    .with_fix("leave out --docker"))
}

/// A project that may be built: absolute, with its layout, and the work copy's lock of an overlay
/// held until it is dropped.
pub(super) struct Buildable {
    pub(super) project: PathBuf,
    pub(super) layout: Layout,
    /// A `cargo` project's app, as its prepare recorded it.
    pub(super) cargo: Option<CargoApp>,
    /// Held while the build runs; none for a dry run or a project in place.
    _lock: Option<HeldLock>,
}

/// The project once it may be built: an overlay's work copy exists and, unless `dry_run`, is
/// locked (D3), and the prepare its type needs has finished (M8 D13).
///
/// # Errors
///
/// Fails as [`require_work_copy`] and [`require_prepared`] do; in the `prepare` stage while
/// another droidless holds the work copy; in the `config` stage when `droidless.yml` or the
/// overlay cannot be read or `gradle.dir` is not inside the project.
pub(super) fn buildable(context: &Context<'_>, dry_run: bool) -> Result<Buildable> {
    require_work_copy(context)?;
    let lock = match context.work_copy()? {
        Some(work) if !dry_run => Some(HeldLock::take(&work)?),
        _ => None,
    };
    // Absolute, so the wrapper and the init script are found whatever the current directory.
    let project = fs::canonicalize(&context.project_dir()?)?;
    let layout = layout(context.project_file()?, &project)?;
    let cargo = require_prepared(context, &layout, &project)?;
    Ok(Buildable {
        project,
        layout,
        cargo,
        _lock: lock,
    })
}

/// The build stage, on this system or, with `--docker`, in a container (M7b D9).
///
/// # Errors
///
/// Fails in the `sdk` stage on a system droidless does not build on (D11), without an SDK or a
/// JDK, or when `local.properties` names another SDK (D8), or with `--docker` when it names one;
/// in the `run` stage with `--docker` on Windows, without Docker, without an SDK pack holding what
/// the module needs, or when the container cannot run; in the `config` stage for a module or
/// variant Gradle cannot take; as Play's read does for `next` and `dated`; in the `prepare` stage
/// while another droidless holds an overlay's work copy; and in the `build` stage when an
/// overlay's work copy or a type's prepare is missing (M8 D13), with `--docker` for a type other
/// than `gradle`, when the Gradle project has no wrapper, Gradle fails, or the bundle it wrote is
/// not the one droidless asked for (D13).
pub(crate) fn build_stage(
    context: &mut Context<'_>,
    args: &BuildStageArgs,
) -> Result<StageOutcome> {
    let runner = Arc::clone(&context.seams.runner);
    // Docker comes first: its containers run amd64 on any Linux or macOS host (D12), so M7a's
    // refusal of a host it cannot build on does not apply.
    let docker = if args.docker {
        let docker = Docker::require(&*runner, context.seams.platform)?;
        context.require_amd64(&docker, pull_unless(args.dry.dry_run))?;
        Some(docker)
    } else {
        require_native_build_host(context.seams.platform)?;
        None
    };
    let buildable = buildable(context, args.dry.dry_run)?;
    let (project, layout) = (&buildable.project, &buildable.layout);
    let (module, variant) = (&layout.module, &layout.variant);
    let file = context.project_file()?;
    let wanted_name = file.and_then(|file| file.version.clone());
    let key = file
        .and_then(|file| file.signing.as_ref())
        .and_then(|signing| signing.upload_key.clone())
        .unwrap_or_else(|| DEFAULT_ENTRY.to_owned());
    // `env:` of droidless.yml, which a Tauri build's CLI gets (M8 D2).
    let env: Vec<(String, String)> = file
        .and_then(|file| file.env.clone())
        .map(|env| env.into_iter().collect())
        .unwrap_or_default();
    // What cargo ndk builds of a cargo project (M8 D11).
    let (abis, min_sdk) = (cargo_abis(file), cargo_min_sdk(file));
    let task = bundle_task(module, variant)?;
    let builder = match docker {
        Some(docker) => {
            refuse_docker_layout(layout, project)?;
            Builder::Docker(in_docker(context, docker, layout, args.dry.dry_run)?)
        }
        None => {
            let (sdk, jdk) = build_tools(context, &layout.gradle_dir, &args.tools)?;
            Builder::Host { sdk, jdk }
        }
    };
    // Tauri and cargo-ndk build the Rust library for each target with the NDK (M8 D10, D11).
    let ndk = match &builder {
        Builder::Host { sdk, .. }
            if matches!(layout.kind, ProjectType::Tauri | ProjectType::Cargo) =>
        {
            Some(host_ndk(context, sdk, layout)?)
        }
        _ => None,
    };
    let code = version_code(context, args.version_code)?;
    // build.json; the result adds the package, the kept bundle and whether it was a dry run.
    let record = |name: Option<&str>| -> Value {
        let mut value = json!({
            "versionCode": code,
            "versionName": name,
            "module": module,
            "variant": variant,
            "task": task,
        });
        if let Value::Object(fields) = &mut value {
            for (key, field) in builder.fields() {
                fields.insert(key.to_owned(), field);
            }
        }
        value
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
            "Would run {task} with version code {code}{}.",
            builder.described()
        );
        let package = context.require_app().ok();
        let json = document(package, wanted_name.as_deref(), None);
        return Ok(StageOutcome {
            stage: StageName::Build,
            human,
            json,
        });
    }

    // Tauri's CLI runs Gradle itself (M8 D10): the CLI prepare chose, with the NDK.
    let tauri = match ndk.clone() {
        Some(ndk) if layout.kind == ProjectType::Tauri => {
            let stop = js_stop(context, project)?;
            let js = js_project(project, &stop)?;
            let cli = tauri_cli(&*runner, js.as_ref(), false, project)?;
            Some((cli, ndk))
        }
        _ => None,
    };
    // cargo ndk builds the library prepare recorded into the shell's jniLibs (M8 D11).
    let jni_libs = layout
        .gradle_dir
        .join("app")
        .join("src")
        .join("main")
        .join("jniLibs");
    let cargo = match (&buildable.cargo, ndk) {
        (Some(app), Some(ndk)) => Some((
            ndk_step(
                app,
                project,
                project,
                &abis,
                min_sdk,
                &jni_libs.to_string_lossy(),
            ),
            ndk,
        )),
        _ => None,
    };
    let started = rfc3339(context.seams.clock.now());
    let partial = BuildDir::new(project).begin(StageName::Build)?;
    let (info, output) = in_stage(&partial, || {
        let script = partial.path().join(INIT_SCRIPT);
        let text = init_script(module, code, wanted_name.as_deref())?;
        fs::create_file(&script, text.as_bytes())?;
        let running = format!("Running {task} with version code {code}");
        match &builder {
            Builder::Host { sdk, jdk } if let Some((cli, ndk)) = &tauri => {
                let home = write_gradle_home(&context.dirs.cache)?;
                let step =
                    tauri_build_step(cli, &script.to_string_lossy(), &home.to_string_lossy());
                let command = host_command(
                    project,
                    &step.tool,
                    &HostTools {
                        sdk: Some(sdk),
                        jdk: Some(jdk),
                        ndk: Some(ndk.clone()),
                        env: &env,
                        scrub: upload_key_variables(&key),
                    },
                );
                context
                    .ui
                    .message(&format!("Running {} with version code {code} …", step.what));
                let ran = runner.run(&command)?;
                if ran.status != 0 {
                    return Err(step_failed(StageName::Build, &step.what, ran.status));
                }
            }
            Builder::Host { sdk, jdk } => {
                if let Some((step, ndk)) = &cargo {
                    // Only this build's ABIs reach the bundle.
                    fs::remove_tree(&jni_libs)?;
                    let command = host_command(
                        project,
                        &step.tool,
                        &HostTools {
                            sdk: Some(sdk),
                            jdk: Some(jdk),
                            ndk: Some(ndk.clone()),
                            env: &env,
                            scrub: upload_key_variables(&key),
                        },
                    );
                    context.ui.message(&format!("Running {} …", step.what));
                    let ran = runner.run(&command)?;
                    if ran.status != 0 {
                        return Err(step_failed(StageName::Build, &step.what, ran.status));
                    }
                }
                let command = gradle_command(&GradleBuild {
                    project: &layout.gradle_dir,
                    module,
                    variant,
                    sdk,
                    jdk,
                    init_script: &script,
                    scrub: upload_key_variables(&key),
                })?;
                context.ui.message(&format!("{running} …"));
                // A wrapper that cannot be started (one unpacked from a ZIP loses its execute
                // bit) is a build failure, not droidless's own.
                let ran = runner.run(&command).map_err(|e| {
                    if e.stage() == Stage::Run {
                        Error::new(Stage::Build, e.cause().to_owned()).with_fix(
                            "check that gradlew can run (chmod +x gradlew), then run droidless \
                             run --from build",
                        )
                    } else {
                        e
                    }
                })?;
                if ran.status != 0 {
                    return Err(gradle_failed(ran.status));
                }
            }
            Builder::Docker(docker) => {
                let command = build_container_command(
                    &docker.docker,
                    &BuildContainer {
                        image: &docker.image,
                        project,
                        module,
                        variant,
                        init_script: &script,
                        user: docker.user,
                        own_image: docker.own_image,
                    },
                )?;
                context
                    .ui
                    .message(&format!("{running} in {} …", docker.image));
                let ran = runner.run(&command)?;
                if ran.status != 0 {
                    return Err(build_container_failed(
                        &docker.docker,
                        &docker.image,
                        ran.status,
                        context.seams.platform,
                    ));
                }
            }
        }
        let built = find_output(&layout.gradle_dir, module, variant)?;
        let info = read_bundle(&built)?;
        verify_built(&info, module, code, wanted_name.as_deref())?;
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
