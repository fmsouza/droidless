//! A pure-Rust project (M8 D11): its `cdylib` package as `cargo metadata` lists it, the Gradle
//! shell droidless writes for it into the prepare stage (one `NativeActivity` naming the library,
//! Gradle and the Android Gradle plugin pinned as `samples/hello-gradle`), and the `cargo ndk`
//! step that builds the library of each ABI into the shell's `jniLibs`.

use std::io::Write as _;
use std::path::{Component, Path, PathBuf, Prefix};

use droidless_core::{Error, Result, SdkPins, ShellPins, Stage, fs};
use droidless_manifest::PROJECT_FILE;
use serde::{Deserialize, Serialize};

use crate::init_script::groovy_string;
use crate::node::relative;
use crate::steps::{Step, Tool};

/// The Gradle wrapper's script and jar, the same files as `samples/hello-gradle`'s
/// (`shell/SOURCES.txt`).
const GRADLEW: &[u8] = include_bytes!("../shell/gradlew");
const WRAPPER_JAR: &[u8] = include_bytes!("../shell/gradle-wrapper.jar");

/// An ABI cargo-ndk builds for (`cargo.abis`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Abi {
    Arm64V8a,
    ArmeabiV7a,
    X86_64,
    X86,
}

impl Abi {
    const ALL: [Self; 4] = [Self::Arm64V8a, Self::ArmeabiV7a, Self::X86_64, Self::X86];

    /// The ABI Android names `name`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|abi| abi.name() == name)
    }

    /// The ABI's name, as Android, `cargo.abis` and cargo-ndk's `-t` write it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Arm64V8a => "arm64-v8a",
            Self::ArmeabiV7a => "armeabi-v7a",
            Self::X86_64 => "x86_64",
            Self::X86 => "x86",
        }
    }

    /// The Rust target that builds for the ABI, which rustup must have installed.
    #[must_use]
    pub fn triple(self) -> &'static str {
        match self {
            Self::Arm64V8a => "aarch64-linux-android",
            Self::ArmeabiV7a => "armv7-linux-androideabi",
            Self::X86_64 => "x86_64-linux-android",
            Self::X86 => "i686-linux-android",
        }
    }
}

/// The ABIs built when `cargo.abis` names none: Play requires 64-bit; 32-bit x86 is optional.
pub const DEFAULT_ABIS: [Abi; 3] = [Abi::Arm64V8a, Abi::ArmeabiV7a, Abi::X86_64];
/// The `minSdk` when `cargo.minSdk` names none.
pub const DEFAULT_MIN_SDK: u32 = 24;

/// The package the shell's activity loads: its name, its `cdylib` target's name (the library
/// Android loads, `lib<lib>.so`), its version, and its `Cargo.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CargoApp {
    pub package: String,
    pub lib: String,
    pub version: String,
    /// Relative to the project, so it holds on the host and at `/work`.
    pub manifest_path: PathBuf,
}

/// What `cargo metadata` prints, as far as droidless reads it.
#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    version: String,
    manifest_path: PathBuf,
    targets: Vec<Target>,
}

#[derive(Deserialize)]
struct Target {
    name: String,
    crate_types: Vec<String>,
}

impl Package {
    /// The package's `cdylib` target, when it has one.
    fn cdylib(&self) -> Option<&Target> {
        self.targets
            .iter()
            .find(|target| target.crate_types.iter().any(|kind| kind == "cdylib"))
    }
}

/// `cargo metadata` of the project at `project`, captured, in `root` (D5, D11): the packages of
/// its workspace, without dependencies or the network. `root` and `project` are both canonical,
/// or both not.
#[must_use]
pub fn metadata_step(root: &Path, project: &Path) -> Step {
    Step {
        what: "cargo metadata".to_owned(),
        tool: Tool {
            program: "cargo".to_owned(),
            args: [
                "metadata",
                "--format-version",
                "1",
                "--no-deps",
                "--offline",
                "--manifest-path",
                "Cargo.toml",
            ]
            .map(str::to_owned)
            .to_vec(),
            dir: relative(root, project),
            env: Vec::new(),
            capture: true,
        },
    }
}

/// `names` joined for a sentence with `word`: `a`, `a and b`, `a, b or c`.
fn listed(names: &[&str], word: &str) -> String {
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} {word} {last}", rest.join(", ")),
        Some((last, _)) => (*last).to_owned(),
        None => String::new(),
    }
}

/// `path` relative to `dir`, when it is inside it. Compared part by part, never as text, and a
/// prefix by its plain form: Windows' canonical `\\?\C:\w` holds cargo's `C:\w\Cargo.toml`.
fn within(path: &Path, dir: &Path) -> Option<PathBuf> {
    let mut parts = path.components();
    for want in dir.components() {
        let same = match (parts.next()?, want) {
            (Component::Prefix(got), Component::Prefix(want)) => {
                plain_prefix(got.kind()) == plain_prefix(want.kind())
            }
            (got, want) => got == want,
        };
        if !same {
            return None;
        }
    }
    Some(parts.as_path().to_path_buf())
}

/// `prefix` without its verbatim form, its drive letter in upper case: the prefix as it is
/// compared.
fn plain_prefix(prefix: Prefix<'_>) -> Prefix<'_> {
    match prefix {
        Prefix::VerbatimDisk(drive) | Prefix::Disk(drive) => {
            Prefix::Disk(drive.to_ascii_uppercase())
        }
        Prefix::VerbatimUNC(server, share) => Prefix::UNC(server, share),
        other => other,
    }
}

/// The package of `metadata` (`cargo metadata`'s output) the app is (D11): `wanted`, the
/// `cargo.package` of `droidless.yml`, else the only package with a `cdylib` target; its
/// library is that target's name. Its `Cargo.toml` is given relative to `project`, the canonical
/// project the metadata was read in, where cargo ndk runs: the workspace's root may be above it.
///
/// # Errors
///
/// Fails in the `prepare` stage when the output is not cargo's metadata, when `wanted` is not a
/// package or has no `cdylib` target, without `wanted` when no package or several have one, and
/// when the package's `Cargo.toml` is outside `project`.
pub fn cargo_app(metadata: &[u8], wanted: Option<&str>, project: &Path) -> Result<CargoApp> {
    let metadata: Metadata = serde_json::from_slice(metadata).map_err(|e| {
        Error::new(
            Stage::Prepare,
            format!("cargo metadata printed no metadata droidless can read: {e}"),
        )
        .with_fix("run cargo metadata --format-version 1 --no-deps in the project, and report this")
    })?;
    let apps: Vec<(&Package, &Target)> = metadata
        .packages
        .iter()
        .filter_map(|package| package.cdylib().map(|target| (package, target)))
        .collect();
    let names: Vec<&str> = apps
        .iter()
        .map(|(package, _)| package.name.as_str())
        .collect();
    let (package, target) = match wanted {
        Some(wanted) => named(&metadata.packages, wanted, &names)?,
        None => match apps.as_slice() {
            [app] => *app,
            [] => {
                return Err(Error::new(
                    Stage::Prepare,
                    "no package of the Cargo project has a cdylib target",
                )
                .with_fix(
                    "add crate-type = [\"cdylib\"] to the app's [lib], or set cargo.package",
                ));
            }
            _ => {
                return Err(Error::new(
                    Stage::Prepare,
                    format!(
                        "the packages {} of the Cargo project each have a cdylib target",
                        listed(&names, "and")
                    ),
                )
                .with_fix("set cargo.package"));
            }
        },
    };
    let manifest_path = within(&package.manifest_path, project).ok_or_else(|| {
        let dir = package
            .manifest_path
            .parent()
            .unwrap_or(&package.manifest_path);
        Error::new(
            Stage::Prepare,
            format!(
                "the package {} is outside the project {}, in {}",
                package.name,
                project.display(),
                dir.display()
            ),
        )
        .with_fix("point dir: at a directory that holds it, or build it from there")
    })?;
    Ok(CargoApp {
        package: package.name.clone(),
        lib: target.name.clone(),
        version: package.version.clone(),
        manifest_path,
    })
}

/// The package `wanted` of `packages` and its `cdylib` target; `apps` names the packages that
/// have one, which the fix offers.
fn named<'m>(
    packages: &'m [Package],
    wanted: &str,
    apps: &[&str],
) -> Result<(&'m Package, &'m Target)> {
    let instead =
        (!apps.is_empty()).then(|| format!("set cargo.package to {}", listed(apps, "or")));
    let Some(package) = packages.iter().find(|package| package.name == wanted) else {
        return Err(Error::new(
            Stage::Prepare,
            format!("cargo.package names {wanted}, which is not a package of the Cargo project"),
        )
        .with_fix(instead.unwrap_or_else(|| {
            "add crate-type = [\"cdylib\"] to the app's [lib], then set cargo.package to its \
             package"
                .to_owned()
        })));
    };
    let Some(target) = package.cdylib() else {
        let add = "add crate-type = [\"cdylib\"] to its [lib]";
        return Err(Error::new(
            Stage::Prepare,
            format!("cargo.package names {wanted}, which has no cdylib target"),
        )
        .with_fix(match instead {
            Some(instead) => format!("{add}, or {instead}"),
            None => add.to_owned(),
        }));
    };
    Ok((package, target))
}

/// What the shell of a `cargo` project says (D11): the app's package, its label, the library its
/// activity loads, its `minSdk` and version name, the permissions it asks for, the resources
/// copied in (a directory, absolute), and the pins it builds with.
#[derive(Debug)]
pub struct Shell<'a> {
    pub package: &'a str,
    pub label: &'a str,
    pub lib: &'a str,
    pub min_sdk: u32,
    pub version_name: &'a str,
    pub permissions: &'a [String],
    pub res: Option<&'a Path>,
    pub pins: &'a ShellPins,
    pub sdk: &'a SdkPins,
}

/// Checks the keys of `cargo:` the shell is written from: `min_sdk` at most the platform of
/// `sdk`, and each permission a name of letters, digits, `_` and `.`. `file` names the
/// `droidless.yml` or the overlay that sets them.
///
/// # Errors
///
/// Fails in the `config` stage when one is not.
pub fn check_shell_keys(
    min_sdk: u32,
    permissions: &[String],
    sdk: &SdkPins,
    file: &str,
) -> Result<()> {
    if min_sdk > sdk.platform {
        return Err(Error::new(
            Stage::Config,
            format!(
                "cargo.minSdk in {file} is {min_sdk}, above the platform {} droidless builds with",
                sdk.platform
            ),
        )
        .with_fix("lower it"));
    }
    for permission in permissions {
        let valid = !permission.is_empty()
            && permission
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'));
        if !valid {
            return Err(Error::new(
                Stage::Config,
                format!("cargo.permissions holds {permission}, which is not a permission name"),
            )
            .with_fix("fix it"));
        }
    }
    Ok(())
}

/// `text` for an XML attribute's value between double quotes.
fn xml_escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// `dir` with each of `parts` joined one at a time.
fn under(dir: &Path, parts: &[&str]) -> PathBuf {
    parts
        .iter()
        .fold(dir.to_path_buf(), |path, part| path.join(part))
}

/// Writes `bytes` to the new file at `path`, its parents made first.
fn create(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dirs(parent)?;
    }
    fs::create_file(path, bytes)
}

/// Writes `bytes` to the new file at `path` with `mode` (the umask may narrow it), synced.
fn create_runnable(path: &Path, bytes: &[u8], mode: u32) -> Result<()> {
    let mut file = fs::create_with_mode(path, mode)?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|e| {
            Error::new(Stage::Prepare, format!("{}: {e}", path.display()))
                .with_fix("check the disk has room and is yours, then try again")
        })
}

const SETTINGS: &str = "// Written by droidless: the Gradle shell of a cargo project, as \
samples/hello-gradle's settings.
pluginManagement {
    repositories {
        google()
        mavenCentral()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
    }
}

include ':app'
";

/// The Gradle files of the shell: the settings, the root build file, the wrapper's properties
/// and the app module's build file.
fn gradle_files(shell: &Shell<'_>) -> [(&'static [&'static str], String); 4] {
    let root = format!(
        "// Written by droidless: the Android Gradle plugin of the shell.
plugins {{
    id 'com.android.application' version {agp} apply false
}}
",
        agp = groovy_string(&shell.pins.agp),
    );
    let properties = format!(
        "distributionBase=GRADLE_USER_HOME
distributionPath=wrapper/dists
distributionSha256Sum={sha256}
distributionUrl=https\\://services.gradle.org/distributions/gradle-{gradle}-bin.zip
networkTimeout=10000
retries=0
retryBackOffMs=500
validateDistributionUrl=true
zipStoreBase=GRADLE_USER_HOME
zipStorePath=wrapper/dists
",
        sha256 = shell.pins.gradle_sha256,
        gradle = shell.pins.gradle,
    );
    let package = groovy_string(shell.package);
    let app = format!(
        "// Written by droidless: the app of a cargo project, whose library cargo ndk builds into
// src/main/jniLibs. It has no signing config: droidless signs the bundle itself.
plugins {{
    id 'com.android.application'
}}

android {{
    namespace = {package}
    compileSdk = {platform}
    ndkVersion = {ndk}
    // No Kotlin sources, so no Kotlin standard library to download.
    enableKotlin = false

    defaultConfig {{
        applicationId = {package}
        minSdk = {min_sdk}
        targetSdk = {platform}
        versionCode = 1
        versionName = {version_name}
    }}

    sourceSets {{
        main {{
            jniLibs.srcDirs = ['src/main/jniLibs']
        }}
    }}
}}
",
        platform = shell.sdk.platform,
        ndk = groovy_string(&shell.sdk.ndk),
        min_sdk = shell.min_sdk,
        version_name = groovy_string(shell.version_name),
    );
    [
        (&["settings.gradle"], SETTINGS.to_owned()),
        (&["build.gradle"], root),
        (
            &["gradle", "wrapper", "gradle-wrapper.properties"],
            properties,
        ),
        (&["app", "build.gradle"], app),
    ]
}

/// The app's manifest: one exported `NativeActivity` that loads `shell.lib`, launched from the
/// home screen, no Java code, each permission, and the launcher icon when `icon`.
fn android_manifest(shell: &Shell<'_>, icon: bool) -> String {
    let permissions: String = shell
        .permissions
        .iter()
        .map(|permission| {
            format!(
                "    <uses-permission android:name=\"{}\" />\n",
                xml_escaped(permission)
            )
        })
        .collect();
    let icon = if icon {
        "\n        android:icon=\"@mipmap/ic_launcher\""
    } else {
        ""
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>
<!-- Written by droidless: the app of a cargo project, its activity Android's NativeActivity. -->
<manifest xmlns:android=\"http://schemas.android.com/apk/res/android\">
{permissions}
    <application
        android:hasCode=\"false\"
        android:label=\"{label}\"{icon}>
        <activity
            android:name=\"android.app.NativeActivity\"
            android:exported=\"true\">
            <meta-data android:name=\"android.app.lib_name\" android:value=\"{lib}\" />
            <intent-filter>
                <action android:name=\"android.intent.action.MAIN\" />
                <category android:name=\"android.intent.category.LAUNCHER\" />
            </intent-filter>
        </activity>
    </application>

</manifest>
",
        label = xml_escaped(shell.label),
        lib = xml_escaped(shell.lib),
    )
}

/// Copies the resources directory `res` into the shell's `app/src/main/res`; whether it holds a
/// launcher icon, `mipmap-*/ic_launcher.png`.
fn copy_res(res: &Path, dir: &Path) -> Result<bool> {
    if !fs::is_dir(res) {
        return Err(Error::new(
            Stage::Config,
            format!(
                "cargo.res names {}, which is not a directory",
                res.display()
            ),
        )
        .with_fix("fix cargo.res"));
    }
    let into = under(dir, &["app", "src", "main", "res"]);
    let mut icon = false;
    for file in fs::walk(res)? {
        let parts: Vec<&str> = file
            .components()
            .filter_map(|part| part.as_os_str().to_str())
            .collect();
        if let [folder, "ic_launcher.png"] = parts.as_slice()
            && folder.starts_with("mipmap-")
        {
            icon = true;
        }
        let to = file
            .components()
            .fold(into.clone(), |path, part| path.join(part));
        if let Some(parent) = to.parent() {
            fs::create_dirs(parent)?;
        }
        fs::copy(&res.join(&file), &to)?;
    }
    Ok(icon)
}

/// Writes the Gradle shell of a `cargo` project into `dir` (D11): the settings, the root build
/// file pinning the Android Gradle plugin, the wrapper (`gradlew` runnable, its jar and its
/// properties pinning Gradle and the SHA-256 of its distribution), the app module's build file
/// (no signing config, version code 1) and its manifest, and `shell.res` copied into the app's
/// resources.
///
/// # Errors
///
/// Fails in the `config` stage as [`check_shell_keys`] does (naming `droidless.yml`), when the
/// version name holds a control character, and when `shell.res` is not a directory or holds a
/// symlink; and when a file cannot be written.
pub fn write_shell(dir: &Path, shell: &Shell<'_>) -> Result<()> {
    check_shell_keys(shell.min_sdk, shell.permissions, shell.sdk, PROJECT_FILE)?;
    // A Groovy string never spans lines; the init script refuses the same.
    if shell.version_name.chars().any(char::is_control) {
        return Err(Error::new(
            Stage::Config,
            "version in droidless.yml holds a control character",
        )
        .with_fix("remove it from version"));
    }
    fs::create_dirs(dir)?;
    let icon = match shell.res {
        Some(res) => copy_res(res, dir)?,
        None => false,
    };
    for (parts, text) in gradle_files(shell) {
        create(&under(dir, parts), text.as_bytes())?;
    }
    create(
        &under(dir, &["app", "src", "main", "AndroidManifest.xml"]),
        android_manifest(shell, icon).as_bytes(),
    )?;
    create(
        &under(dir, &["gradle", "wrapper", "gradle-wrapper.jar"]),
        WRAPPER_JAR,
    )?;
    create_runnable(&dir.join("gradlew"), GRADLEW, 0o755)
}

/// `cargo ndk` building `app`'s library for each of `abis` at API level `min_sdk` into
/// `jni_libs`, in the layout Android expects, in the project at `project` (`dir` relative to
/// `root`, D5); the caller gives it the NDK (`ANDROID_NDK_HOME`).
#[must_use]
pub fn ndk_step(
    app: &CargoApp,
    root: &Path,
    project: &Path,
    abis: &[Abi],
    min_sdk: u32,
    jni_libs: &str,
) -> Step {
    let mut args = vec!["ndk".to_owned()];
    for abi in abis {
        args.push("-t".to_owned());
        args.push(abi.name().to_owned());
    }
    args.extend([
        "-P".to_owned(),
        min_sdk.to_string(),
        "-o".to_owned(),
        jni_libs.to_owned(),
        "build".to_owned(),
        "--release".to_owned(),
        "--locked".to_owned(),
        "--manifest-path".to_owned(),
        app.manifest_path.to_string_lossy().into_owned(),
        "-p".to_owned(),
        app.package.clone(),
    ]);
    Step {
        what: "cargo ndk".to_owned(),
        tool: Tool {
            program: "cargo".to_owned(),
            args,
            dir: relative(root, project),
            env: Vec::new(),
            capture: false,
        },
    }
}

#[cfg(test)]
#[path = "cargo_test.rs"]
mod tests;
