use std::path::{Path, PathBuf};

use droidless_core::{SdkPins, ShellPins, sdk_pins, shell_pins};
use droidless_testkit::sha256_hex;
use serde_json::json;

use super::*;

/// The test app's package, which every sample builds.
const PACKAGE: &str = "io.github.fmsouza.droidless.sample";

/// The root of the workspace the metadata of these tests describes: a rooted path on every
/// system, never read.
fn root() -> PathBuf {
    Path::new(std::path::MAIN_SEPARATOR_STR).join("w")
}

/// `cargo metadata` of a workspace at [`root`] holding `packages`: each its name, its library
/// target's name and that target's crate types, in `<root>/<name>`.
fn metadata(packages: &[(&str, &str, &[&str])]) -> Vec<u8> {
    let packages: Vec<serde_json::Value> = packages
        .iter()
        .map(|(name, lib, types)| {
            json!({
                "name": name,
                "version": "0.1.0",
                "manifest_path": root().join(name).join("Cargo.toml"),
                "targets": [
                    {"name": lib, "kind": types, "crate_types": types},
                    {"name": "build-script-build", "kind": ["custom-build"], "crate_types": ["bin"]},
                ],
            })
        })
        .collect();
    serde_json::to_vec(&json!({
        "packages": packages,
        "workspace_members": [],
        "workspace_root": root(),
        "target_directory": root().join("target"),
        "version": 1,
    }))
    .unwrap()
}

/// The pins every shell of these tests is written with.
fn pins() -> (ShellPins, SdkPins) {
    (shell_pins().unwrap(), sdk_pins().unwrap())
}

/// The shell of the sample: the test app, its library `hello_cargo`, version 0.1.0.
fn shell<'a>(pins: &'a (ShellPins, SdkPins), permissions: &'a [String]) -> Shell<'a> {
    Shell {
        package: PACKAGE,
        label: "Hello droidless",
        lib: "hello_cargo",
        min_sdk: DEFAULT_MIN_SDK,
        version_name: "0.1.0",
        permissions,
        res: None,
        pins: &pins.0,
        sdk: &pins.1,
    }
}

fn read(dir: &Path, parts: &[&str]) -> String {
    let path = parts
        .iter()
        .fold(dir.to_path_buf(), |path, part| path.join(part));
    std::fs::read_to_string(path).unwrap()
}

fn manifest(dir: &Path) -> String {
    read(dir, &["app", "src", "main", "AndroidManifest.xml"])
}

/// `samples/hello-gradle`, whose wrapper the shell's must be.
fn hello_gradle() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("samples")
        .join("hello-gradle")
}

#[test]
fn cargo_app_picks_the_only_cdylib_package_when_none_is_named() {
    // Arrange
    let metadata = metadata(&[
        ("helper", "helper", &["lib"]),
        ("hello-cargo", "hello_cargo", &["cdylib"]),
    ]);
    // Act
    let app = cargo_app(&metadata, None, &root()).unwrap();
    // Assert
    assert_eq!(
        app,
        CargoApp {
            package: "hello-cargo".to_owned(),
            lib: "hello_cargo".to_owned(),
            version: "0.1.0".to_owned(),
            manifest_path: Path::new("hello-cargo").join("Cargo.toml"),
        }
    );
}

#[test]
fn cargo_app_is_exit_19_naming_cargo_package_when_two_packages_have_a_cdylib() {
    // Arrange
    let metadata = metadata(&[
        ("one", "one", &["cdylib"]),
        ("two", "two", &["rlib", "cdylib"]),
    ]);
    // Act
    let error = cargo_app(&metadata, None, &root()).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        "[prepare] the packages one and two of the Cargo project each have a cdylib target — \
         set cargo.package"
    );
}

#[test]
fn cargo_app_takes_the_named_package_when_cargo_package_is_set() {
    // Arrange
    let metadata = metadata(&[("one", "one", &["cdylib"]), ("two", "two", &["cdylib"])]);
    // Act
    let app = cargo_app(&metadata, Some("two"), &root()).unwrap();
    // Assert
    assert_eq!(app.package, "two");
}

#[test]
fn cargo_app_is_exit_19_when_no_package_has_a_cdylib() {
    // Arrange
    let metadata = metadata(&[("helper", "helper", &["lib"])]);
    // Act
    let error = cargo_app(&metadata, None, &root()).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        "[prepare] no package of the Cargo project has a cdylib target — add crate-type = \
         [\"cdylib\"] to the app's [lib], or set cargo.package"
    );
}

#[test]
fn cargo_app_is_exit_19_when_the_named_package_has_no_cdylib() {
    // Arrange
    let metadata = metadata(&[("helper", "helper", &["lib"]), ("app", "app", &["cdylib"])]);
    // Act
    let error = cargo_app(&metadata, Some("helper"), &root()).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        "[prepare] cargo.package names helper, which has no cdylib target — add crate-type = \
         [\"cdylib\"] to its [lib], or set cargo.package to app"
    );
}

#[test]
fn cargo_app_is_exit_19_when_the_named_package_is_not_in_the_project() {
    // Arrange
    let metadata = metadata(&[("app", "app", &["cdylib"])]);
    // Act
    let error = cargo_app(&metadata, Some("other"), &root()).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        "[prepare] cargo.package names other, which is not a package of the Cargo project — set \
         cargo.package to app"
    );
}

#[test]
fn cargo_app_takes_the_manifest_from_the_project_when_the_workspace_root_is_above_it() {
    // Arrange
    let metadata = metadata(&[
        ("helper", "helper", &["lib"]),
        ("game", "game", &["cdylib"]),
    ]);
    let project = root().join("game");
    // Act
    let app = cargo_app(&metadata, None, &project).unwrap();
    // Assert
    assert_eq!(app.manifest_path, PathBuf::from("Cargo.toml"));
}

#[test]
fn cargo_app_is_exit_19_naming_dir_when_the_package_is_outside_the_project() {
    // Arrange
    let metadata = metadata(&[("game", "game", &["cdylib"])]);
    let project = root().join("tools");
    // Act
    let error = cargo_app(&metadata, None, &project).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        format!(
            "[prepare] the package game is outside the project {}, in {} — point dir: at a \
             directory that holds it, or build it from there",
            project.display(),
            root().join("game").display()
        )
    );
}

/// `cargo metadata` holding one `cdylib` package, `game`, whose `Cargo.toml` is `manifest`.
#[cfg(windows)]
fn game_at(manifest: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "packages": [{
            "name": "game",
            "version": "0.1.0",
            "manifest_path": manifest,
            "targets": [{"name": "game", "kind": ["cdylib"], "crate_types": ["cdylib"]}],
        }],
        "workspace_root": r"C:\w",
    }))
    .unwrap()
}

#[cfg(windows)]
#[test]
fn cargo_app_takes_a_plain_disk_manifest_when_the_project_is_verbatim() {
    // Arrange
    let metadata = game_at(r"c:\w\game\Cargo.toml");
    let project = PathBuf::from(r"\\?\C:\w");
    // Act
    let app = cargo_app(&metadata, None, &project).unwrap();
    // Assert
    assert_eq!(app.manifest_path, Path::new("game").join("Cargo.toml"));
}

#[cfg(windows)]
#[test]
fn cargo_app_takes_a_plain_unc_manifest_when_the_project_is_verbatim() {
    // Arrange
    let metadata = game_at(r"\\server\share\game\Cargo.toml");
    let project = PathBuf::from(r"\\?\UNC\server\share\game");
    // Act
    let app = cargo_app(&metadata, None, &project).unwrap();
    // Assert
    assert_eq!(app.manifest_path, PathBuf::from("Cargo.toml"));
}

#[cfg(windows)]
#[test]
fn cargo_app_is_exit_19_when_the_manifest_is_on_another_drive() {
    // Arrange
    let metadata = game_at(r"D:\w\Cargo.toml");
    let project = PathBuf::from(r"C:\w");
    // Act
    let error = cargo_app(&metadata, None, &project).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 19);
    assert!(
        error
            .cause()
            .starts_with("the package game is outside the project"),
        "{error}"
    );
}

#[cfg(windows)]
#[test]
fn cargo_app_is_exit_19_when_the_manifest_is_on_a_share() {
    // Arrange
    let metadata = game_at(r"\\server\share\w\Cargo.toml");
    let project = PathBuf::from(r"C:\w");
    // Act
    let error = cargo_app(&metadata, None, &project).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 19);
    assert!(
        error
            .cause()
            .starts_with("the package game is outside the project"),
        "{error}"
    );
}

#[cfg(windows)]
#[test]
fn cargo_app_accepts_a_verbatim_drive_when_its_letter_case_differs() {
    // Arrange
    let metadata = game_at(r"C:\w\app\Cargo.toml");
    let project = PathBuf::from(r"\\?\c:\w");
    // Act
    let app = cargo_app(&metadata, None, &project).unwrap();
    // Assert
    assert_eq!(app.manifest_path, Path::new("app").join("Cargo.toml"));
}

#[test]
fn plain_prefix_drops_verbatim_and_uppercases_the_drive_when_the_prefix_is_a_disk_or_unc() {
    // Arrange
    let (server, share) = (
        std::ffi::OsStr::new("server"),
        std::ffi::OsStr::new("share"),
    );
    // Act
    let plain = [
        plain_prefix(Prefix::VerbatimDisk(b'c')),
        plain_prefix(Prefix::Disk(b'c')),
        plain_prefix(Prefix::VerbatimUNC(server, share)),
        plain_prefix(Prefix::UNC(server, share)),
        plain_prefix(Prefix::Verbatim(server)),
    ];
    // Assert
    assert_eq!(
        plain,
        [
            Prefix::Disk(b'C'),
            Prefix::Disk(b'C'),
            Prefix::UNC(server, share),
            Prefix::UNC(server, share),
            Prefix::Verbatim(server),
        ]
    );
}

#[test]
fn cargo_app_takes_the_targets_name_as_lib_when_lib_name_differs_from_the_package() {
    // Arrange
    let metadata = metadata(&[("hello-cargo", "native", &["cdylib"])]);
    // Act
    let app = cargo_app(&metadata, None, &root()).unwrap();
    // Assert
    assert_eq!(app.package, "hello-cargo");
    assert_eq!(app.lib, "native");
}

#[test]
fn cargo_app_is_exit_19_when_the_metadata_is_not_cargos() {
    // Arrange
    let metadata = b"warning: something\n";
    // Act
    let error = cargo_app(metadata, None, &root()).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 19);
    assert!(
        error
            .to_string()
            .starts_with("[prepare] cargo metadata printed no metadata droidless can read: "),
        "{error}"
    );
}

#[test]
fn abi_triples_are_the_rust_android_targets_when_every_abi_is_listed() {
    // Arrange
    let abis = [Abi::Arm64V8a, Abi::ArmeabiV7a, Abi::X86_64, Abi::X86];
    // Act
    let mut triples: Vec<&str> = abis.iter().map(|abi| abi.triple()).collect();
    // Assert
    triples.sort_unstable();
    let mut targets = droidless_sdk::RUST_ANDROID_TARGETS.to_vec();
    targets.sort_unstable();
    assert_eq!(triples, targets);
    for abi in abis {
        assert_eq!(Abi::parse(abi.name()), Some(abi));
    }
    assert_eq!(Abi::parse("mips"), None);
}

#[test]
fn metadata_step_reads_the_projects_cargo_toml_offline_when_the_project_is_the_root() {
    // Arrange
    let root = Path::new("work");
    // Act
    let step = metadata_step(root, &root.join("app"));
    // Assert
    assert_eq!(step.what, "cargo metadata");
    assert_eq!(step.tool.program, "cargo");
    assert_eq!(
        step.tool.args,
        [
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--offline",
            "--manifest-path",
            "Cargo.toml"
        ]
    );
    assert_eq!(step.tool.dir, PathBuf::from("app"));
    assert!(step.tool.capture);
}

#[test]
fn write_shell_declares_native_activity_with_the_lib_name_when_the_package_is_the_test_app() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let pins = pins();
    // Act
    write_shell(dir.path(), &shell(&pins, &[])).unwrap();
    // Assert
    let manifest = manifest(dir.path());
    assert!(manifest.contains("android:hasCode=\"false\""), "{manifest}");
    assert!(
        manifest.contains("android:name=\"android.app.NativeActivity\""),
        "{manifest}"
    );
    assert!(manifest.contains("android:exported=\"true\""), "{manifest}");
    assert!(
        manifest.contains(
            "<meta-data android:name=\"android.app.lib_name\" android:value=\"hello_cargo\" />"
        ),
        "{manifest}"
    );
    assert!(
        manifest.contains("<action android:name=\"android.intent.action.MAIN\" />"),
        "{manifest}"
    );
    assert!(
        manifest.contains("<category android:name=\"android.intent.category.LAUNCHER\" />"),
        "{manifest}"
    );
    assert!(
        manifest.contains("android:label=\"Hello droidless\""),
        "{manifest}"
    );
    assert!(!manifest.contains("uses-permission"), "{manifest}");
    let app = read(dir.path(), &["app", "build.gradle"]);
    assert!(app.contains(&format!("namespace = '{PACKAGE}'")), "{app}");
    assert!(
        app.contains(&format!("applicationId = '{PACKAGE}'")),
        "{app}"
    );
}

#[test]
fn write_shell_has_no_signing_config_and_version_code_1_when_the_package_is_the_test_app() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let pins = pins();
    // Act
    write_shell(dir.path(), &shell(&pins, &[])).unwrap();
    // Assert
    let app = read(dir.path(), &["app", "build.gradle"]);
    assert!(!app.contains("signingConfig"), "{app}");
    assert!(app.contains("versionCode = 1\n"), "{app}");
    assert!(app.contains("versionName = '0.1.0'\n"), "{app}");
    assert!(app.contains("minSdk = 24\n"), "{app}");
    let platform = pins.1.platform;
    assert!(app.contains(&format!("compileSdk = {platform}\n")), "{app}");
    assert!(app.contains(&format!("targetSdk = {platform}\n")), "{app}");
    assert!(
        app.contains(&format!("ndkVersion = '{}'\n", pins.1.ndk)),
        "{app}"
    );
    assert!(app.contains("enableKotlin = false\n"), "{app}");
    assert!(
        app.contains("jniLibs.srcDirs = ['src/main/jniLibs']\n"),
        "{app}"
    );
}

#[test]
fn write_shell_is_read_by_project_needs_as_the_pinned_packages_when_written() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let pins = pins();
    // Act
    write_shell(dir.path(), &shell(&pins, &[])).unwrap();
    // Assert
    let requires = droidless_sdk::Requires {
        ndk: true,
        cmake: false,
    };
    let needs = droidless_sdk::project_needs(dir.path(), "app", &pins.1, requires).unwrap();
    assert_eq!(needs.platform, pins.1.platform);
    assert_eq!(needs.ndk.as_deref(), Some(pins.1.ndk.as_str()));
}

#[test]
fn write_shell_pins_gradle_and_its_sha256_when_the_package_is_the_test_app() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let pins = pins();
    // Act
    write_shell(dir.path(), &shell(&pins, &[])).unwrap();
    // Assert
    let properties = read(
        dir.path(),
        &["gradle", "wrapper", "gradle-wrapper.properties"],
    );
    assert!(
        properties.contains(&format!(
            "distributionUrl=https\\://services.gradle.org/distributions/gradle-{}-bin.zip\n",
            pins.0.gradle
        )),
        "{properties}"
    );
    assert!(
        properties.contains(&format!("distributionSha256Sum={}\n", pins.0.gradle_sha256)),
        "{properties}"
    );
    let root = read(dir.path(), &["build.gradle"]);
    assert!(
        root.contains(&format!(
            "id 'com.android.application' version '{}' apply false\n",
            pins.0.agp
        )),
        "{root}"
    );
    let settings = read(dir.path(), &["settings.gradle"]);
    for line in [
        "pluginManagement {",
        "repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)",
        "google()",
        "mavenCentral()",
        "include ':app'",
    ] {
        assert!(settings.contains(line), "{line} in {settings}");
    }
}

#[test]
fn write_shell_escapes_the_label_when_it_holds_an_ampersand() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let pins = pins();
    let mut shell = shell(&pins, &[]);
    shell.label = "Tom & Jerry's <\"app\">";
    // Act
    write_shell(dir.path(), &shell).unwrap();
    // Assert
    let manifest = manifest(dir.path());
    assert!(
        manifest.contains("android:label=\"Tom &amp; Jerry&apos;s &lt;&quot;app&quot;&gt;\""),
        "{manifest}"
    );
}

#[test]
fn write_shell_quotes_groovy_values_when_the_version_holds_a_quote() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let pins = pins();
    let mut shell = shell(&pins, &[]);
    shell.version_name = "1.0 'beta'";
    // Act
    write_shell(dir.path(), &shell).unwrap();
    // Assert
    let app = read(dir.path(), &["app", "build.gradle"]);
    assert!(app.contains("versionName = '1.0 \\'beta\\''\n"), "{app}");
}

#[test]
fn write_shell_declares_each_permission_when_permissions_are_set() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let pins = pins();
    let permissions = [
        "android.permission.INTERNET".to_owned(),
        "android.permission.VIBRATE".to_owned(),
    ];
    // Act
    write_shell(dir.path(), &shell(&pins, &permissions)).unwrap();
    // Assert
    let manifest = manifest(dir.path());
    assert!(
        manifest.contains(
            "    <uses-permission android:name=\"android.permission.INTERNET\" />\n    \
             <uses-permission android:name=\"android.permission.VIBRATE\" />\n"
        ),
        "{manifest}"
    );
}

#[test]
fn write_shell_is_exit_10_when_a_permission_is_not_a_permission_name() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let pins = pins();
    let permissions = ["a\"/><x".to_owned()];
    // Act
    let error = write_shell(dir.path(), &shell(&pins, &permissions)).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(
        error.to_string(),
        "[config] cargo.permissions holds a\"/><x, which is not a permission name — fix it"
    );
}

#[test]
fn write_shell_adds_the_icon_only_when_res_has_ic_launcher() {
    // Arrange
    let pins = pins();
    let res = tempfile::tempdir().unwrap();
    let values = res.path().join("values");
    std::fs::create_dir_all(&values).unwrap();
    std::fs::write(values.join("strings.xml"), "<resources/>\n").unwrap();
    let without_icon = tempfile::tempdir().unwrap();
    let with_icon = tempfile::tempdir().unwrap();
    let no_res = tempfile::tempdir().unwrap();
    let mut shell = shell(&pins, &[]);
    shell.res = Some(res.path());
    // Act
    write_shell(without_icon.path(), &shell).unwrap();
    let mipmap = res.path().join("mipmap-hdpi");
    std::fs::create_dir_all(&mipmap).unwrap();
    std::fs::write(mipmap.join("ic_launcher.png"), b"png").unwrap();
    write_shell(with_icon.path(), &shell).unwrap();
    shell.res = None;
    write_shell(no_res.path(), &shell).unwrap();
    // Assert
    let icon = "android:icon=\"@mipmap/ic_launcher\"";
    assert!(!manifest(without_icon.path()).contains(icon));
    assert!(manifest(with_icon.path()).contains(icon));
    assert!(!manifest(no_res.path()).contains(icon));
    assert_eq!(
        read(
            without_icon.path(),
            &["app", "src", "main", "res", "values", "strings.xml"]
        ),
        "<resources/>\n"
    );
    assert_eq!(
        read(
            with_icon.path(),
            &[
                "app",
                "src",
                "main",
                "res",
                "mipmap-hdpi",
                "ic_launcher.png"
            ]
        ),
        "png"
    );
    assert!(
        !no_res
            .path()
            .join("app")
            .join("src")
            .join("main")
            .join("res")
            .exists()
    );
}

#[test]
fn write_shell_is_exit_10_when_res_is_not_a_directory() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let pins = pins();
    let missing = dir.path().join("missing");
    let mut shell = shell(&pins, &[]);
    shell.res = Some(&missing);
    // Act
    let error = write_shell(&dir.path().join("shell"), &shell).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(
        error.to_string(),
        format!(
            "[config] cargo.res names {}, which is not a directory — fix cargo.res",
            missing.display()
        )
    );
}

#[test]
fn write_shell_writes_the_same_wrapper_jar_as_hello_gradle_when_the_package_is_the_test_app() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let pins = pins();
    let sample = hello_gradle();
    // Act
    write_shell(dir.path(), &shell(&pins, &[])).unwrap();
    // Assert
    let jar = |root: &Path| {
        sha256_hex(
            &std::fs::read(
                root.join("gradle")
                    .join("wrapper")
                    .join("gradle-wrapper.jar"),
            )
            .unwrap(),
        )
    };
    assert_eq!(jar(dir.path()), jar(&sample));
    let gradlew = |root: &Path| sha256_hex(&std::fs::read(root.join("gradlew")).unwrap());
    assert_eq!(gradlew(dir.path()), gradlew(&sample));
}

#[test]
#[cfg(unix)]
fn write_shell_makes_gradlew_runnable_when_written() {
    // Arrange
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let pins = pins();
    // Act
    write_shell(dir.path(), &shell(&pins, &[])).unwrap();
    // Assert
    let mode = std::fs::metadata(dir.path().join("gradlew"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o700, 0o700, "{mode:o}");
}

#[test]
fn write_shell_is_exit_10_when_min_sdk_is_above_the_platform() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let pins = pins();
    let platform = pins.1.platform;
    let mut shell = shell(&pins, &[]);
    shell.min_sdk = platform + 1;
    // Act
    let error = write_shell(dir.path(), &shell).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(
        error.to_string(),
        format!(
            "[config] cargo.minSdk in droidless.yml is {}, above the platform {platform} \
             droidless builds with — lower it",
            platform + 1
        )
    );
    assert!(!dir.path().join("app").exists());
}

#[test]
fn check_shell_keys_names_the_file_when_min_sdk_is_above_the_platform() {
    // Arrange
    let pins = pins();
    let platform = pins.1.platform;
    // Act
    let error = check_shell_keys(platform + 1, &[], &pins.1, "apps/desk.yml").unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(
        error
            .to_string()
            .starts_with("[config] cargo.minSdk in apps/desk.yml is "),
        "{error}"
    );
}

#[test]
fn ndk_step_builds_each_abi_for_min_sdk_into_jni_libs_when_defaults_apply() {
    // Arrange
    let app = CargoApp {
        package: "hello-cargo".to_owned(),
        lib: "hello_cargo".to_owned(),
        version: "0.1.0".to_owned(),
        manifest_path: PathBuf::from("Cargo.toml"),
    };
    let root = Path::new("work");
    // Act
    let step = ndk_step(
        &app,
        root,
        &root.join("game"),
        &DEFAULT_ABIS,
        DEFAULT_MIN_SDK,
        "/jni",
    );
    // Assert
    assert_eq!(step.what, "cargo ndk");
    assert_eq!(step.tool.program, "cargo");
    assert_eq!(
        step.tool.args,
        [
            "ndk",
            "-t",
            "arm64-v8a",
            "-t",
            "armeabi-v7a",
            "-t",
            "x86_64",
            "-P",
            "24",
            "-o",
            "/jni",
            "build",
            "--release",
            "--locked",
            "--manifest-path",
            "Cargo.toml",
            "-p",
            "hello-cargo"
        ]
    );
    assert_eq!(step.tool.dir, PathBuf::from("game"));
    assert!(!step.tool.capture);
    assert!(step.tool.env.is_empty());
}

#[test]
fn cargo_app_round_trips_as_camel_case_json_when_recorded() {
    // Arrange
    let app = CargoApp {
        package: "hello-cargo".to_owned(),
        lib: "hello_cargo".to_owned(),
        version: "0.1.0".to_owned(),
        manifest_path: PathBuf::from("Cargo.toml"),
    };
    // Act
    let value = serde_json::to_value(&app).unwrap();
    // Assert
    assert_eq!(
        value,
        json!({"package": "hello-cargo", "lib": "hello_cargo", "version": "0.1.0",
               "manifestPath": "Cargo.toml"})
    );
    assert_eq!(serde_json::from_value::<CargoApp>(value).unwrap(), app);
}

#[test]
fn write_shell_is_exit_10_when_the_version_holds_a_control_character() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let pins = pins();
    let mut shell = shell(&pins, &[]);
    shell.version_name = "1.0\n}";
    // Act
    let error = write_shell(dir.path(), &shell).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(
        error.to_string(),
        "[config] version in droidless.yml holds a control character — remove it from version"
    );
}
