use std::path::{Path, PathBuf};

use droidless_core::{Arch, Os, Output, Platform, Streams, UserConfig, child_env};
use droidless_sdk::tools_download;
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
    let base = droidless_core::image_base(Some(major)).unwrap();
    droidless_sdk::Docker::image_tag(env!("CARGO_PKG_VERSION"), major, &base)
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

#[test]
fn setup_docker_is_a_usage_error_naming_image_only_when_given_alone() {
    // Arrange
    let (home, project) = home();
    // Act
    let ran = home.run(&["setup", "--docker", "--project", &shown(&project)], false);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("— pass --image-only to build droidless's image alone"),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
}
