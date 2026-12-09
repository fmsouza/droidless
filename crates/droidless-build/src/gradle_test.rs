use std::path::{Path, PathBuf};

use droidless_artifact::read_bundle;
use droidless_core::{Env, Stage, child_env, fs};
use droidless_sdk::{Jdk, JdkSource, Sdk, SdkSource};
use droidless_testkit::{BundleFixture, ManifestFixture, x509_certificate};

use super::*;

fn sdk() -> Sdk {
    Sdk {
        path: "/sdk".into(),
        source: SdkSource::Flag,
    }
}

fn jdk() -> Jdk {
    Jdk {
        home: "/jdk".into(),
        major: 17,
        version: "17.0.9".to_owned(),
        source: JdkSource::Flag,
    }
}

fn wrapper(project: &Path) {
    let name = if cfg!(windows) {
        "gradlew.bat"
    } else {
        "gradlew"
    };
    std::fs::write(project.join(name), b"#!/bin/sh\n").unwrap();
}

fn build<'a>(
    project: &'a Path,
    sdk: &'a Sdk,
    jdk: &'a Jdk,
    init: &'a Path,
    scrub: Vec<String>,
) -> GradleBuild<'a> {
    GradleBuild {
        project,
        module: "app",
        variant: "release",
        sdk,
        jdk,
        init_script: init,
        scrub,
        env: &[],
    }
}

fn manifest(code: u32, name: &str) -> ManifestFixture {
    ManifestFixture {
        version_code: code,
        version_name: name.to_owned(),
        ..ManifestFixture::default()
    }
}

fn written(dir: &Path, fixture: &BundleFixture) -> droidless_artifact::BundleInfo {
    let path = dir.join("app.aab");
    fixture.write(&path).unwrap();
    read_bundle(&path).unwrap()
}

fn unsigned(code: u32, name: &str) -> BundleFixture {
    BundleFixture::new().manifest("base", &manifest(code, name))
}

#[test]
fn bundle_task_capitalises_the_variant_when_it_is_lower_case() {
    // Arrange / Act
    let task = bundle_task("app", "release").unwrap();
    // Assert
    assert_eq!(task, ":app:bundleRelease");
}

#[test]
fn bundle_task_names_a_nested_module_and_a_flavoured_variant_when_given_them() {
    // Arrange / Act
    let task = bundle_task(":a:b", "freeRelease").unwrap();
    // Assert
    assert_eq!(task, ":a:b:bundleFreeRelease");
}

#[test]
fn bundle_task_is_exit_10_when_the_module_has_a_space() {
    // Arrange / Act
    let error = bundle_task("my app", "release").unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
}

#[test]
fn bundle_task_is_exit_10_when_the_module_climbs_out_of_the_project() {
    // Arrange / Act
    let error = bundle_task("..", "release").unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
}

#[test]
fn bundle_task_is_exit_10_when_the_variant_is_empty() {
    // Arrange / Act
    let error = bundle_task("app", "").unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
}

#[test]
fn gradle_command_sets_both_sdk_variables_and_java_home_when_given_an_sdk_and_jdk() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    wrapper(project.path());
    let (sdk, jdk) = (sdk(), jdk());
    let init = project.path().join("droidless.init.gradle");
    // Act
    let command = gradle_command(&build(project.path(), &sdk, &jdk, &init, Vec::new())).unwrap();
    // Assert
    let real = fs::canonicalize(project.path()).unwrap();
    let wrapper_name = if cfg!(windows) {
        "gradlew.bat"
    } else {
        "gradlew"
    };
    assert_eq!(command.program, real.join(wrapper_name).to_string_lossy());
    assert_eq!(
        command.args,
        [
            "--init-script",
            init.to_str().unwrap(),
            "--console=plain",
            "-Pandroid.builder.sdkDownload=false",
            ":app:bundleRelease"
        ]
    );
    assert_eq!(command.cwd.as_deref(), Some(real.as_path()));
    assert_eq!(command.streams, droidless_core::Streams::Stderr);
    assert_eq!(command.timeout, None);
    let env = child_env(&Env::from_pairs([("PATH", "/bin")]), &command);
    let get = |name: &str| env.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str());
    assert_eq!(get("ANDROID_HOME"), Some("/sdk"));
    assert_eq!(get("ANDROID_SDK_ROOT"), Some("/sdk"));
    assert_eq!(get("JAVA_HOME"), Some("/jdk"));
}

#[test]
fn gradle_command_carries_the_project_env_when_it_names_variables() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    wrapper(project.path());
    let (sdk, jdk) = (sdk(), jdk());
    let init = project.path().join("droidless.init.gradle");
    let env = vec![("SENTRY_DISABLE_AUTO_UPLOAD".to_owned(), "true".to_owned())];
    let mut build = build(project.path(), &sdk, &jdk, &init, Vec::new());
    build.env = &env;
    // Act
    let command = gradle_command(&build).unwrap();
    // Assert
    let seen = child_env(&Env::from_pairs([("PATH", "/bin")]), &command);
    let get = |name: &str| {
        seen.iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    };
    assert_eq!(get("SENTRY_DISABLE_AUTO_UPLOAD"), Some("true"));
    assert_eq!(get("JAVA_HOME"), Some("/jdk"));
}

#[test]
fn gradle_command_keeps_droidlesss_own_variables_when_env_names_one_anyway() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    wrapper(project.path());
    let (sdk, jdk) = (sdk(), jdk());
    let init = project.path().join("droidless.init.gradle");
    let env = vec![("JAVA_HOME".to_owned(), "/elsewhere".to_owned())];
    let mut build = build(project.path(), &sdk, &jdk, &init, Vec::new());
    build.env = &env;
    // Act
    let command = gradle_command(&build).unwrap();
    // Assert
    let seen = child_env(&Env::from_pairs([("PATH", "/bin")]), &command);
    let homes: Vec<&str> = seen
        .iter()
        .filter(|(k, _)| k == "JAVA_HOME")
        .map(|(_, v)| v.as_str())
        .collect();
    assert_eq!(homes, ["/jdk"]);
}

#[test]
fn gradle_command_scrubs_the_upload_key_names_when_signing_names_a_custom_entry() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    wrapper(project.path());
    let (sdk, jdk) = (sdk(), jdk());
    let init = project.path().join("droidless.init.gradle");
    let scrub = vec!["MY_KEY".to_owned(), "MY_KEY_PASSWORD".to_owned()];
    // Act
    let command = gradle_command(&build(project.path(), &sdk, &jdk, &init, scrub)).unwrap();
    // Assert
    let parent = Env::from_pairs([
        ("MY_KEY", "keystore"),
        ("MY_KEY_PASSWORD", "hunter2"),
        ("MY_KEY_FILE", "/k"),
        ("DROIDLESS_UPLOAD_KEYSTORE", "x"),
        ("PATH", "/bin"),
    ]);
    let env = child_env(&parent, &command);
    let names: Vec<&str> = env.iter().map(|(k, _)| k.as_str()).collect();
    assert!(!names.contains(&"MY_KEY"));
    assert!(!names.contains(&"MY_KEY_PASSWORD"));
    assert!(!names.contains(&"MY_KEY_FILE"));
    assert!(!names.contains(&"DROIDLESS_UPLOAD_KEYSTORE"));
    assert!(names.contains(&"ANDROID_HOME"));
    assert!(names.contains(&"PATH"));
}

#[test]
fn gradle_command_is_exit_12_when_there_is_no_wrapper() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    let (sdk, jdk) = (sdk(), jdk());
    let init = project.path().join("droidless.init.gradle");
    // Act
    let error = gradle_command(&build(project.path(), &sdk, &jdk, &init, Vec::new())).unwrap_err();
    // Assert
    let real = fs::canonicalize(project.path()).unwrap();
    assert_eq!(error.stage(), Stage::Build);
    assert_eq!(
        error.to_string(),
        format!(
            "[build] {} has no Gradle wrapper (gradlew) — add one with gradle wrapper",
            real.display()
        )
    );
}

#[test]
fn gradle_failed_names_the_exit_status_when_gradle_fails() {
    // Arrange / Act
    let error = gradle_failed(3);
    // Assert
    assert_eq!(error.stage(), Stage::Build);
    assert_eq!(
        error.to_string(),
        "[build] gradle failed with exit 3 — read its output above, fix the build, then run droidless run --from build"
    );
}

#[test]
fn find_output_returns_the_bundle_when_gradle_wrote_one() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    let dir = project.path().join("a/b/build/outputs/bundle/release");
    fs::create_dirs(&dir).unwrap();
    std::fs::write(dir.join("b-release.aab"), b"x").unwrap();
    // Act
    let found = find_output(project.path(), ":a:b", "release").unwrap();
    // Assert
    assert_eq!(found, dir.join("b-release.aab"));
}

#[test]
fn find_output_is_exit_12_when_gradle_wrote_two_bundles() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    let dir = ["app", "build", "outputs", "bundle", "release"]
        .iter()
        .fold(project.path().to_path_buf(), |path, part| path.join(part));
    fs::create_dirs(&dir).unwrap();
    std::fs::write(dir.join("one.aab"), b"x").unwrap();
    std::fs::write(dir.join("two.aab"), b"x").unwrap();
    // Act
    let error = find_output(project.path(), "app", "release").unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Build);
    assert_eq!(
        error.to_string(),
        format!(
            "[build] gradle wrote 2 bundles in {0} — check gradle.module and gradle.variant in droidless.yml, or remove {0} and build again",
            dir.display()
        )
    );
}

#[test]
fn find_output_is_exit_12_when_gradle_wrote_none() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    // Act
    let error = find_output(project.path(), "app", "release").unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Build);
    assert!(error.to_string().contains("gradle wrote 0 bundles in"));
}

#[test]
fn verify_built_succeeds_when_code_and_name_match_and_the_bundle_is_unsigned() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let info = written(dir.path(), &unsigned(42, "1.2.3"));
    // Act
    let with_name = verify_built(&info, "app", 42, Some("1.2.3"));
    let without_name = verify_built(&info, "app", 42, None);
    // Assert
    assert!(with_name.is_ok());
    assert!(without_name.is_ok());
}

#[test]
fn verify_built_is_exit_12_when_the_code_differs() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let info = written(dir.path(), &unsigned(1, "1.2.3"));
    // Act
    let error = verify_built(&info, "app", 42, None).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Build);
    assert_eq!(
        error.to_string(),
        "[build] the bundle Gradle wrote has version code 1, not 42; droidless's init script did not take effect — check that app applies com.android.application, and report this"
    );
}

#[test]
fn verify_built_is_exit_12_when_the_name_differs() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let info = written(dir.path(), &unsigned(42, "0.9"));
    // Act
    let error = verify_built(&info, "app", 42, Some("1.2.3")).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Build);
    assert!(error.to_string().contains("version name 0.9, not 1.2.3"));
}

#[test]
fn verify_built_is_exit_12_when_the_bundle_is_signed() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let certificate =
        x509_certificate(droidless_testkit::KeyAlgorithm::Rsa, "2052-04-17T12:00:00Z");
    let info = written(dir.path(), &unsigned(42, "1.2.3").signed(&certificate));
    // Act
    let error = verify_built(&info, "app", 42, Some("1.2.3")).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Build);
    assert_eq!(
        error.to_string(),
        "[build] the bundle Gradle wrote is signed although droidless switched signing off — remove android.injected.signing.* from gradle.properties or the build's own signing step"
    );
}

#[test]
fn gradle_command_uses_absolute_paths_when_the_project_is_relative() {
    // Arrange
    let project = tempfile::tempdir_in(".").unwrap();
    wrapper(project.path());
    let relative = Path::new(project.path().file_name().unwrap());
    let (sdk, jdk) = (sdk(), jdk());
    let init = fs::canonicalize(project.path())
        .unwrap()
        .join("droidless.init.gradle");
    // Act
    let command = gradle_command(&build(relative, &sdk, &jdk, &init, Vec::new())).unwrap();
    // Assert
    assert!(Path::new(&command.program).is_absolute());
    assert!(Path::new(&command.args[1]).is_absolute());
    assert!(command.cwd.as_deref().is_some_and(Path::is_absolute));
}

#[test]
fn gradle_command_is_an_error_when_the_init_script_path_is_relative() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    wrapper(project.path());
    let (sdk, jdk) = (sdk(), jdk());
    // Act
    let error = gradle_command(&build(
        project.path(),
        &sdk,
        &jdk,
        Path::new("droidless.init.gradle"),
        Vec::new(),
    ))
    .unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Run);
}

#[test]
fn clear_bundles_removes_the_aab_files_and_keeps_other_files_when_the_directory_holds_both() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    let dir = project.path().join("app/build/outputs/bundle/release");
    fs::create_dirs(&dir).unwrap();
    std::fs::write(dir.join("other.aab"), b"x").unwrap();
    std::fs::write(dir.join("app-release.aab"), b"x").unwrap();
    std::fs::write(dir.join("notes.txt"), b"x").unwrap();
    // Act
    clear_bundles(project.path(), "app", "release").unwrap();
    // Assert
    assert_eq!(fs::list(&dir).unwrap(), vec![dir.join("notes.txt")]);
}

#[test]
fn clear_bundles_succeeds_when_there_is_no_output_directory() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    // Act
    let result = clear_bundles(project.path(), "app", "release");
    // Assert
    assert!(result.is_ok());
}

#[test]
fn clear_bundles_is_exit_10_when_the_module_climbs_out_of_the_project() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    // Act
    let error = clear_bundles(project.path(), "..", "release").unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
}

#[test]
#[cfg(unix)]
fn clear_bundles_is_exit_12_and_removes_nothing_when_the_directory_is_a_symlink() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    std::fs::write(elsewhere.path().join("keep.aab"), b"x").unwrap();
    let parent = project.path().join("app/build/outputs/bundle");
    fs::create_dirs(&parent).unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), parent.join("release")).unwrap();
    // Act
    let error = clear_bundles(project.path(), "app", "release").unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Build);
    assert!(elsewhere.path().join("keep.aab").exists());
}

fn write_debug_files(project: &Path) -> (PathBuf, PathBuf) {
    let mapping = project.join("app/build/outputs/mapping/release/mapping.txt");
    let symbols =
        project.join("app/build/outputs/native-debug-symbols/release/native-debug-symbols.zip");
    for file in [&mapping, &symbols] {
        fs::create_dirs(file.parent().unwrap()).unwrap();
        std::fs::write(file, b"x").unwrap();
    }
    (mapping, symbols)
}

#[test]
fn find_debug_files_finds_both_when_gradle_wrote_both() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    let (mapping, symbols) = write_debug_files(project.path());
    // Act
    let found = find_debug_files(project.path(), "app", "release").unwrap();
    // Assert
    assert_eq!(found.mapping, Some(mapping));
    assert_eq!(found.native_symbols, Some(symbols));
}

#[test]
fn find_debug_files_finds_nothing_when_gradle_wrote_neither() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    // Act
    let found = find_debug_files(project.path(), "app", "release").unwrap();
    // Assert
    assert_eq!(found, DebugFiles::default());
}

#[test]
fn clear_debug_files_removes_both_files_when_an_earlier_build_left_them() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    write_debug_files(project.path());
    // Act
    clear_debug_files(project.path(), "app", "release").unwrap();
    // Assert
    let found = find_debug_files(project.path(), "app", "release").unwrap();
    assert_eq!(found, DebugFiles::default());
}

#[test]
fn clear_debug_files_is_exit_10_when_the_module_climbs_out_of_the_project() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    // Act
    let error = clear_debug_files(project.path(), "..", "release").unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
}
