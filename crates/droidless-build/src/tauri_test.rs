use std::path::{Path, PathBuf};

use droidless_core::{Env, Output, child_env};
use droidless_testkit::ScriptedProcessRunner;

use super::*;
use crate::{HostTools, JsManager, Tool, host_command};

/// Writes `text` to `dir`'s `name`, its parents made first.
fn write(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap()
}

fn js(root: &Path, tauri_cli: bool) -> JsProject {
    JsProject {
        root: root.to_path_buf(),
        manager: JsManager::Npm,
        expo: false,
        tauri_cli,
    }
}

fn status(status: i32) -> Output {
    Output {
        status,
        stdout: Vec::new().into(),
        stderr: Vec::new().into(),
    }
}

fn stem(program: &str) -> String {
    Path::new(program)
        .file_stem()
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

/// A Tauri app: `package.json`, its lockfile and `src-tauri/Cargo.toml`.
fn app(dir: &Path) {
    write(
        dir,
        "package.json",
        r#"{"devDependencies": {"@tauri-apps/cli": "^2"}}"#,
    );
    write(dir, "package-lock.json", "{}\n");
    write(dir, "src-tauri/Cargo.toml", "[package]\nname = \"app\"\n");
}

/// A step standing for the JS install, as `install_step` makes it.
fn install() -> Step {
    Step {
        what: "npm ci".to_owned(),
        tool: Tool {
            program: "npm".to_owned(),
            args: vec!["ci".to_owned()],
            dir: PathBuf::from("."),
            env: Vec::new(),
            capture: false,
        },
    }
}

fn cli() -> Vec<String> {
    vec!["/app/node_modules/.bin/tauri".to_owned()]
}

#[test]
fn tauri_targets_are_the_four_android_targets_when_tauri_builds_them_all() {
    // Arrange
    let wanted = [
        "aarch64-linux-android",
        "armv7-linux-androideabi",
        "i686-linux-android",
        "x86_64-linux-android",
    ];
    // Act
    let targets = TAURI_TARGETS;
    // Assert
    assert_eq!(targets, wanted);
}

#[test]
fn tauri_cli_uses_node_modules_bin_when_package_json_names_tauri_cli() {
    // Arrange
    let root = tempfile::tempdir().unwrap();
    let runner = ScriptedProcessRunner::new();
    // Act
    let cli = tauri_cli(&runner, Some(&js(root.path(), true)), false, root.path()).unwrap();
    // Assert
    assert_eq!(
        cli,
        [root
            .path()
            .join("node_modules")
            .join(".bin")
            .join("tauri")
            .to_string_lossy()
            .into_owned()]
    );
    assert!(runner.ran().is_empty());
}

#[test]
fn tauri_cli_falls_back_to_cargo_tauri_when_native_and_no_npm_cli() {
    // Arrange
    let root = tempfile::tempdir().unwrap();
    let runner = ScriptedProcessRunner::new().then(Output {
        status: 0,
        stdout: b"tauri-cli 2.13.0\n".to_vec().into(),
        stderr: Vec::new().into(),
    });
    // Act
    let cli = tauri_cli(&runner, Some(&js(root.path(), false)), false, root.path()).unwrap();
    // Assert
    assert_eq!(cli, ["cargo", "tauri"]);
    let ran = runner.ran();
    assert_eq!(ran.len(), 1);
    assert_eq!(stem(&ran[0].program), "cargo");
    assert_eq!(ran[0].args, ["tauri", "--version"]);
    assert_eq!(ran[0].cwd.as_deref(), Some(root.path()));
}

#[test]
fn tauri_cli_is_exit_19_naming_both_clis_when_cargo_tauri_does_not_answer() {
    // Arrange
    let root = tempfile::tempdir().unwrap();
    let runner = ScriptedProcessRunner::new().then(status(101));
    // Act
    let error = tauri_cli(&runner, None, false, root.path()).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        "[prepare] cargo tauri does not answer, and package.json names no @tauri-apps/cli — add \
         @tauri-apps/cli to devDependencies, or run cargo install tauri-cli --locked"
    );
}

#[test]
fn tauri_cli_is_exit_19_when_in_docker_and_no_npm_cli() {
    // Arrange
    let root = tempfile::tempdir().unwrap();
    let runner = ScriptedProcessRunner::new();
    // Act
    let error = tauri_cli(&runner, Some(&js(root.path(), false)), true, root.path()).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        "[prepare] droidless runs Tauri's CLI from node_modules in Docker — add @tauri-apps/cli \
         to devDependencies"
    );
    assert!(runner.ran().is_empty());
}

#[test]
fn tauri_steps_runs_init_when_gen_android_is_absent() {
    // Arrange
    let work = tempfile::tempdir().unwrap();
    let project = work.path().join("mobile");
    app(&project);
    // Act
    let steps = tauri_steps(
        &cli(),
        work.path(),
        &project,
        &["./icons.sh".to_owned()],
        Some(install()),
    )
    .unwrap();
    // Assert
    let what: Vec<&str> = steps.iter().map(|step| step.what.as_str()).collect();
    assert_eq!(
        what,
        ["npm ci", "prepare.run: ./icons.sh", "tauri android init"]
    );
    assert_eq!(steps[1].tool.dir, PathBuf::from("mobile"));
    let init = &steps[2].tool;
    assert_eq!(init.program, "/app/node_modules/.bin/tauri");
    assert_eq!(
        init.args,
        ["android", "init", "--ci", "--skip-targets-install"]
    );
    assert_eq!(init.dir, PathBuf::from("mobile"));
    assert!(!init.capture);
}

#[test]
fn tauri_steps_puts_cargo_tauris_subcommand_first_when_the_cli_is_cargo() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    app(project.path());
    let cli = ["cargo".to_owned(), "tauri".to_owned()];
    // Act
    let steps = tauri_steps(&cli, project.path(), project.path(), &[], None).unwrap();
    // Assert
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].tool.program, "cargo");
    assert_eq!(
        steps[0].tool.args,
        ["tauri", "android", "init", "--ci", "--skip-targets-install"]
    );
    assert_eq!(steps[0].tool.dir, PathBuf::from("."));
}

#[test]
fn tauri_steps_skips_init_when_gen_android_exists() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    app(project.path());
    write(
        project.path(),
        "src-tauri/gen/android/settings.gradle",
        "include ':app'\n",
    );
    // Act
    let steps = tauri_steps(&cli(), project.path(), project.path(), &[], Some(install())).unwrap();
    // Assert
    let what: Vec<&str> = steps.iter().map(|step| step.what.as_str()).collect();
    assert_eq!(what, ["npm ci"]);
}

#[test]
fn tauri_steps_is_exit_19_when_the_project_has_no_src_tauri() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    write(project.path(), "package.json", "{}");
    // Act
    let error = tauri_steps(&cli(), project.path(), project.path(), &[], None).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        format!(
            "[prepare] {} has no src-tauri — set type: tauri only for a Tauri project",
            project.path().display()
        )
    );
}

#[test]
fn write_gradle_home_writes_the_applier_into_init_d_when_the_home_is_new() {
    // Arrange
    let cache = tempfile::tempdir().unwrap();
    // Act
    let home = write_gradle_home(cache.path()).unwrap();
    // Assert
    assert_eq!(home, cache.path().join("gradle"));
    let applier =
        std::fs::read_to_string(home.join("init.d").join("droidless.init.gradle")).unwrap();
    assert_eq!(applier, GRADLE_INIT_APPLIER);
    assert!(applier.starts_with("// Written by droidless"), "{applier}");
    assert!(
        applier.contains(&format!("System.getenv('{GRADLE_INIT_VARIABLE}')")),
        "{applier}"
    );
    assert!(applier.contains("apply from: s"), "{applier}");
    assert_eq!(GRADLE_INIT_VARIABLE, "DROIDLESS_GRADLE_INIT");
}

#[test]
fn write_gradle_home_turns_off_sdk_downloads_when_it_writes_the_home() {
    // Arrange
    let cache = tempfile::tempdir().unwrap();
    // Act
    let home = write_gradle_home(cache.path()).unwrap();
    // Assert
    let properties = std::fs::read_to_string(home.join("gradle.properties")).unwrap();
    assert_eq!(properties, "android.builder.sdkDownload=false\n");
}

#[test]
fn write_gradle_home_rewrites_both_files_when_they_differ() {
    // Arrange
    let cache = tempfile::tempdir().unwrap();
    write(
        cache.path(),
        "gradle/init.d/droidless.init.gradle",
        "// an older applier\n",
    );
    write(
        cache.path(),
        "gradle/gradle.properties",
        "org.gradle.jvmargs=-Xmx8g\n",
    );
    write(cache.path(), "gradle/caches/kept", "kept\n");
    // Act
    let home = write_gradle_home(cache.path()).unwrap();
    // Assert
    assert_eq!(
        std::fs::read_to_string(home.join("init.d").join("droidless.init.gradle")).unwrap(),
        GRADLE_INIT_APPLIER
    );
    assert_eq!(
        std::fs::read_to_string(home.join("gradle.properties")).unwrap(),
        "android.builder.sdkDownload=false\n"
    );
    assert_eq!(
        std::fs::read_to_string(home.join("caches").join("kept")).unwrap(),
        "kept\n"
    );
}

#[test]
fn tauri_build_step_points_gradle_at_the_init_script_when_the_run_has_one() {
    // Arrange
    let root = Path::new("/work");
    // Act
    let step = tauri_build_step(
        &cli(),
        "/work/.droidless/build/build.partial/x.gradle",
        "/c/gradle",
    );
    // Assert
    assert_eq!(step.what, "tauri android build");
    assert_eq!(step.tool.program, "/app/node_modules/.bin/tauri");
    assert_eq!(step.tool.args, ["android", "build", "--aab", "--ci"]);
    assert_eq!(step.tool.dir, PathBuf::from("."));
    let host = HostTools {
        sdk: None,
        jdk: None,
        ndk: Some(PathBuf::from("/sdk/ndk/28.2.13676358")),
        env: &[],
        scrub: vec!["MY_KEY".to_owned(), "MY_KEY_PASSWORD".to_owned()],
    };
    let command = host_command(root, &step.tool, &host);
    let parent = Env::from_pairs([
        ("MY_KEY", "a2V5c3RvcmU="),
        ("MY_KEY_PASSWORD", "hunter2"),
        ("DROIDLESS_SERVICE_ACCOUNT", "{}"),
        ("GRADLE_USER_HOME", "/home/me/.gradle"),
        ("PATH", "/bin"),
    ]);
    let env = child_env(&parent, &command);
    let value = |name: &str| {
        env.iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    assert_eq!(value("GRADLE_USER_HOME"), Some("/c/gradle"));
    assert_eq!(
        value("DROIDLESS_GRADLE_INIT"),
        Some("/work/.droidless/build/build.partial/x.gradle")
    );
    assert_eq!(value("NDK_HOME"), Some("/sdk/ndk/28.2.13676358"));
    let mut droidless: Vec<&str> = env
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| name.starts_with("DROIDLESS_"))
        .collect();
    droidless.sort_unstable();
    assert_eq!(
        droidless,
        ["DROIDLESS_GRADLE_INIT", "DROIDLESS_NO_SECRET_STORE"]
    );
    assert!(value("MY_KEY").is_none() && value("MY_KEY_PASSWORD").is_none());
    assert_eq!(command.cwd.as_deref(), Some(root));
}

#[test]
fn tauri_steps_dir_is_the_project_in_the_js_root_when_the_app_is_below_it() {
    // Arrange
    let repo = tempfile::tempdir().unwrap();
    app(&repo.path().join("apps").join("desk"));
    let root = canonical(repo.path());
    let project = root.join("apps").join("desk");
    // Act
    let steps = tauri_steps(&cli(), &root, &project, &[], None).unwrap();
    // Assert
    assert_eq!(steps[0].tool.dir, Path::new("apps").join("desk"));
}
