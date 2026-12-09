//! The Gradle command (D14) and the checks on the bundle it wrote (D13).

use std::path::{Path, PathBuf};

use droidless_artifact::{Attr, BundleInfo};
use droidless_core::{Command, EnvPolicy, Error, Result, Stage, Streams, fs};
use droidless_sdk::{Jdk, Sdk};

/// What a Gradle build runs with.
#[derive(Debug)]
pub struct GradleBuild<'a> {
    pub project: &'a Path,
    pub module: &'a str,
    pub variant: &'a str,
    pub sdk: &'a Sdk,
    pub jdk: &'a Jdk,
    /// The init script, written before the build.
    pub init_script: &'a Path,
    /// The project's `signing.uploadKey` name and `<name>_PASSWORD`, kept from Gradle.
    pub scrub: Vec<String>,
    /// `env:` of `droidless.yml` (M8 D2): plain variables, given first so the ones droidless sets
    /// below (which `env:` refuses by name) win.
    pub env: &'a [(String, String)],
}

fn bad_module(module: &str) -> Error {
    Error::new(
        Stage::Config,
        format!("gradle.module {module:?} is not a Gradle module path"),
    )
    .with_fix("name it as app or :feature:app, using letters, digits, _, . and - only")
}

/// The segments of a module path: `:a:b`, or `a:b`, is `["a", "b"]`.
pub(crate) fn module_segments(module: &str) -> Result<Vec<&str>> {
    let rest = module.strip_prefix(':').unwrap_or(module);
    let segments: Vec<&str> = rest.split(':').collect();
    let valid = |segment: &&str| {
        !segment.is_empty()
            && *segment != "."
            && *segment != ".."
            && segment
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
    };
    if segments.iter().all(valid) {
        Ok(segments)
    } else {
        Err(bad_module(module))
    }
}

/// The module's Gradle path with its leading colon: `:a:b`.
pub(crate) fn module_path(module: &str) -> Result<String> {
    Ok(format!(":{}", module_segments(module)?.join(":")))
}

/// The task that builds the bundle: `:app:bundleRelease`.
///
/// # Errors
///
/// Fails in the `config` stage when the module or the variant is not a name Gradle takes.
pub fn bundle_task(module: &str, variant: &str) -> Result<String> {
    let path = module_path(module)?;
    let mut chars = variant.chars();
    let valid = !variant.is_empty()
        && variant
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_');
    let Some(first) = chars.next().filter(|_| valid) else {
        return Err(Error::new(
            Stage::Config,
            format!("gradle.variant {variant:?} is not a Gradle variant name"),
        )
        .with_fix("name it as release or freeRelease, using letters, digits and _ only"));
    };
    Ok(format!(
        "{path}:bundle{}{}",
        first.to_ascii_uppercase(),
        chars.as_str()
    ))
}

/// The Gradle command: the project's wrapper, never a `gradle` on `PATH`, run in the project.
///
/// # Errors
///
/// Fails in the `build` stage when the project has no wrapper, and in the `config` stage when the
/// module or the variant is not a name Gradle takes.
pub fn gradle_command(build: &GradleBuild<'_>) -> Result<Command> {
    let task = bundle_task(build.module, build.variant)?;
    if !build.init_script.is_absolute() {
        return Err(Error::new(
            Stage::Run,
            format!(
                "the init script path {} is not absolute",
                build.init_script.display()
            ),
        )
        .with_fix("report this"));
    }
    let project = fs::canonicalize(build.project)?;
    let wrapper = project.join(if cfg!(windows) {
        "gradlew.bat"
    } else {
        "gradlew"
    });
    if !fs::exists(&wrapper) {
        return Err(Error::new(
            Stage::Build,
            format!("{} has no Gradle wrapper (gradlew)", project.display()),
        )
        .with_fix("add one with gradle wrapper"));
    }
    let sdk = build.sdk.path.to_string_lossy().into_owned();
    let mut command = Command::new(wrapper.to_string_lossy().into_owned());
    for (name, value) in build.env {
        command = command.env(name.clone(), value.clone());
    }
    let mut command = command
        .arg("--init-script")
        .arg(build.init_script.to_string_lossy().into_owned())
        .arg("--console=plain")
        .arg("-Pandroid.builder.sdkDownload=false")
        .arg(task)
        .env_policy(EnvPolicy::Tool)
        .env("ANDROID_HOME", sdk.clone())
        .env("ANDROID_SDK_ROOT", sdk)
        .env("JAVA_HOME", build.jdk.home.to_string_lossy().into_owned())
        .streams(Streams::Stderr)
        .scrub(build.scrub.iter().cloned());
    command.cwd = Some(project);
    Ok(command)
}

/// The error for a Gradle that exited with `status`.
#[must_use]
pub fn gradle_failed(status: i32) -> Error {
    Error::new(Stage::Build, format!("gradle failed with exit {status}"))
        .with_fix("read its output above, fix the build, then run droidless run --from build")
}

/// Gradle's output directory of `kind` for the variant: `<module>/build/outputs/<kind>/<variant>/`.
fn output_dir(project: &Path, module: &str, kind: &str, variant: &str) -> Result<PathBuf> {
    let mut dir = project.to_path_buf();
    for segment in module_segments(module)? {
        dir = dir.join(segment);
    }
    for part in ["build", "outputs", kind, variant] {
        dir = dir.join(part);
    }
    Ok(dir)
}

fn bundle_dir(project: &Path, module: &str, variant: &str) -> Result<PathBuf> {
    output_dir(project, module, "bundle", variant)
}

/// The name of R8's mapping, in `<module>/build/outputs/mapping/<variant>/`.
pub const MAPPING_FILE: &str = "mapping.txt";
/// The name of the native debug symbols, in `<module>/build/outputs/native-debug-symbols/<variant>/`.
pub const NATIVE_SYMBOLS_FILE: &str = "native-debug-symbols.zip";

/// The files Gradle writes beside the bundle that Play can use to read a crash: R8's mapping and,
/// with `ndk.debugSymbolLevel`, the native debug symbols.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DebugFiles {
    pub mapping: Option<PathBuf>,
    pub native_symbols: Option<PathBuf>,
}

fn debug_paths(project: &Path, module: &str, variant: &str) -> Result<[PathBuf; 2]> {
    Ok([
        output_dir(project, module, "mapping", variant)?.join(MAPPING_FILE),
        output_dir(project, module, "native-debug-symbols", variant)?.join(NATIVE_SYMBOLS_FILE),
    ])
}

/// Removes the mapping and the native debug symbols an earlier build left for the variant, so what
/// `find_debug_files` finds after the run is what that run wrote. A symlink is unlinked, not its
/// target.
///
/// # Errors
///
/// Fails in the `config` stage when the module is not a module path, and when a file cannot be
/// removed.
pub fn clear_debug_files(project: &Path, module: &str, variant: &str) -> Result<()> {
    for path in debug_paths(project, module, variant)? {
        fs::remove(&path)?;
    }
    Ok(())
}

/// The mapping and the native debug symbols the Gradle run wrote, either of which a build may not
/// make (a build without R8 writes no mapping; symbols need `ndk.debugSymbolLevel`).
///
/// # Errors
///
/// Fails in the `config` stage when the module is not a module path.
pub fn find_debug_files(project: &Path, module: &str, variant: &str) -> Result<DebugFiles> {
    let [mapping, native_symbols] = debug_paths(project, module, variant)?;
    Ok(DebugFiles {
        mapping: fs::exists(&mapping).then_some(mapping),
        native_symbols: fs::exists(&native_symbols).then_some(native_symbols),
    })
}

/// Removes the `.aab` files in Gradle's output directory for the variant, so the only bundle
/// there after the run is the one that run wrote (a prepare step or an earlier build may have
/// left others). Nothing is followed: a symlinked directory is refused, and a symlinked file is
/// unlinked, not its target.
///
/// # Errors
///
/// Fails in the `build` stage when the directory is a symlink, and in the `config` stage when the
/// module is not a module path.
pub fn clear_bundles(project: &Path, module: &str, variant: &str) -> Result<()> {
    let dir = bundle_dir(project, module, variant)?;
    if fs::is_symlink(&dir) {
        return Err(
            Error::new(Stage::Build, format!("{} is a symlink", dir.display())).with_fix(
                "replace it with a directory, or remove it, then run droidless run --from build",
            ),
        );
    }
    for path in fs::list(&dir)? {
        if path.extension().is_some_and(|ext| ext == "aab") {
            fs::remove(&path)?;
        }
    }
    Ok(())
}

/// The one bundle under `<module>/build/outputs/bundle/<variant>/`, once `clear_bundles` has
/// emptied it of bundles from before the Gradle run.
///
/// # Errors
///
/// Fails in the `build` stage when the directory holds none or several `.aab` files, and in the
/// `config` stage when the module is not a module path.
pub fn find_output(project: &Path, module: &str, variant: &str) -> Result<PathBuf> {
    let dir = bundle_dir(project, module, variant)?;
    let mut bundles: Vec<PathBuf> = fs::list(&dir)?
        .into_iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "aab"))
        .collect();
    if bundles.len() == 1
        && let Some(bundle) = bundles.pop()
    {
        return Ok(bundle);
    }
    Err(Error::new(
        Stage::Build,
        format!(
            "gradle wrote {} bundles in {}",
            bundles.len(),
            dir.display()
        ),
    )
    .with_fix(format!(
        "check gradle.module and gradle.variant in droidless.yml, or remove {} and build again",
        dir.display()
    )))
}

fn shown<T: ToString>(attr: &Attr<T>) -> String {
    match attr {
        Attr::Absent => "none".to_owned(),
        Attr::Value(value) => value.to_string(),
        Attr::Unresolved(reference) => reference.clone(),
    }
}

fn not_taken(module: &str, what: &str, got: &str, want: &str) -> Error {
    Error::new(
        Stage::Build,
        format!(
            "the bundle Gradle wrote has version {what} {got}, not {want}; droidless's init script did not take effect"
        ),
    )
    .with_fix(format!(
        "check that {module} applies com.android.application, and report this"
    ))
}

/// Checks that Gradle made the bundle droidless asked for: the version code, the version name when
/// one was set, and no signature.
///
/// # Errors
///
/// Fails in the `build` stage when any of the three is not so.
pub fn verify_built(
    info: &BundleInfo,
    module: &str,
    version_code: u32,
    version_name: Option<&str>,
) -> Result<()> {
    let manifest = &info.manifest;
    if !matches!(&manifest.version_code, Attr::Value(code) if *code == version_code) {
        return Err(not_taken(
            module,
            "code",
            &shown(&manifest.version_code),
            &version_code.to_string(),
        ));
    }
    if let Some(name) = version_name
        && !matches!(&manifest.version_name, Attr::Value(got) if got == name)
    {
        return Err(not_taken(
            module,
            "name",
            &shown(&manifest.version_name),
            name,
        ));
    }
    if info.signer.is_some() {
        return Err(Error::new(
            Stage::Build,
            "the bundle Gradle wrote is signed although droidless switched signing off",
        )
        .with_fix(
            "remove android.injected.signing.* from gradle.properties or the build's own signing step",
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "gradle_test.rs"]
mod tests;
