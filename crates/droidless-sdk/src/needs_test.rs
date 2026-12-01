use std::path::Path;

use droidless_core::{SdkPins, Stage, fs};
use droidless_testkit::fake_sdk;
use tempfile::TempDir;

use super::*;

fn pins() -> SdkPins {
    SdkPins {
        platform: 36,
        build_tools: "36.0.0".to_owned(),
        ndk: "30.0.1".to_owned(),
        cmdline_tools_build: "1".to_owned(),
        cmdline_tools_mb: 1,
        cmdline_tools_sha256_linux: String::new(),
        cmdline_tools_sha256_mac_x86_64: String::new(),
        cmdline_tools_sha256_mac_arm64: String::new(),
        jdk_min: 17,
    }
}

fn project(file: &str, text: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let module = dir.path().join("app");
    fs::create_dirs(&module).unwrap();
    fs::create_file(&module.join(file), text.as_bytes()).unwrap();
    dir
}

fn needs(dir: &TempDir) -> Needs {
    project_needs(dir.path(), "app", &pins()).unwrap()
}

#[test]
fn project_needs_reads_compile_sdk_when_kotlin_dsl_assigns_it() {
    // Arrange
    let dir = project(
        "build.gradle.kts",
        "android {\n    compileSdk = 35\n    buildToolsVersion = \"35.0.1\"\n}\n",
    );

    // Act
    let found = needs(&dir);

    // Assert
    assert_eq!(found.platform, 35);
    assert_eq!(found.build_tools, "35.0.1");
    assert_eq!(found.ndk, None);
    assert!(found.defaults.is_empty());
}

#[test]
fn project_needs_reads_the_agp9_release_form_when_compile_sdk_is_a_block() {
    // Arrange
    let dir = project(
        "build.gradle.kts",
        "android { compileSdk { version = release(36) { minorApiLevel = 1 } } }",
    );

    // Act
    let found = needs(&dir);

    // Assert
    assert_eq!(found.platform, 36);
    assert!(!found.defaults.iter().any(|m| m.contains("compileSdk")));
}

#[test]
fn project_needs_reads_groovy_compile_sdk_version_when_spaced() {
    // Arrange
    let dir = project(
        "build.gradle",
        "android {\n  compileSdkVersion   34\n  buildToolsVersion '34.0.0'\n}",
    );

    // Act
    let found = needs(&dir);

    // Assert
    assert_eq!(found.platform, 34);
    assert_eq!(found.build_tools, "34.0.0");
}

#[test]
fn project_needs_ignores_a_value_in_a_comment_when_scanning() {
    // Arrange
    let dir = project(
        "build.gradle.kts",
        "// compileSdk = 20\n/* compileSdk = 21\n ndkVersion = \"1\" */\nandroid {\n  compileSdk = 33 // not 22\n  val url = \"http://example.com\"\n  buildToolsVersion = \"33.0.2\"\n}",
    );

    // Act
    let found = needs(&dir);

    // Assert
    assert_eq!(found.platform, 33);
    assert_eq!(found.build_tools, "33.0.2");
    assert_eq!(found.ndk, None);
}

#[test]
fn project_needs_falls_back_to_the_pin_with_a_message_when_compile_sdk_is_a_variable() {
    // Arrange
    let dir = project(
        "build.gradle.kts",
        "android { compileSdk = libs.versions.compileSdk.get().toInt() }",
    );

    // Act
    let found = needs(&dir);

    // Assert
    assert_eq!(found.platform, 36);
    assert_eq!(
        found.defaults,
        vec![
            "droidless could not read compileSdk from app/build.gradle.kts; it installs platforms;android-36, its pinned default"
                .to_owned()
        ]
    );
}

#[test]
fn project_needs_asks_for_the_ndk_when_src_main_cpp_exists() {
    // Arrange
    let dir = project("build.gradle", "android { compileSdkVersion 35 }");
    fs::create_dirs(&dir.path().join("app").join("src").join("main").join("cpp")).unwrap();

    // Act
    let found = needs(&dir);

    // Assert
    assert_eq!(found.ndk.as_deref(), Some("30.0.1"));
}

#[test]
fn project_needs_reads_ndk_version_when_external_native_build_is_present() {
    // Arrange
    let dir = project(
        "build.gradle",
        "android { compileSdkVersion 35\n ndkVersion \"27.1.2\"\n externalNativeBuild { cmake {} } }",
    );

    // Act
    let found = needs(&dir);

    // Assert
    assert_eq!(found.ndk.as_deref(), Some("27.1.2"));
}

#[test]
fn project_needs_fails_in_config_when_the_module_has_no_build_file() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();

    // Act
    let error = project_needs(dir.path(), "app", &pins()).unwrap_err();

    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(
        error
            .cause()
            .contains("app has no build.gradle or build.gradle.kts")
    );
}

#[test]
fn missing_lists_only_absent_packages_when_some_are_installed() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    fake_sdk(dir.path(), &["platforms;android-35", "build-tools;36.0.0"]).unwrap();
    let wanted = Needs {
        platform: 35,
        build_tools: "36.0.0".to_owned(),
        ndk: Some("30.0.1".to_owned()),
        defaults: Vec::new(),
    };
    let have = installed(dir.path()).unwrap();

    // Act
    let absent = missing(&wanted, &have);

    // Assert
    assert_eq!(absent, vec!["ndk;30.0.1".to_owned()]);
}

#[test]
fn missing_lists_everything_in_order_when_the_sdk_is_empty() {
    // Arrange
    let wanted = Needs {
        platform: 35,
        build_tools: "35.0.0".to_owned(),
        ndk: Some("27.0.0".to_owned()),
        defaults: Vec::new(),
    };

    // Act
    let absent = missing(&wanted, &Installed::default());

    // Assert
    assert_eq!(
        absent,
        vec![
            "platforms;android-35".to_owned(),
            "build-tools;35.0.0".to_owned(),
            "ndk;27.0.0".to_owned()
        ]
    );
}

#[test]
fn installed_reads_versions_from_directories_when_listing() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    fake_sdk(
        dir.path(),
        &[
            "platforms;android-34",
            "platforms;android-35",
            "platforms;android-35-ext5",
            "build-tools;34.0.0",
            "ndk;27.0.0",
            "cmdline-tools;latest;bin;sdkmanager",
        ],
    )
    .unwrap();

    // Act
    let found = installed(dir.path()).unwrap();

    // Assert
    assert_eq!(
        found.platforms.iter().copied().collect::<Vec<_>>(),
        [34, 35]
    );
    assert!(found.build_tools.contains("34.0.0"));
    assert!(found.ndk.contains("27.0.0"));
    assert!(found.cmdline_tools);
}

#[test]
fn installed_reports_nothing_when_the_directory_is_empty() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();

    // Act
    let found = installed(Path::new(dir.path())).unwrap();

    // Assert
    assert_eq!(found, Installed::default());
}

#[test]
fn from_ids_reads_each_kind_when_given_sdkmanager_ids() {
    // Arrange
    let ids = [
        "platforms;android-36",
        "build-tools;36.0.0",
        "ndk;30.0.1",
        "cmdline-tools;latest",
        "platform-tools",
        "platforms;android-x",
    ]
    .map(str::to_owned);
    // Act
    let have = Installed::from_ids(&ids);
    // Assert
    assert_eq!(have.platforms.into_iter().collect::<Vec<_>>(), [36]);
    assert_eq!(have.build_tools.into_iter().collect::<Vec<_>>(), ["36.0.0"]);
    assert_eq!(have.ndk.into_iter().collect::<Vec<_>>(), ["30.0.1"]);
    assert!(have.cmdline_tools);
}

#[test]
fn from_ids_has_no_tools_when_only_another_cmdline_tools_version_is_listed() {
    // Arrange
    let ids = ["cmdline-tools;19.0".to_owned()];
    // Act
    let have = Installed::from_ids(&ids);
    // Assert
    assert_eq!(have, Installed::default());
}
