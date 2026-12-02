use std::path::{Path, PathBuf};

use droidless_core::{Arch, Os, Output, Platform, Streams, UserConfig, child_env};
use droidless_sdk::{Kit, tools_download};
use droidless_testkit::{
    ScriptedProcessRunner, fake_jdk, fake_sdk, sha256_hex, tools_pins, tools_zip,
};

use crate::home::Home;

/// The app module of every test project: it names its platform and leaves the build tools to
/// the pin.
const BUILD: &[u8] = b"android {\n    compileSdk = 36\n}\n";
/// What that module needs, as `sdkmanager` names it.
const NEEDED: [&str; 2] = ["platforms;android-36", "build-tools;36.0.0"];
/// D3's question, up to the directory it names.
const QUESTION: &str = "Google's Android SDK is under the Android Software Development Kit \
                        License Agreement (https://developer.android.com/studio/terms). Accept \
                        it and download the command-line tools (182 MB) into";
const NEEDS_ACCEPTANCE: &str = "[input] setup --download needs your acceptance of Google's SDK \
                                licences — run it at a terminal, or pass --accept-licenses if \
                                you accept them";

/// A home with a JDK 17 in `JAVA_HOME`, and the project `<home>/project` whose `app` module
/// needs [`NEEDED`].
fn home() -> (Home, PathBuf) {
    let home = Home::new(&[]);
    let jdk = home.dir.path().join("jdk");
    fake_jdk(&jdk, "17.0.9").unwrap();
    let home = home.with_env("JAVA_HOME", &shown(&jdk));
    let project = home.project(&[("app/build.gradle.kts", BUILD)]);
    (home, project)
}

/// An SDK at `<home>/<name>` holding `packages`.
fn sdk(home: &Home, name: &str, packages: &[&str]) -> PathBuf {
    let dir = home.dir.path().join(name);
    fake_sdk(&dir, packages).unwrap();
    dir
}

fn shown(path: &Path) -> String {
    path.display().to_string()
}

fn exited(status: i32) -> ScriptedProcessRunner {
    ScriptedProcessRunner::new().then(Output {
        status,
        stdout: Default::default(),
        stderr: Default::default(),
    })
}

fn config(home: &Home) -> UserConfig {
    UserConfig::load(&home.dirs).unwrap()
}

fn config_file(home: &Home) -> PathBuf {
    home.dirs.config.join("config.yml")
}

/// A path as `local.properties` writes it: `\` and `:` escaped.
fn property(path: &Path) -> String {
    shown(path).replace('\\', "\\\\").replace(':', "\\:")
}

fn names(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

fn sdkmanager_args(target: &Path) -> Vec<String> {
    let mut args = vec![
        format!("--sdk_root={}", shown(target)),
        "--install".to_owned(),
    ];
    args.extend(names(&NEEDED));
    args
}

fn sdkmanager_of(target: &Path) -> PathBuf {
    target
        .join("cmdline-tools")
        .join("latest")
        .join("bin")
        .join("sdkmanager")
}

#[test]
fn setup_reports_without_changing_anything_when_run_alone() {
    // Arrange
    let (home, project) = home();
    let android = sdk(&home, "android", &["platform-tools"]);
    let home = home.with_env("ANDROID_HOME", &shown(&android));
    // Act
    let ran = home.run(&["--json", "setup", "--project", &shown(&project)], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["sdk"]["path"], shown(&android));
    assert_eq!(json["sdk"]["source"], "ANDROID_HOME");
    assert_eq!(json["jdk"]["major"], 17);
    assert_eq!(json["jdk"]["source"], "JAVA_HOME");
    assert_eq!(json["needs"], serde_json::json!(NEEDED));
    assert_eq!(json["missing"], serde_json::json!(NEEDED));
    assert_eq!(json["installed"], serde_json::json!([]));
    assert_eq!(json["downloaded"], false);
    assert_eq!(json["recorded"], false);
    assert_eq!(json["ready"], false);
    assert_eq!(json["dryRun"], false);
    assert!(home.transport.sent().is_empty());
    assert!(home.runner.ran().is_empty());
    assert!(!config_file(&home).exists());
}

#[test]
fn setup_names_the_download_for_the_chosen_sdk_when_packages_are_missing() {
    // Arrange
    let (home, project) = home();
    let android = sdk(&home, "android", &["platform-tools"]);
    let home = home.with_env("ANDROID_HOME", &shown(&android));
    // Act
    let ran = home.run(&["setup", "--project", &shown(&project)], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out
            .contains(&format!("SDK: {} (from ANDROID_HOME)", shown(&android))),
        "{}",
        ran.out
    );
    assert!(
        ran.out
            .contains("Missing: platforms;android-36, build-tools;36.0.0"),
        "{}",
        ran.out
    );
    assert!(
        ran.out.contains(&format!(
            "Next: droidless setup --download --sdk {}",
            shown(&android)
        )),
        "{}",
        ran.out
    );
}

#[test]
fn setup_reports_why_there_is_no_sdk_and_exits_0_when_none_is_found() {
    // Arrange
    let (home, project) = home();
    // Act
    let ran = home.run(&["--json", "setup", "--project", &shown(&project)], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["sdk"], serde_json::Value::Null);
    assert_eq!(json["ready"], false);
    assert_eq!(
        json["sdkProblem"],
        "[sdk] no Android SDK found — run droidless setup --download, or droidless setup --sdk \
         <path>"
    );
    assert_eq!(
        json["next"],
        "run droidless setup --download, or droidless setup --sdk <path>"
    );
}

#[test]
fn setup_names_why_there_is_no_jdk_when_none_is_found() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[("app/build.gradle.kts", BUILD)]);
    let android = sdk(&home, "android", &NEEDED);
    let home = home.with_env("ANDROID_HOME", &shown(&android));
    // Act
    let ran = home.run(&["--json", "setup", "--project", &shown(&project)], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["jdk"], serde_json::Value::Null);
    assert_eq!(
        json["jdkProblem"],
        "[sdk] no JDK found — install a JDK 17 or later and set JAVA_HOME, or pass --jdk <path>"
    );
    assert_eq!(json["sdkProblem"], serde_json::Value::Null);
    assert_eq!(json["ready"], false);
}

#[test]
fn setup_reports_and_exits_0_when_droidless_yml_is_unreadable() {
    // Arrange
    let (home, _) = home();
    let android = sdk(&home, "android", &NEEDED);
    let home = home.with_env("ANDROID_HOME", &shown(&android));
    let project = home.project(&[
        ("app/build.gradle.kts", BUILD),
        ("droidless.yml", b"bogus: 1\n"),
    ]);
    // Act
    let ran = home.run(&["--json", "setup", "--project", &shown(&project)], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    let problem = json["projectProblem"].as_str().unwrap();
    assert!(problem.starts_with("[config] "), "{problem}");
    assert!(problem.contains("droidless.yml"), "{problem}");
    assert_eq!(json["needs"], serde_json::Value::Null);
    assert_eq!(json["ready"], false);
    assert!(json["next"].is_string(), "{json}");
}

#[test]
fn setup_reports_and_exits_0_when_the_module_has_no_build_file() {
    // Arrange
    let (home, _) = home();
    let android = sdk(&home, "android", &NEEDED);
    let home = home.with_env("ANDROID_HOME", &shown(&android));
    let project = home.project(&[("droidless.yml", b"gradle:\n  module: lib\n")]);
    // Act
    let ran = home.run(&["setup", "--project", &shown(&project)], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out.contains(&format!(
            "Needs: unknown — lib has no build.gradle or build.gradle.kts in {}",
            shown(&project)
        )),
        "{}",
        ran.out
    );
    assert!(
        ran.out.contains("Next: set gradle.module in droidless.yml"),
        "{}",
        ran.out
    );
}

#[test]
fn setup_reports_and_exits_0_when_the_sdk_cannot_be_listed() {
    // Arrange
    let (home, project) = home();
    let android = sdk(&home, "android", &["build-tools"]);
    std::fs::write(android.join("platforms"), b"not a directory").unwrap();
    let home = home.with_env("ANDROID_HOME", &shown(&android));
    // Act
    let ran = home.run(&["--json", "setup", "--project", &shown(&project)], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["sdk"]["path"], shown(&android));
    assert!(json["sdkProblem"].is_string(), "{json}");
    assert_eq!(json["ready"], false);
}

#[test]
fn setup_is_ready_when_the_sdk_has_what_the_project_needs() {
    // Arrange
    let (home, project) = home();
    let android = sdk(&home, "android", &NEEDED);
    let home = home.with_env("ANDROID_HOME", &shown(&android));
    // Act
    let ran = home.run(&["--json", "setup", "--project", &shown(&project)], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["missing"], serde_json::json!([]));
    assert_eq!(json["ready"], true);
    assert_eq!(json["sdkProblem"], serde_json::Value::Null);
    assert_eq!(json["jdkProblem"], serde_json::Value::Null);
    assert_eq!(json["projectProblem"], serde_json::Value::Null);
    assert_eq!(json["next"], serde_json::Value::Null);
}

#[test]
fn setup_is_exit_11_when_local_properties_names_another_sdk() {
    // Arrange
    let (home, _) = home();
    let android = sdk(&home, "android", &["platform-tools"]);
    let other = sdk(&home, "other", &["platform-tools"]);
    let home = home.with_env("ANDROID_HOME", &shown(&android));
    let project = home.project(&[
        ("app/build.gradle.kts", BUILD),
        (
            "local.properties",
            format!("sdk.dir={}\n", property(&other)).as_bytes(),
        ),
    ]);
    // Act
    let ran = home.run(&["setup", "--project", &shown(&project)], false);
    // Assert
    assert_eq!(ran.code, 11, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[sdk] local.properties names the SDK {other}, droidless chose {android} (from \
             ANDROID_HOME) — remove sdk.dir from local.properties, or pass --sdk {other}",
            other = shown(&other),
            android = shown(&android)
        )),
        "{}",
        ran.messages
    );
}

/// An SDK at `<home>/android` holding [`NEEDED`] and the NDK pin, all a Tauri or Cargo project
/// needs before its Gradle project exists.
fn sdk_with_ndk(home: &Home) -> PathBuf {
    let ndk = format!("ndk;{}", droidless_testkit::tools_pins().unwrap().ndk);
    sdk(home, "android", &[NEEDED[0], NEEDED[1], &ndk])
}

/// The packages a React Native project whose module needs [`NEEDED`] asks for: the NDK and CMake
/// pins too (D7).
fn react_native_needs() -> Vec<String> {
    let pins = droidless_testkit::tools_pins().unwrap();
    let mut all = names(&NEEDED);
    all.push(format!("ndk;{}", pins.ndk));
    all.push(format!("cmake;{}", pins.cmake));
    all
}

/// `<home>/project` made a React Native project, its Gradle project in `android/`.
fn react_native(home: &Home) -> PathBuf {
    home.project(&[
        ("droidless.yml", b"type: react-native\n"),
        ("android/app/build.gradle.kts", BUILD),
    ])
}

#[test]
fn setup_reports_type_and_tools_when_run_in_a_project() {
    // Arrange
    let (home, _) = home();
    let android = sdk(&home, "android", &NEEDED);
    let node = Output {
        status: 0,
        stdout: b"v24.11.1\n".to_vec().into(),
        stderr: Vec::new().into(),
    };
    let home = home
        .with_env("ANDROID_HOME", &shown(&android))
        .with_runner(ScriptedProcessRunner::new().then(node));
    let project = react_native(&home);
    // Act
    let ran = home.run(&["--json", "setup", "--project", &shown(&project)], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["type"], "react-native");
    assert_eq!(
        json["tools"],
        serde_json::json!([{"name": "node", "found": true, "version": "v24.11.1", "fix": null}])
    );
    assert_eq!(json["needs"], serde_json::json!(react_native_needs()));
    assert_eq!(
        json["missing"],
        serde_json::json!(react_native_needs()[2..].to_vec())
    );
    assert_eq!(json["ready"], false);
    let ran_commands = home.runner.ran();
    assert_eq!(ran_commands.len(), 1);
    assert_eq!(ran_commands[0].args, ["--version"]);
}

#[test]
fn setup_is_exit_11_when_local_properties_in_the_gradle_dir_names_another_sdk() {
    // Arrange
    let (home, _) = home();
    let android = sdk(&home, "android", &["platform-tools"]);
    let other = sdk(&home, "other", &["platform-tools"]);
    let home = home.with_env("ANDROID_HOME", &shown(&android));
    let project = react_native(&home);
    std::fs::write(
        project.join("android").join("local.properties"),
        format!("sdk.dir={}\n", property(&other)),
    )
    .unwrap();
    // Act
    let ran = home.run(&["setup", "--project", &shown(&project)], false);
    // Assert
    assert_eq!(ran.code, 11, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[sdk] local.properties names the SDK {}",
            shown(&other)
        )),
        "{}",
        ran.messages
    );
}

#[test]
fn setup_download_installs_the_ndk_and_cmake_when_the_type_is_react_native() {
    // Arrange
    let (home, _) = home();
    let home = home.with_runner(exited(0));
    home.bytes(200, &tools_zip());
    let project = react_native(&home);
    let data_sdk = home.dirs.data.join("sdk");
    // Act
    let ran = home.run_typing(
        &["setup", "--download", "--project", &shown(&project)],
        true,
        "y\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages
            .contains(&format!("{QUESTION} {}?", shown(&data_sdk))),
        "{}",
        ran.messages
    );
    let mut args = vec![
        format!("--sdk_root={}", shown(&data_sdk)),
        "--install".to_owned(),
    ];
    args.extend(react_native_needs());
    assert_eq!(home.runner.ran()[0].args, args);
}

#[test]
fn setup_records_the_sdk_path_when_given_sdk_without_download() {
    // Arrange
    let (home, project) = home();
    let mine = sdk(&home, "mine", &["platform-tools"]);
    // Act
    let ran = home.run(
        &[
            "--json",
            "setup",
            "--sdk",
            &shown(&mine),
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["recorded"], true);
    assert_eq!(ran.json()["sdk"]["source"], "--sdk");
    assert_eq!(config(&home).sdk_path, Some(mine));
    assert!(home.transport.sent().is_empty());
}

#[test]
fn setup_records_the_jdk_path_when_given_jdk_without_download() {
    // Arrange
    let (home, project) = home();
    let jdk = home.dir.path().join("jdk21");
    fake_jdk(&jdk, "21.0.2").unwrap();
    // Act
    let ran = home.run(
        &[
            "setup",
            "--jdk",
            &shown(&jdk),
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out
            .contains(&format!("jdk.path is now {}.", shown(&jdk))),
        "{}",
        ran.out
    );
    assert_eq!(config(&home).jdk_path, Some(jdk));
}

#[test]
fn setup_records_nothing_when_given_sdk_and_dry_run() {
    // Arrange
    let (home, project) = home();
    let mine = sdk(&home, "mine", &["platform-tools"]);
    // Act
    let ran = home.run(
        &[
            "--json",
            "setup",
            "--sdk",
            &shown(&mine),
            "--dry-run",
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["recorded"], false);
    assert_eq!(ran.json()["dryRun"], true);
    assert!(!config_file(&home).exists());
}

#[test]
fn setup_is_exit_11_and_records_nothing_when_given_sdk_that_is_not_an_sdk() {
    // Arrange
    let (home, project) = home();
    let empty = sdk(&home, "empty", &[]);
    // Act
    let ran = home.run(
        &[
            "setup",
            "--sdk",
            &shown(&empty),
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 11, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[sdk] {} (from --sdk) is not an Android SDK",
            shown(&empty)
        )),
        "{}",
        ran.messages
    );
    assert!(!config_file(&home).exists());
}

#[test]
fn setup_download_installs_into_droidless_data_when_android_home_is_set_and_no_sdk_given() {
    // Arrange
    let (home, project) = home();
    let android = sdk(&home, "android", &["platform-tools"]);
    let home = home
        .with_env("ANDROID_HOME", &shown(&android))
        .with_runner(exited(0));
    home.bytes(200, &tools_zip());
    let data_sdk = home.dirs.data.join("sdk");
    // Act
    let ran = home.run_typing(
        &["setup", "--download", "--project", &shown(&project)],
        true,
        "y\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages
            .contains(&format!("{QUESTION} {}?", shown(&data_sdk))),
        "{}",
        ran.messages
    );
    assert!(sdkmanager_of(&data_sdk).exists());
    assert_eq!(home.runner.ran()[0].args, sdkmanager_args(&data_sdk));
    assert!(!android.join("cmdline-tools").exists());
    assert_eq!(std::fs::read_dir(&android).unwrap().count(), 1);
    assert_eq!(config(&home).sdk_path, Some(data_sdk));
}

#[cfg(unix)]
#[test]
fn setup_download_makes_droidless_data_sdk_private_when_it_creates_it() {
    // Arrange
    use std::os::unix::fs::PermissionsExt;
    let (home, project) = home();
    let home = home.with_runner(exited(0));
    home.bytes(200, &tools_zip());
    let data_sdk = home.dirs.data.join("sdk");
    // Act
    let ran = home.run_typing(
        &["setup", "--download", "--project", &shown(&project)],
        true,
        "y\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let mode = std::fs::metadata(&data_sdk).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}

#[test]
fn setup_download_records_nothing_when_droidless_data_is_the_sdk_found_after() {
    // Arrange
    let (home, project) = home();
    let home = home.with_runner(exited(0));
    home.bytes(200, &tools_zip());
    // Act
    let ran = home.run_typing(
        &["setup", "--download", "--project", &shown(&project)],
        true,
        "y\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!config_file(&home).exists());
}

#[test]
fn setup_download_is_exit_23_and_downloads_nothing_when_yes_without_terminal() {
    // Arrange
    let (home, project) = home();
    let target = home.dir.path().join("target-sdk");
    // Act
    let ran = home.run(
        &[
            "--yes",
            "setup",
            "--download",
            "--sdk",
            &shown(&target),
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(ran.messages.contains(NEEDS_ACCEPTANCE), "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
    assert!(home.runner.ran().is_empty());
    assert!(!target.exists());
}

#[test]
fn setup_download_is_exit_23_when_json_without_accept_licenses() {
    // Arrange
    let (home, project) = home();
    let target = home.dir.path().join("target-sdk");
    // Act
    let ran = home.run_typing(
        &[
            "--json",
            "setup",
            "--download",
            "--sdk",
            &shown(&target),
            "--project",
            &shown(&project),
        ],
        true,
        "y\n",
    );
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(ran.messages.contains(NEEDS_ACCEPTANCE), "{}", ran.messages);
    assert!(!ran.messages.contains(QUESTION), "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
    assert!(home.runner.ran().is_empty());
}

#[test]
fn setup_download_is_exit_23_when_only_packages_are_missing_and_there_is_no_terminal() {
    // Arrange
    let (home, project) = home();
    let target = sdk(&home, "target-sdk", &["cmdline-tools;latest"]);
    // Act
    let ran = home.run(
        &[
            "setup",
            "--download",
            "--sdk",
            &shown(&target),
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(ran.messages.contains(NEEDS_ACCEPTANCE), "{}", ran.messages);
    assert!(home.runner.ran().is_empty());
}

#[test]
fn setup_download_asks_then_fetches_and_installs_when_the_user_types_y() {
    // Arrange
    let (home, project) = home();
    let home = home.with_runner(exited(0));
    home.bytes(200, &tools_zip());
    let target = home.dir.path().join("target-sdk");
    let pins = tools_pins().unwrap();
    let download = tools_download(
        Platform {
            os: Os::Linux,
            arch: Arch::X86_64,
        },
        &pins,
    )
    .unwrap();
    // Act
    let ran = home.run_typing(
        &[
            "setup",
            "--download",
            "--sdk",
            &shown(&target),
            "--project",
            &shown(&project),
        ],
        true,
        "y\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages
            .contains(&format!("{QUESTION} {}?", shown(&target))),
        "{}",
        ran.messages
    );
    let sent = home.transport.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].url.as_str(), download.url);
    let zip = home.dirs.cache.join("downloads").join(&download.file);
    assert_eq!(sha256_hex(&std::fs::read(zip).unwrap()), download.sha256);
    assert!(sdkmanager_of(&target).exists());
    let ran_commands = home.runner.ran();
    assert_eq!(ran_commands.len(), 1);
    assert_eq!(ran_commands[0].streams, Streams::Inherited);
    assert_eq!(ran_commands[0].args, sdkmanager_args(&target));
    assert_eq!(config(&home).sdk_path, Some(target));
    assert!(
        ran.out
            .contains("Installed platforms;android-36, build-tools;36.0.0 into"),
        "{}",
        ran.out
    );
}

#[test]
fn setup_download_runs_nothing_when_the_user_answers_no() {
    // Arrange
    let (home, project) = home();
    let target = home.dir.path().join("target-sdk");
    // Act
    let ran = home.run_typing(
        &[
            "setup",
            "--download",
            "--sdk",
            &shown(&target),
            "--project",
            &shown(&project),
        ],
        true,
        "n\n",
    );
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[input] you did not accept the licence; nothing was downloaded"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
    assert!(home.runner.ran().is_empty());
    assert!(!target.exists());
    assert!(!config_file(&home).exists());
}

#[test]
fn setup_download_skips_the_tools_when_cmdline_tools_is_present() {
    // Arrange
    let (home, project) = home();
    let home = home.with_runner(exited(0));
    let target = sdk(&home, "target-sdk", &["cmdline-tools;latest"]);
    // Act
    let ran = home.run(
        &[
            "setup",
            "--download",
            "--sdk",
            &shown(&target),
            "--project",
            &shown(&project),
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!ran.messages.contains(QUESTION), "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
    let ran_commands = home.runner.ran();
    assert_eq!(ran_commands.len(), 1);
    assert_eq!(ran_commands[0].streams, Streams::Inherited);
    assert_eq!(ran_commands[0].args, sdkmanager_args(&target));
}

#[test]
fn setup_download_keeps_a_custom_upload_key_name_from_sdkmanager_when_it_is_exported() {
    // Arrange
    let (home, project) = home();
    let home = home
        .with_runner(exited(0))
        .with_env("MY_KEY", "a2V5c3RvcmU=")
        .with_env("MY_KEY_PASSWORD", "hunter2-store-password");
    let project_file = project.join("droidless.yml");
    std::fs::write(
        &project_file,
        "package: com.example.app\nsigning:\n  uploadKey: MY_KEY\n",
    )
    .unwrap();
    let target = sdk(&home, "target-sdk", &["cmdline-tools;latest"]);
    // Act
    let ran = home.run(
        &[
            "setup",
            "--download",
            "--sdk",
            &shown(&target),
            "--project",
            &shown(&project),
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let ran_commands = home.runner.ran();
    assert_eq!(ran_commands.len(), 1);
    assert_eq!(ran_commands[0].program, shown(&sdkmanager_of(&target)));
    let names: Vec<String> = child_env(&home.env, &ran_commands[0])
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert!(
        names.iter().all(|name| !name.starts_with("MY_KEY")),
        "{names:?}"
    );
}

#[test]
fn setup_download_uses_stdin_answers_when_accept_licenses_is_given() {
    // Arrange
    let (home, project) = home();
    let home = home.with_runner(exited(0));
    home.bytes(200, &tools_zip());
    let target = home.dir.path().join("target-sdk");
    // Act
    let ran = home.run(
        &[
            "--json",
            "setup",
            "--download",
            "--accept-licenses",
            "--sdk",
            &shown(&target),
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!ran.messages.contains(QUESTION), "{}", ran.messages);
    let ran_commands = home.runner.ran();
    assert_eq!(ran_commands.len(), 1);
    assert_eq!(ran_commands[0].streams, Streams::Stderr);
    assert_eq!(
        ran_commands[0].stdin.as_ref().map(|bytes| bytes.to_vec()),
        Some(b"y\n".repeat(64))
    );
    let json = ran.json();
    assert_eq!(json["downloaded"], true);
    assert_eq!(json["installed"], serde_json::json!(NEEDED));
    assert_eq!(json["recorded"], true);
    assert_eq!(json["ready"], true);
}

#[test]
fn setup_download_is_exit_11_when_on_windows() {
    // Arrange
    let (home, project) = home();
    let mut seams = home.seams();
    seams.platform = Platform {
        os: Os::Windows,
        arch: Arch::X86_64,
    };
    // Act
    let ran = home.run_seams(
        &[
            "setup",
            "--download",
            "--accept-licenses",
            "--project",
            &shown(&project),
        ],
        true,
        "",
        seams,
    );
    // Assert
    assert_eq!(ran.code, 11, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[sdk] droidless builds on Linux and macOS — run the build in WSL or on a Mac"
        ),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
    assert!(home.runner.ran().is_empty());
}

#[test]
fn setup_download_is_exit_0_without_asking_when_nothing_is_missing() {
    // Arrange
    let (home, project) = home();
    let mut packages = vec!["cmdline-tools;latest"];
    packages.extend(NEEDED);
    let target = sdk(&home, "target-sdk", &packages);
    // Act
    let ran = home.run(
        &[
            "--json",
            "setup",
            "--download",
            "--sdk",
            &shown(&target),
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["installed"], serde_json::json!([]));
    assert_eq!(json["missing"], serde_json::json!([]));
    assert_eq!(json["downloaded"], false);
    assert_eq!(json["ready"], true);
    assert!(home.transport.sent().is_empty());
    assert!(home.runner.ran().is_empty());
}

#[test]
fn setup_download_says_nothing_to_install_when_nothing_is_missing() {
    // Arrange
    let (home, project) = home();
    let mut packages = vec!["cmdline-tools;latest"];
    packages.extend(NEEDED);
    let target = sdk(&home, "target-sdk", &packages);
    // Act
    let ran = home.run(
        &[
            "setup",
            "--download",
            "--sdk",
            &shown(&target),
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out.contains(&format!(
            "Nothing to install: {} has what {} needs.",
            shown(&target),
            shown(&project)
        )),
        "{}",
        ran.out
    );
}

#[test]
fn setup_download_lists_and_sends_nothing_when_dry_run() {
    // Arrange
    let (home, project) = home();
    let target = home.dir.path().join("target-sdk");
    // Act
    let ran = home.run(
        &[
            "setup",
            "--download",
            "--dry-run",
            "--sdk",
            &shown(&target),
            "--jdk",
            &shown(&home.dir.path().join("jdk")),
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out.contains(&format!(
            "Would download the command-line tools (182 MB) into {}.",
            shown(&target)
        )),
        "{}",
        ran.out
    );
    assert!(
        ran.out
            .contains("Would install platforms;android-36, build-tools;36.0.0 into"),
        "{}",
        ran.out
    );
    assert!(!ran.messages.contains(QUESTION), "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
    assert!(home.runner.ran().is_empty());
    assert!(!target.exists());
    assert!(!config_file(&home).exists());
}

#[test]
fn setup_is_a_usage_error_when_accept_licenses_is_given_without_download() {
    // Arrange
    let (home, project) = home();
    // Act
    let ran = home.run(
        &["setup", "--accept-licenses", "--project", &shown(&project)],
        false,
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
}

#[test]
fn setup_download_records_the_jdk_path_when_given_jdk() {
    // Arrange
    let (home, project) = home();
    let home = home.with_runner(exited(0));
    home.bytes(200, &tools_zip());
    let target = home.dir.path().join("target-sdk");
    let jdk = home.dir.path().join("jdk21");
    fake_jdk(&jdk, "21.0.2").unwrap();
    // Act
    let ran = home.run(
        &[
            "--json",
            "setup",
            "--download",
            "--accept-licenses",
            "--sdk",
            &shown(&target),
            "--jdk",
            &shown(&jdk),
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["recorded"], true);
    assert_eq!(ran.json()["jdk"]["major"], 21);
    assert_eq!(config(&home).jdk_path, Some(jdk));
}

/// The tag of droidless's own image for `major`, as `setup --docker --image-only` names it.
fn own_tag(major: u32) -> String {
    kit_tag(major, Kit::Base)
}

/// The tag of droidless's `kit` image for `major`.
fn kit_tag(major: u32, kit: Kit) -> String {
    let recipe = droidless_sdk::image_recipe(major, kit).unwrap();
    droidless_sdk::Docker::image_tag(env!("CARGO_PKG_VERSION"), major, kit, &recipe)
}

fn answered(status: i32, stdout: &str) -> Output {
    Output {
        status,
        stdout: stdout.as_bytes().to_vec().into(),
        stderr: Default::default(),
    }
}

#[test]
fn setup_docker_image_only_builds_the_image_and_stops_when_none_exists() {
    // Arrange
    let (home, project) = home();
    let android = sdk(&home, "android", &["platform-tools"]);
    let runner = ScriptedProcessRunner::new()
        .then(answered(0, "linux\n"))
        .then(answered(1, ""))
        .then(answered(0, ""));
    let home = home
        .with_env("ANDROID_HOME", &shown(&android))
        .with_runner(runner);
    // Act
    let ran = home.run(
        &[
            "--json",
            "setup",
            "--docker",
            "--image-only",
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["image"], own_tag(17));
    assert_eq!(json["jdk"], 17);
    assert_eq!(json["built"], true);
    assert_eq!(json["dryRun"], false);
    assert!(json.get("sdk").is_none(), "{json}");
    let ran = home.runner.ran();
    let commands: Vec<(&str, &str)> = ran
        .iter()
        .map(|command| (command.program.as_str(), command.args[0].as_str()))
        .collect();
    assert_eq!(
        commands,
        [
            ("docker", "version"),
            ("docker", "image"),
            ("docker", "build")
        ]
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn setup_docker_image_only_builds_the_jdk_21_image_when_droidless_yml_says_jdk_21() {
    // Arrange
    let (home, project) = home();
    std::fs::write(project.join("droidless.yml"), "jdk: 21\n").unwrap();
    let runner = ScriptedProcessRunner::new()
        .then(answered(0, "linux\n"))
        .then(answered(1, ""))
        .then(answered(0, ""));
    let home = home.with_runner(runner);
    // Act
    let ran = home.run(
        &[
            "--json",
            "setup",
            "--docker",
            "--image-only",
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["image"], own_tag(21));
    let ran = home.runner.ran();
    assert!(
        ran[2].args.contains(&format!(
            "BASE={}",
            droidless_core::image_base(Some(21)).unwrap()
        )),
        "{ran:?}"
    );
}

#[test]
fn setup_docker_image_only_builds_nothing_when_the_image_exists() {
    // Arrange
    let (home, project) = home();
    let recipe = own_tag(17).rsplit('-').next().unwrap().to_owned();
    let runner = ScriptedProcessRunner::new()
        .then(answered(0, "linux\n"))
        .then(answered(0, &format!("{recipe}\n")));
    let home = home.with_runner(runner);
    // Act
    let ran = home.run(
        &[
            "setup",
            "--docker",
            "--image-only",
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        format!("The droidless image {} is built.\n", own_tag(17))
    );
    assert_eq!(home.runner.ran().len(), 2);
}

#[test]
fn setup_docker_image_only_dry_run_only_inspects_when_the_image_is_absent() {
    // Arrange
    let (home, project) = home();
    let runner = ScriptedProcessRunner::new()
        .then(answered(0, "linux\n"))
        .then(answered(1, ""));
    let home = home.with_runner(runner);
    // Act
    let ran = home.run(
        &[
            "--json",
            "setup",
            "--docker",
            "--image-only",
            "--dry-run",
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["image"], own_tag(17));
    assert_eq!(json["built"], false);
    assert_eq!(json["dryRun"], true);
    let ran = home.runner.ran();
    assert_eq!(ran.len(), 2, "{ran:?}");
    assert_eq!(ran[1].args[..2], ["image", "inspect"]);
}

#[test]
fn setup_docker_image_only_builds_the_cargo_kit_when_the_type_is_cargo() {
    // Arrange
    let (home, project) = home();
    std::fs::write(project.join("droidless.yml"), "type: cargo\n").unwrap();
    let runner = ScriptedProcessRunner::new()
        .then(answered(0, "linux\n"))
        .then(answered(1, ""))
        .then(answered(1, ""))
        .then(answered(0, ""))
        .then(answered(0, ""));
    let home = home.with_runner(runner);
    // Act
    let ran = home.run(
        &[
            "--json",
            "setup",
            "--docker",
            "--image-only",
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    let tag = kit_tag(17, Kit::Rust);
    assert_eq!(json["image"], tag.as_str());
    assert_eq!(json["kit"], "rust");
    assert_eq!(json["built"], true);
    assert!(json.get("tools").is_none(), "{json}");
    let ran = home.runner.ran();
    let commands: Vec<(&str, &str)> = ran
        .iter()
        .map(|command| (command.program.as_str(), command.args[0].as_str()))
        .collect();
    assert_eq!(
        commands,
        [
            ("docker", "version"),
            ("docker", "image"),
            ("docker", "image"),
            ("docker", "build"),
            ("docker", "build")
        ]
    );
    let base = droidless_core::image_base(Some(17)).unwrap();
    assert!(ran[3].args.contains(&format!("BASE={base}")), "{ran:?}");
    assert!(
        ran[4].args.contains(&format!("BASE={}", own_tag(17))),
        "{ran:?}"
    );
    assert_eq!(ran[4].args[ran[4].args.len() - 2], tag);
    assert_eq!(
        ran[4].stdin.as_deref().map(Vec::as_slice),
        Some(droidless_sdk::RUST_DOCKERFILE.as_bytes())
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn setup_image_only_is_a_usage_error_when_given_without_docker_or_with_download_or_sdk() {
    // Arrange
    let (home, project) = home();
    let project = shown(&project);
    let lines: [&[&str]; 4] = [
        &["setup", "--image-only"],
        &["setup", "--docker", "--image-only", "--download"],
        &["setup", "--docker", "--image-only", "--sdk", "/sdk"],
        &["setup", "--docker", "--image-only", "--jdk", "/jdk"],
    ];
    // Act
    let codes: Vec<u8> = lines
        .iter()
        .map(|line| {
            home.run(&[*line, &["--project", &project]].concat(), false)
                .code
        })
        .collect();
    // Assert
    assert_eq!(codes, [64, 64, 64, 64]);
    assert!(home.runner.ran().is_empty());
}

/// The recipe label of droidless's own JDK 17 image, as `docker image inspect` prints it.
fn recipe() -> String {
    own_tag(17).rsplit('-').next().unwrap().to_owned()
}

/// A runner whose daemon answers `docker version`, then each of `answers` in turn.
fn docker_answers(answers: &[(i32, &str)]) -> ScriptedProcessRunner {
    answers.iter().fold(
        ScriptedProcessRunner::new().then(answered(0, "linux\n")),
        |runner, (status, stdout)| runner.then(answered(*status, stdout)),
    )
}

/// `(program, first argument)` of each command the runner ran.
fn first_args(home: &Home) -> Vec<(String, String)> {
    home.runner
        .ran()
        .iter()
        .map(|command| (command.program.clone(), command.args[0].clone()))
        .collect()
}

fn docker_steps(steps: &[&str]) -> Vec<(String, String)> {
    steps
        .iter()
        .map(|step| ("docker".to_owned(), (*step).to_owned()))
        .collect()
}

/// A pack manifest listing `packages`.
fn pack_manifest(packages: &[&str]) -> String {
    serde_json::json!({
        "packages": packages,
        "source": "download",
        "createdAt": "2023-01-01T00:00:00Z",
        "droidless": "0.0.0",
    })
    .to_string()
}

/// The JSON a command wrote on the stdin of `command`.
fn stdin_json(command: &droidless_core::Command) -> serde_json::Value {
    serde_json::from_slice(command.stdin.as_ref().unwrap()).unwrap()
}

/// What the pack's directories list once a fill has installed [`NEEDED`] and the tools.
const FILLED: &str = "platforms/android-36\nbuild-tools/36.0.0\ncmdline-tools/latest\n";

fn pack_tools(home: &Home) -> PathBuf {
    home.dirs.cache.join("pack-tools")
}

const LINUX_X86_64: Platform = Platform {
    os: Os::Linux,
    arch: Arch::X86_64,
};

#[test]
fn setup_docker_download_is_exit_23_and_runs_no_container_when_yes_without_terminal() {
    // Arrange
    let (home, project) = home();
    // Act
    let ran = home.run(
        &[
            "--yes",
            "setup",
            "--docker",
            "--download",
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(ran.messages.contains(NEEDS_ACCEPTANCE), "{}", ran.messages);
    assert!(home.runner.ran().is_empty());
    assert!(home.transport.sent().is_empty());
}

#[test]
fn setup_docker_download_asks_before_downloading_the_linux_tools_when_at_a_terminal() {
    // Arrange
    let (home, project) = home();
    let home = home.with_runner(docker_answers(&[
        (0, &recipe()),
        (1, ""),
        (0, ""),
        (0, FILLED),
        (0, ""),
    ]));
    home.bytes(200, &tools_zip());
    let download = tools_download(LINUX_X86_64, &tools_pins().unwrap()).unwrap();
    let mut seams = home.seams();
    seams.platform = Platform {
        os: Os::Macos,
        arch: Arch::Aarch64,
    };
    // Act
    let ran = home.run_seams(
        &[
            "setup",
            "--docker",
            "--download",
            "--project",
            &shown(&project),
        ],
        true,
        "y\n",
        seams,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let asked = ran
        .messages
        .find(&format!("{QUESTION} the SDK pack droidless-sdk?"))
        .unwrap_or_else(|| panic!("{}", ran.messages));
    let downloading = ran.messages.find("Downloading").unwrap();
    assert!(asked < downloading, "{}", ran.messages);
    let sent = home.transport.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].url.as_str(), download.url);
    assert!(download.file.starts_with("commandlinetools-linux-"));
    assert!(pack_tools(&home).join("bin").join("sdkmanager").exists());
    assert_eq!(
        first_args(&home),
        docker_steps(&["version", "image", "volume", "run", "run", "run"])
    );
    let ran_commands = home.runner.ran();
    let fill = &ran_commands[3];
    assert_eq!(fill.streams, Streams::Inherited);
    assert!(fill.args.contains(&"-t".to_owned()), "{fill:?}");
    assert!(
        fill.args.contains(&format!(
            "type=bind,source={},target=/tools,readonly",
            shown(&pack_tools(&home))
        )),
        "{fill:?}"
    );
    assert!(fill.args.ends_with(&names(&NEEDED)), "{fill:?}");
    let written = stdin_json(&ran_commands[5]);
    assert_eq!(
        written["packages"],
        serde_json::json!([NEEDED[0], NEEDED[1], "cmdline-tools;latest"])
    );
    assert_eq!(written["source"], "download");
    assert_eq!(written["createdAt"], "2023-11-14T22:13:20Z");
}

#[test]
fn setup_docker_download_skips_the_gate_and_download_when_the_pack_has_the_tools() {
    // Arrange
    let (home, project) = home();
    let manifest = pack_manifest(&["cmdline-tools;latest"]);
    let home = home.with_runner(docker_answers(&[
        (0, &recipe()),
        (0, "[]"),
        (0, &manifest),
        (0, ""),
        (0, FILLED),
        (0, ""),
    ]));
    // Act
    let ran = home.run(
        &[
            "--json",
            "setup",
            "--docker",
            "--download",
            "--accept-licenses",
            "--project",
            &shown(&project),
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!ran.messages.contains(QUESTION), "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
    assert!(!pack_tools(&home).exists());
    let ran_commands = home.runner.ran();
    assert_eq!(ran_commands.len(), 7, "{ran_commands:?}");
    let fill = &ran_commands[4];
    assert!(!fill.args.contains(&"--mount".to_owned()), "{fill:?}");
    assert!(fill.args.ends_with(&names(&NEEDED)), "{fill:?}");
    assert_eq!(
        stdin_json(&ran_commands[6])["packages"],
        serde_json::json!([NEEDED[0], NEEDED[1], "cmdline-tools;latest"])
    );
    let json = ran.json();
    assert_eq!(json["downloaded"], false);
    assert_eq!(json["installed"], serde_json::json!(NEEDED));
}

#[test]
fn setup_docker_download_removes_the_old_pack_tools_when_it_fills_a_second_time() {
    // Arrange
    let (home, project) = home();
    let stale = pack_tools(&home).join("stale");
    std::fs::create_dir_all(&stale).unwrap();
    // The first fill was interrupted: the volume is there, with no manifest.
    let home = home.with_runner(docker_answers(&[
        (0, &recipe()),
        (0, "[]"),
        (1, ""),
        (0, ""),
        (0, FILLED),
        (0, ""),
    ]));
    home.bytes(200, &tools_zip());
    // Act
    let ran = home.run(
        &[
            "setup",
            "--docker",
            "--download",
            "--accept-licenses",
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!stale.exists());
    assert!(pack_tools(&home).join("bin").join("sdkmanager").exists());
    let ran_commands = home.runner.ran();
    let fill = &ran_commands[4];
    assert_eq!(fill.streams, Streams::Stderr);
    assert!(!fill.args.contains(&"-t".to_owned()), "{fill:?}");
    assert_eq!(fill.stdin.as_ref().unwrap().to_vec(), b"y\n".repeat(64));
}

#[test]
fn setup_docker_download_is_exit_11_and_records_only_what_landed_when_sdkmanager_skips_one() {
    // Arrange
    let (home, project) = home();
    let manifest = pack_manifest(&["cmdline-tools;latest"]);
    // sdkmanager exits 0, but the platform never landed: a declined licence, say.
    let home = home.with_runner(docker_answers(&[
        (0, &recipe()),
        (0, "[]"),
        (0, &manifest),
        (0, ""),
        (0, "build-tools/36.0.0\ncmdline-tools/latest\n"),
        (0, ""),
    ]));
    // Act
    let ran = home.run(
        &[
            "setup",
            "--docker",
            "--download",
            "--project",
            &shown(&project),
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 11, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[sdk] sdkmanager did not install platforms;android-36 into the SDK pack \
             droidless-sdk; a licence may have been declined or the package not found — run \
             droidless setup --docker --download again"
        ),
        "{}",
        ran.messages
    );
    let ran_commands = home.runner.ran();
    assert_eq!(ran_commands.len(), 7, "{ran_commands:?}");
    assert_eq!(
        stdin_json(&ran_commands[6])["packages"],
        serde_json::json!([NEEDED[1], "cmdline-tools;latest"])
    );
}

#[test]
fn setup_docker_download_runs_no_container_when_the_pack_has_what_the_project_needs() {
    // Arrange
    let (home, project) = home();
    let manifest = pack_manifest(&["cmdline-tools;latest", NEEDED[0], NEEDED[1]]);
    let home = home.with_runner(docker_answers(&[(0, &recipe()), (0, "[]"), (0, &manifest)]));
    // Act
    let ran = home.run(
        &[
            "setup",
            "--docker",
            "--download",
            "--project",
            &shown(&project),
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out
            .contains("Nothing to install: the SDK pack droidless-sdk has what"),
        "{}",
        ran.out
    );
    assert_eq!(home.runner.ran().len(), 4);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn setup_docker_reports_without_changing_anything_when_run_alone() {
    // Arrange
    let (home, project) = home();
    let home = home.with_runner(docker_answers(&[(1, ""), (0, "[]")]));
    // Act
    let ran = home.run(
        &["--json", "setup", "--docker", "--project", &shown(&project)],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        first_args(&home),
        docker_steps(&["version", "image", "volume"])
    );
    let json = ran.json();
    assert_eq!(json["image"]["tag"], own_tag(17));
    assert_eq!(json["image"]["present"], false);
    assert_eq!(json["pack"]["present"], true);
    assert_eq!(json["pack"]["read"], false);
    assert_eq!(json["needs"], serde_json::json!(NEEDED));
    assert_eq!(json["ready"], false);
    assert!(home.transport.sent().is_empty());
    assert!(!config_file(&home).exists());
}

#[test]
fn setup_docker_reports_what_the_pack_lacks_when_it_is_read() {
    // Arrange
    let (home, project) = home();
    let manifest = pack_manifest(&["cmdline-tools;latest", NEEDED[1]]);
    let home = home.with_runner(docker_answers(&[(0, &recipe()), (0, "[]"), (0, &manifest)]));
    // Act
    let ran = home.run(&["setup", "--docker", "--project", &shown(&project)], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out.contains("Missing: platforms;android-36"),
        "{}",
        ran.out
    );
    assert!(
        ran.out
            .contains("Next: droidless setup --docker --download"),
        "{}",
        ran.out
    );
    assert_eq!(home.runner.ran().len(), 4);
}

#[test]
fn setup_docker_dry_run_runs_only_inspections_when_downloading() {
    // Arrange
    let (home, project) = home();
    let home = home.with_runner(docker_answers(&[(1, ""), (1, "")]));
    // Act
    let ran = home.run(
        &[
            "setup",
            "--docker",
            "--download",
            "--dry-run",
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        first_args(&home),
        docker_steps(&["version", "image", "volume"])
    );
    assert!(
        ran.out.contains(&format!(
            "Would build the droidless image {} (JDK 17).",
            own_tag(17)
        )),
        "{}",
        ran.out
    );
    assert!(
        ran.out.contains(
            "Would download the command-line tools (182 MB) for Linux into the SDK pack \
             droidless-sdk."
        ),
        "{}",
        ran.out
    );
    assert!(
        ran.out.contains(&format!(
            "Would install {} into the SDK pack droidless-sdk.",
            NEEDED.join(", ")
        )),
        "{}",
        ran.out
    );
    assert!(home.transport.sent().is_empty());
    assert!(!pack_tools(&home).exists());
}

/// A Linux SDK at `<home>/<name>`: `platforms;android-36` and `build-tools;36.0.0`, whose `aapt2`
/// is an ELF binary.
fn linux_sdk(home: &Home, name: &str) -> PathBuf {
    let dir = sdk(home, name, &NEEDED);
    let aapt2 = dir.join("build-tools").join("36.0.0").join("aapt2");
    std::fs::write(aapt2, b"\x7fELF\x02\x01\x01\x00").unwrap();
    dir
}

#[test]
fn setup_docker_sdk_copies_a_linux_sdk_into_the_pack_when_given_one() {
    // Arrange
    let (home, project) = home();
    let linux = linux_sdk(&home, "linux-sdk");
    let home = home.with_runner(docker_answers(&[(0, &recipe()), (0, ""), (0, "")]));
    // Act
    let ran = home.run(
        &[
            "--json",
            "setup",
            "--docker",
            "--sdk",
            &shown(&linux),
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        first_args(&home),
        docker_steps(&["version", "image", "run", "run"])
    );
    let ran_commands = home.runner.ran();
    let canonical = std::fs::canonicalize(&linux).unwrap();
    assert!(
        ran_commands[2].args.contains(&format!(
            "type=bind,source={},target=/from,readonly",
            shown(&canonical)
        )),
        "{:?}",
        ran_commands[2]
    );
    assert_eq!(stdin_json(&ran_commands[3])["source"], "copy");
    assert_eq!(ran.json()["copied"], shown(&canonical));
    assert!(!config_file(&home).exists());
}

#[test]
fn setup_docker_sdk_dry_run_runs_only_inspections_when_copying() {
    // Arrange
    let (home, project) = home();
    let linux = linux_sdk(&home, "linux-sdk");
    let home = home.with_runner(docker_answers(&[(0, &recipe())]));
    // Act
    let ran = home.run(
        &[
            "setup",
            "--docker",
            "--sdk",
            &shown(&linux),
            "--dry-run",
            "--project",
            &shown(&project),
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(first_args(&home), docker_steps(&["version", "image"]));
    assert!(
        ran.out.contains("into the SDK pack droidless-sdk."),
        "{}",
        ran.out
    );
}

#[test]
fn setup_docker_is_a_usage_error_when_given_download_and_sdk() {
    // Arrange
    let (home, project) = home();
    // Act
    let ran = home.run(
        &[
            "setup",
            "--docker",
            "--download",
            "--sdk",
            "/sdk",
            "--project",
            &shown(&project),
        ],
        true,
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(home.runner.ran().is_empty());
}

// D12: on Linux arm64, every form of `setup --docker` checks that Docker runs amd64 programs
// before it builds an image or runs a container.

/// D12's error on a Linux system whose Docker cannot run amd64 programs.
const BINFMT: &str = "[run] this system's docker cannot run linux/amd64 programs (exec format \
                      error) — install amd64 emulation for docker with binfmt (docker run \
                      --privileged --rm tonistiigi/binfmt --install amd64), then run it again";

/// A container that cannot start its amd64 program.
fn exec_format_error(status: i32) -> Output {
    Output {
        status,
        stdout: Default::default(),
        stderr: b"exec /usr/bin/true: exec format error\n".to_vec().into(),
    }
}

/// The home's seams on Linux arm64.
fn on_linux_arm64(home: &Home) -> crate::context::Seams {
    let mut seams = home.seams();
    seams.platform = Platform {
        os: Os::Linux,
        arch: Arch::Aarch64,
    };
    seams
}

/// The check that Docker runs amd64 programs: the one command that runs `true`.
fn probe(home: &Home) -> droidless_core::Command {
    let probes: Vec<_> = home
        .runner
        .ran()
        .into_iter()
        .filter(|command| command.args.last().map(String::as_str) == Some("true"))
        .collect();
    assert_eq!(probes.len(), 1);
    probes[0].clone()
}

/// The `--pull` of the check that Docker runs amd64 programs.
fn probe_pull(home: &Home) -> String {
    let probe = probe(home);
    let at = probe.args.iter().position(|arg| arg == "--pull").unwrap();
    probe.args[at + 1].clone()
}

#[test]
fn setup_docker_image_only_names_binfmt_before_building_when_a_fresh_arm64_host_lacks_it() {
    // Arrange
    let (home, project) = home();
    let home = home.with_runner(
        ScriptedProcessRunner::new()
            .then(answered(0, "linux\n"))
            .then(exec_format_error(255))
            .then(answered(1, ""))
            .then(answered(1, "")),
    );
    // Act
    let ran = home.run_seams(
        &[
            "setup",
            "--docker",
            "--image-only",
            "--project",
            &shown(&project),
        ],
        false,
        "",
        on_linux_arm64(&home),
    );
    // Assert
    assert_eq!(ran.code, 2, "{}", ran.messages);
    assert!(ran.messages.contains(BINFMT), "{}", ran.messages);
    assert_eq!(first_args(&home), docker_steps(&["version", "run"]));
    assert_eq!(probe_pull(&home), "missing");
}

#[test]
fn setup_docker_report_names_binfmt_not_a_refill_when_amd64_emulation_is_gone() {
    // Arrange
    let (home, project) = home();
    let home = home.with_runner(
        ScriptedProcessRunner::new()
            .then(answered(0, "linux\n"))
            .then(answered(0, &recipe()))
            .then(exec_format_error(255))
            .then(answered(0, "[]"))
            .then(exec_format_error(1)),
    );
    // Act
    let ran = home.run_seams(
        &["setup", "--docker", "--project", &shown(&project)],
        false,
        "",
        on_linux_arm64(&home),
    );
    // Assert
    assert_eq!(ran.code, 2, "{}", ran.messages);
    assert!(ran.messages.contains(BINFMT), "{}", ran.messages);
    assert!(!ran.out.contains("--download"), "{}", ran.out);
    assert_eq!(
        first_args(&home),
        docker_steps(&["version", "image", "run"])
    );
    // The report pulls nothing.
    assert_eq!(probe_pull(&home), "never");
}

#[test]
fn setup_docker_report_probes_with_droidless_image_when_it_is_here() {
    // Arrange
    let (home, project) = home();
    let manifest = pack_manifest(&["cmdline-tools;latest", NEEDED[1]]);
    let home = home.with_runner(
        ScriptedProcessRunner::new()
            .then(answered(0, "linux\n"))
            .then(answered(0, &recipe()))
            .then(answered(0, ""))
            .then(answered(0, "[]"))
            .then(answered(0, &manifest)),
    );
    // Act
    let ran = home.run_seams(
        &["setup", "--docker", "--project", &shown(&project)],
        false,
        "",
        on_linux_arm64(&home),
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        first_args(&home),
        docker_steps(&["version", "image", "run", "volume", "run"])
    );
    let probe = probe(&home);
    assert!(probe.args.contains(&own_tag(17)), "{:?}", probe.args);
    assert!(
        !probe.args.iter().any(|arg| arg.contains("eclipse-temurin")),
        "{:?}",
        probe.args
    );
    assert_eq!(probe_pull(&home), "never");
}

#[test]
fn setup_docker_download_names_binfmt_before_any_container_when_arm64_lacks_it() {
    // Arrange
    let (home, project) = home();
    let home = home.with_runner(
        ScriptedProcessRunner::new()
            .then(answered(0, "linux\n"))
            .then(exec_format_error(255))
            .then(answered(0, &recipe()))
            .then(answered(0, "[]"))
            .then(exec_format_error(1)),
    );
    // Act
    let ran = home.run_seams(
        &[
            "setup",
            "--docker",
            "--download",
            "--accept-licenses",
            "--project",
            &shown(&project),
        ],
        false,
        "",
        on_linux_arm64(&home),
    );
    // Assert
    assert_eq!(ran.code, 2, "{}", ran.messages);
    assert!(ran.messages.contains(BINFMT), "{}", ran.messages);
    assert_eq!(first_args(&home), docker_steps(&["version", "run"]));
    assert!(home.transport.sent().is_empty());
}

#[test]
fn setup_docker_sdk_names_binfmt_before_any_container_when_arm64_lacks_it() {
    // Arrange
    let (home, project) = home();
    let linux = linux_sdk(&home, "linux-sdk");
    let home = home.with_runner(
        ScriptedProcessRunner::new()
            .then(answered(0, "linux\n"))
            .then(exec_format_error(255))
            .then(answered(0, &recipe()))
            .then(answered(1, "")),
    );
    // Act
    let ran = home.run_seams(
        &[
            "setup",
            "--docker",
            "--sdk",
            &shown(&linux),
            "--project",
            &shown(&project),
        ],
        false,
        "",
        on_linux_arm64(&home),
    );
    // Assert
    assert_eq!(ran.code, 2, "{}", ran.messages);
    assert!(ran.messages.contains(BINFMT), "{}", ran.messages);
    assert_eq!(first_args(&home), docker_steps(&["version", "run"]));
}

#[test]
fn setup_docker_is_exit_2_naming_wsl_before_running_docker_when_the_host_is_windows() {
    // Arrange
    let (home, project) = home();
    let home = home.with_runner(docker_answers(&[]));
    let mut seams = home.seams();
    seams.platform = Platform {
        os: Os::Windows,
        arch: Arch::X86_64,
    };
    // Act
    let ran = home.run_seams(
        &["setup", "--docker", "--project", &shown(&project)],
        false,
        "",
        seams,
    );
    // Assert
    assert_eq!(ran.code, 2, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[run] --docker runs on Linux and macOS — run droidless in WSL, or leave out --docker"
        ),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
}

/// `<home>/project` made a Tauri project without a JavaScript side, its Gradle project not made.
fn tauri(home: &Home) -> PathBuf {
    home.project(&[
        ("droidless.yml", b"type: tauri\n"),
        ("src-tauri/Cargo.toml", b"[package]\nname = \"app\"\n"),
    ])
}

#[test]
fn setup_reports_cargo_tauri_when_the_type_is_tauri_without_the_npm_cli() {
    // Arrange
    let (home, _) = home();
    let android = sdk(&home, "android", &NEEDED);
    let runner = ScriptedProcessRunner::new()
        .then(answered(0, "tauri-cli 2.13.0\n"))
        .then(answered(
            0,
            "aarch64-linux-android\narmv7-linux-androideabi\ni686-linux-android\n\
             x86_64-linux-android\n",
        ));
    let home = home
        .with_env("ANDROID_HOME", &shown(&android))
        .with_runner(runner);
    let project = tauri(&home);
    // Act
    let ran = home.run(&["--json", "setup", "--project", &shown(&project)], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json()["tools"],
        serde_json::json!([
            {"name": "cargo tauri", "found": true, "version": "tauri-cli 2.13.0", "fix": null},
            {"name": "rust targets", "found": true, "version": null, "fix": null},
        ])
    );
}

#[test]
fn setup_is_not_ready_naming_the_tauri_cli_when_neither_cli_is_installed() {
    // Arrange
    let (home, _) = home();
    let android = sdk(&home, "android", &NEEDED);
    let home = home
        .with_env("ANDROID_HOME", &shown(&android))
        .with_runner(ScriptedProcessRunner::new().then(answered(101, "")));
    let project = tauri(&home);
    // Act
    let ran = home.run(&["--json", "setup", "--project", &shown(&project)], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(
        json["tools"],
        serde_json::json!([{
            "name": "cargo tauri",
            "found": false,
            "version": null,
            "fix": "add @tauri-apps/cli to devDependencies, or run cargo install tauri-cli --locked",
        }])
    );
    assert_eq!(json["ready"], false);
}

#[test]
fn setup_reports_cargo_ndk_and_the_targets_of_cargo_abis_when_the_type_is_cargo() {
    // Arrange
    let (home, _) = home();
    let android = sdk(&home, "android", &NEEDED);
    let runner = ScriptedProcessRunner::new()
        .then(answered(0, "cargo-ndk 4.1.2\n"))
        .then(answered(0, "aarch64-linux-android\nx86_64-linux-android\n"));
    let home = home
        .with_env("ANDROID_HOME", &shown(&android))
        .with_runner(runner);
    let project = home.project(&[
        (
            "droidless.yml",
            b"type: cargo\ncargo:\n  abis: [arm64-v8a, x86]\n",
        ),
        ("Cargo.toml", b"[package]\nname = \"game\"\n"),
    ]);
    // Act
    let ran = home.run(&["--json", "setup", "--project", &shown(&project)], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(
        json["tools"],
        serde_json::json!([
            {"name": "cargo-ndk", "found": true, "version": "cargo-ndk 4.1.2", "fix": null},
            {"name": "rust targets", "found": false, "version": null,
             "fix": "run rustup target add i686-linux-android"},
        ])
    );
    assert_eq!(json["ready"], false);
}

/// The four targets Tauri builds, as `rustup target list --installed` prints them.
const TAURI_TARGETS: &str =
    "aarch64-linux-android\narmv7-linux-androideabi\ni686-linux-android\nx86_64-linux-android\n";

#[test]
fn setup_asks_the_source_and_no_missing_directory_when_a_tauri_overlay_was_never_prepared() {
    // Arrange
    let (home, _) = home();
    let runner = ScriptedProcessRunner::new()
        .then(answered(0, "v24.11.1\n"))
        .then(answered(0, TAURI_TARGETS));
    let android = sdk_with_ndk(&home);
    let home = home
        .with_env("ANDROID_HOME", &shown(&android))
        .with_runner(runner);
    home.project(&[
        (
            "package.json",
            br#"{"devDependencies": {"@tauri-apps/cli": "2.9.0"}}"#,
        ),
        ("package-lock.json", b"{}\n"),
        ("src-tauri/Cargo.toml", b"[package]\nname = \"app\"\n"),
    ]);
    let overlay = home.overlay("tauri", "type: tauri\nsource: ../project\n", &[]);
    // Act
    let ran = home.run(&["--json", "setup", "--config", &shown(&overlay)], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["ready"], true, "{}", ran.messages);
    assert_eq!(
        ran.json()["tools"],
        serde_json::json!([
            {"name": "node", "found": true, "version": "v24.11.1", "fix": null},
            {"name": "@tauri-apps/cli", "found": true, "version": null, "fix": null},
            {"name": "rust targets", "found": true, "version": null, "fix": null},
        ])
    );
    assert_eq!(home.missing_cwds(), Vec::<PathBuf>::new());
    assert!(!home.work_copy("tauri").exists());
}

#[test]
fn setup_asks_no_missing_directory_when_a_cargo_overlay_was_never_prepared() {
    // Arrange
    let (home, _) = home();
    let runner = ScriptedProcessRunner::new()
        .then(answered(0, "cargo-ndk 4.1.2\n"))
        .then(answered(0, TAURI_TARGETS));
    let android = sdk_with_ndk(&home);
    let home = home
        .with_env("ANDROID_HOME", &shown(&android))
        .with_runner(runner);
    home.project(&[("Cargo.toml", b"[package]\nname = \"game\"\n")]);
    let overlay = home.overlay(
        "game",
        "type: cargo\nsource: ../project\npackage: com.example.game\n",
        &[],
    );
    // Act
    let ran = home.run(&["--json", "setup", "--config", &shown(&overlay)], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["ready"], true, "{}", ran.messages);
    assert_eq!(
        ran.json()["tools"],
        serde_json::json!([
            {"name": "cargo-ndk", "found": true, "version": "cargo-ndk 4.1.2", "fix": null},
            {"name": "rust targets", "found": true, "version": null, "fix": null},
        ])
    );
    assert_eq!(home.missing_cwds(), Vec::<PathBuf>::new());
    assert!(!home.work_copy("game").exists());
}

#[test]
fn setup_keeps_the_upload_key_from_the_tool_probes_when_the_type_is_cargo() {
    // Arrange
    let (home, _) = home();
    let runner = ScriptedProcessRunner::new()
        .then(answered(0, "cargo-ndk 4.1.2\n"))
        .then(answered(0, TAURI_TARGETS));
    let home = home
        .with_runner(runner)
        .with_env("MY_KEY", "a2V5c3RvcmU=")
        .with_env("MY_KEY_PASSWORD", "hunter2");
    let project = home.project(&[
        (
            "droidless.yml",
            b"type: cargo\nsigning:\n  uploadKey: MY_KEY\n",
        ),
        ("Cargo.toml", b"[package]\nname = \"game\"\n"),
    ]);
    // Act
    let ran = home.run(&["--json", "setup", "--project", &shown(&project)], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let commands = home.runner.ran();
    assert_eq!(commands.len(), 2);
    for command in &commands {
        let names: Vec<String> = child_env(&home.env, command)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert!(
            !names.iter().any(|name| name.starts_with("MY_KEY")),
            "{names:?}"
        );
    }
}
