use std::path::{Path, PathBuf};

use droidless_core::{Env, Output, child_env};
use droidless_testkit::ScriptedProcessRunner;

use super::*;
use crate::{HostTools, host_command};

/// Writes `text` to `dir`'s `name`, its parents made first.
fn write(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap()
}

/// An app with `package.json` (`expo` among its dependencies when `expo`) and `lockfile`.
fn app(dir: &Path, expo: bool, lockfile: &str) {
    let dependencies = if expo {
        r#"{"expo": "~54.0.0", "react-native": "0.81.5"}"#
    } else {
        r#"{"react-native": "0.82.1"}"#
    };
    write(
        dir,
        "package.json",
        &format!(r#"{{"name": "app", "dependencies": {dependencies}}}"#),
    );
    write(dir, lockfile, "{}\n");
}

fn js(root: &Path, manager: JsManager, expo: bool) -> JsProject {
    JsProject {
        root: root.to_path_buf(),
        manager,
        expo,
        tauri_cli: false,
    }
}

fn stem(program: &str) -> String {
    Path::new(program)
        .file_stem()
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

fn has(tool: &Tool, name: &str, value: &str) -> bool {
    tool.env.contains(&(name.to_owned(), value.to_owned()))
}

/// Asserts that the host command of `step` carries no upload key name or value, and no
/// `DROIDLESS_*` name but the store marker.
fn assert_no_secret(step: &Step, root: &Path) {
    let parent = Env::from_pairs([
        ("MY_KEY", "a2V5c3RvcmU="),
        ("MY_KEY_PASSWORD", "hunter2"),
        ("DROIDLESS_SERVICE_ACCOUNT", "{}"),
    ]);
    let host = HostTools {
        sdk: None,
        jdk: None,
        ndk: None,
        env: &[],
        scrub: vec!["MY_KEY".to_owned(), "MY_KEY_PASSWORD".to_owned()],
    };
    let command = host_command(root, &step.tool, &host);
    let env = child_env(&parent, &command);
    let names: Vec<&str> = env.iter().map(|(name, _)| name.as_str()).collect();
    assert!(!names.contains(&"MY_KEY"), "{names:?}");
    assert!(!names.contains(&"MY_KEY_PASSWORD"), "{names:?}");
    let droidless: Vec<&str> = names
        .iter()
        .copied()
        .filter(|name| name.starts_with("DROIDLESS_"))
        .collect();
    assert_eq!(droidless, ["DROIDLESS_NO_SECRET_STORE"]);
    assert!(!command.args.iter().any(|arg| arg.contains("hunter2")));
}

#[test]
fn js_project_picks_npm_ci_when_package_lock_json_is_there() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    app(dir.path(), false, "package-lock.json");

    // Act
    let found = js_project(dir.path(), dir.path()).unwrap().unwrap();
    let step = install_step(&found, &found.root);

    // Assert
    assert_eq!(found.root, canonical(dir.path()));
    assert_eq!(found.manager, JsManager::Npm);
    assert!(!found.expo);
    assert_eq!(step.what, "npm ci");
    assert_eq!(stem(&step.tool.program), "npm");
    assert_eq!(step.tool.args, ["ci", "--no-audit", "--no-fund"]);
    assert_eq!(step.tool.dir, Path::new("."));
    assert!(step.tool.env.is_empty());
    assert!(!step.tool.capture);
    assert_no_secret(&step, &found.root);
}

#[test]
fn js_project_picks_corepack_yarn_immutable_when_package_manager_is_yarn_4() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "package.json",
        r#"{"packageManager": "yarn@4.5.3+sha224.abc", "dependencies": {"expo": "~54.0.0"}}"#,
    );
    write(dir.path(), "yarn.lock", "__metadata:\n  version: 8\n");

    // Act
    let found = js_project(dir.path(), dir.path()).unwrap().unwrap();
    let step = install_step(&found, &found.root);

    // Assert
    assert_eq!(found.manager, JsManager::Yarn { berry: true });
    assert!(found.expo);
    assert_eq!(stem(&step.tool.program), "corepack");
    assert_eq!(step.tool.args, ["yarn", "install", "--immutable"]);
    assert!(has(&step.tool, "COREPACK_ENABLE_DOWNLOAD_PROMPT", "0"));
}

#[test]
fn js_project_picks_yarn_frozen_lockfile_when_package_manager_names_no_yarn_2() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "package.json", r#"{"name": "app"}"#);
    write(dir.path(), "yarn.lock", "# yarn lockfile v1\n");

    // Act
    let found = js_project(dir.path(), dir.path()).unwrap().unwrap();
    let step = install_step(&found, &found.root);

    // Assert
    assert_eq!(found.manager, JsManager::Yarn { berry: false });
    assert_eq!(step.tool.args, ["yarn", "install", "--frozen-lockfile"]);
    assert!(has(&step.tool, "COREPACK_ENABLE_DOWNLOAD_PROMPT", "0"));
}

#[test]
fn js_project_picks_pnpm_frozen_lockfile_when_pnpm_lock_yaml_is_there() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    app(dir.path(), true, "pnpm-lock.yaml");

    // Act
    let found = js_project(dir.path(), dir.path()).unwrap().unwrap();
    let step = install_step(&found, &found.root);

    // Assert
    assert_eq!(found.manager, JsManager::Pnpm);
    assert_eq!(step.what, "pnpm install");
    assert_eq!(stem(&step.tool.program), "corepack");
    assert_eq!(step.tool.args, ["pnpm", "install", "--frozen-lockfile"]);
}

#[test]
fn js_project_finds_the_lockfile_in_the_monorepo_root_when_the_app_is_below_it() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "package.json",
        r#"{"private": true, "workspaces": ["apps/*"]}"#,
    );
    write(dir.path(), "package-lock.json", "{}\n");
    let mobile = dir.path().join("apps").join("mobile");
    write(
        &mobile,
        "package.json",
        r#"{"devDependencies": {"expo": "~54.0.0", "@tauri-apps/cli": "2.9.0"}}"#,
    );

    // Act
    let found = js_project(&mobile, dir.path()).unwrap().unwrap();
    let install = install_step(&found, &found.root);
    let prebuild = prebuild_step(&found, &found.root, &canonical(&mobile));

    // Assert
    assert_eq!(found.root, canonical(dir.path()));
    assert_eq!(found.manager, JsManager::Npm);
    assert!(found.expo);
    assert!(found.tauri_cli);
    assert_eq!(install.tool.dir, Path::new("."));
    assert_eq!(prebuild.tool.dir, Path::new("apps").join("mobile"));
}

#[test]
fn js_project_stops_at_the_work_copy_root_when_a_lockfile_is_above_it() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    app(dir.path(), false, "package-lock.json");
    let work = dir.path().join("work");
    let project = work.join("app");
    write(&project, "package.json", r#"{"name": "app"}"#);

    // Act
    let error = js_project(&project, &work).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        format!(
            "[prepare] {} has package.json but no lockfile — commit package-lock.json, \
             pnpm-lock.yaml or yarn.lock",
            project.display()
        )
    );
}

#[test]
fn js_project_is_exit_19_when_only_bun_lock_is_there() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    app(dir.path(), true, "bun.lock");

    // Act
    let error = js_project(dir.path(), dir.path()).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        "[prepare] droidless installs with npm, pnpm or yarn, not bun — commit one of their \
         lockfiles"
    );
}

#[test]
fn js_project_is_exit_19_when_there_is_no_lockfile() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "package.json", r#"{"name": "app"}"#);

    // Act
    let error = js_project(dir.path(), dir.path()).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 19);
    assert!(
        error
            .to_string()
            .contains("has package.json but no lockfile"),
        "{error}"
    );
}

#[test]
fn js_project_is_none_when_the_project_has_no_package_json() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "package-lock.json", "{}\n");

    // Act
    let found = js_project(dir.path(), dir.path()).unwrap();

    // Assert
    assert_eq!(found, None);
}

#[test]
fn js_project_is_exit_10_when_package_json_is_not_json() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "package.json", "{ name: app }");
    write(dir.path(), "package-lock.json", "{}\n");

    // Act
    let error = js_project(dir.path(), dir.path()).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 10);
    let file = canonical(dir.path()).join("package.json");
    assert!(
        error
            .to_string()
            .starts_with(&format!("[config] {} is not JSON: ", file.display())),
        "{error}"
    );
    assert_eq!(error.fix(), Some("fix it"));
}

#[test]
fn should_install_is_false_when_in_place_natively_with_node_modules_present() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "node_modules/react/package.json", "{}");
    let found = js(dir.path(), JsManager::Npm, true);

    // Act
    let install = should_install(&found, false, false).unwrap();

    // Assert
    assert!(!install);
}

#[test]
fn should_install_is_true_when_in_place_with_an_empty_node_modules() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("node_modules")).unwrap();
    let found = js(dir.path(), JsManager::Npm, true);

    // Act
    let install = should_install(&found, false, false).unwrap();

    // Assert
    assert!(install);
}

#[test]
fn should_install_is_true_when_in_a_work_copy_with_node_modules_present() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "node_modules/react/package.json", "{}");
    let found = js(dir.path(), JsManager::Npm, true);

    // Act
    let in_work_copy = should_install(&found, true, false).unwrap();
    let in_docker = should_install(&found, false, true).unwrap();

    // Assert
    assert!(in_work_copy);
    assert!(in_docker);
}

#[test]
fn needs_prebuild_is_true_when_expo_and_android_is_not_tracked() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let found = js(dir.path(), JsManager::Npm, true);
    let tracked = [PathBuf::from("app.json"), PathBuf::from("package.json")];

    // Act
    let needed = needs_prebuild(Some(&tracked), dir.path(), &found).unwrap();

    // Assert
    assert!(needed);
}

#[test]
fn needs_prebuild_is_false_when_expo_and_android_is_tracked() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "android/app/build.gradle", "");
    let found = js(dir.path(), JsManager::Npm, true);
    let tracked = [
        PathBuf::from("app.json"),
        Path::new("android").join("app").join("build.gradle"),
    ];

    // Act
    let needed = needs_prebuild(Some(&tracked), dir.path(), &found).unwrap();

    // Assert
    assert!(!needed);
}

#[test]
fn needs_prebuild_is_true_when_a_work_copy_kept_an_android_from_last_time() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "android/app/build.gradle", "");
    let found = js(dir.path(), JsManager::Npm, true);
    let tracked = [PathBuf::from("app.json"), PathBuf::from("package.json")];

    // Act
    let needed = needs_prebuild(Some(&tracked), dir.path(), &found).unwrap();

    // Assert
    assert!(needed);
}

#[test]
fn needs_prebuild_follows_android_on_disk_when_there_is_no_checkout() {
    // Arrange
    let without = tempfile::tempdir().unwrap();
    let with = tempfile::tempdir().unwrap();
    write(with.path(), "android/build.gradle", "");

    // Act
    let absent = needs_prebuild(
        None,
        without.path(),
        &js(without.path(), JsManager::Npm, true),
    );
    let present = needs_prebuild(None, with.path(), &js(with.path(), JsManager::Npm, true));

    // Assert
    assert!(absent.unwrap());
    assert!(!present.unwrap());
}

#[test]
fn needs_prebuild_is_false_when_bare_react_native_has_android() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "android/build.gradle", "");
    let found = js(dir.path(), JsManager::Npm, false);

    // Act
    let needed = needs_prebuild(Some(&[]), dir.path(), &found).unwrap();

    // Assert
    assert!(!needed);
}

#[test]
fn install_step_turns_off_the_corepack_prompt_when_the_lockfile_is_pnpm_lock_yaml() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let root = canonical(dir.path());
    let found = js(&root, JsManager::Pnpm, false);

    // Act
    let step = install_step(&found, &root);

    // Assert
    assert_eq!(
        step.tool.env,
        [("COREPACK_ENABLE_DOWNLOAD_PROMPT".to_owned(), "0".to_owned())]
    );
    assert_no_secret(&step, &root);
}

#[test]
fn prebuild_step_is_clean_android_only_and_non_interactive_when_expo() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let root = canonical(dir.path());
    let found = js(&root, JsManager::Npm, true);

    // Act
    let step = prebuild_step(&found, &root, &root);

    // Assert
    assert_eq!(step.what, "expo prebuild");
    assert_eq!(
        Path::new(&step.tool.program),
        root.join("node_modules").join(".bin").join("expo")
    );
    assert_eq!(
        step.tool.args,
        [
            "prebuild",
            "--platform",
            "android",
            "--no-install",
            "--clean"
        ]
    );
    assert_eq!(step.tool.dir, Path::new("."));
    for (name, value) in [
        ("CI", "1"),
        ("EXPO_NO_TELEMETRY", "1"),
        ("EXPO_NO_GIT_STATUS", "1"),
    ] {
        assert!(
            has(&step.tool, name, value),
            "{name} in {:?}",
            step.tool.env
        );
    }
    assert!(!step.tool.capture);
    assert_no_secret(&step, &root);
}

#[test]
fn react_native_steps_run_no_git_and_install_when_in_a_work_copy() {
    // Arrange
    let work = tempfile::tempdir().unwrap();
    let project = work.path().join("mobile");
    app(&project, true, "package-lock.json");
    write(&project, "node_modules/expo/package.json", "{}");
    write(&project, "android/build.gradle", "");
    let runner = ScriptedProcessRunner::new();
    let synced = [
        Path::new("mobile").join("package.json"),
        Path::new("mobile").join("package-lock.json"),
    ];
    let commands = ["npm run icons".to_owned()];

    // Act
    let steps = react_native_steps(
        &runner,
        work.path(),
        &project,
        work.path(),
        Some(&synced),
        &commands,
        false,
    )
    .unwrap();

    // Assert
    assert!(runner.ran().is_empty());
    let what: Vec<&str> = steps.iter().map(|step| step.what.as_str()).collect();
    assert_eq!(
        what,
        ["npm ci", "prepare.run: npm run icons", "expo prebuild"]
    );
    for step in &steps {
        assert_eq!(step.tool.dir, Path::new("mobile"));
    }
}

#[test]
fn react_native_steps_ask_git_for_android_when_expo_is_in_place() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    app(dir.path(), true, "package-lock.json");
    write(dir.path(), "node_modules/expo/package.json", "{}");
    write(dir.path(), "android/build.gradle", "");
    let runner = ScriptedProcessRunner::new().then(Output {
        status: 0,
        stdout: b"android/build.gradle\0android/app/build.gradle\0"
            .to_vec()
            .into(),
        stderr: Vec::new().into(),
    });

    // Act
    let steps = react_native_steps(
        &runner,
        dir.path(),
        dir.path(),
        dir.path(),
        None,
        &[],
        false,
    )
    .unwrap();

    // Assert
    assert!(steps.is_empty(), "{steps:?}");
    let ran = runner.ran();
    assert_eq!(ran.len(), 1);
    assert_eq!(stem(&ran[0].program), "git");
    assert_eq!(
        ran[0].args[2..],
        ["ls-files", "-z", "--", "android"].map(str::to_owned)
    );
}

#[test]
fn react_native_steps_is_exit_19_when_the_project_has_no_package_json() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let runner = ScriptedProcessRunner::new();

    // Act
    let error = react_native_steps(
        &runner,
        dir.path(),
        dir.path(),
        dir.path(),
        None,
        &[],
        false,
    )
    .unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        format!(
            "[prepare] {} has no package.json — set type: react-native only for a React Native \
             project",
            dir.path().display()
        )
    );
}

#[test]
fn should_install_is_exit_19_when_node_modules_cannot_be_listed() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "node_modules", "not a directory");
    let found = js(dir.path(), JsManager::Npm, true);

    // Act
    let error = should_install(&found, false, false).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 19);
    assert!(
        error
            .cause()
            .starts_with(&dir.path().join("node_modules").display().to_string()),
        "{error}"
    );
    assert_eq!(
        error.fix(),
        Some(
            "check that it is a directory you can read; droidless never installs over a \
             node_modules it cannot read"
        )
    );
    assert_eq!(
        std::fs::read(dir.path().join("node_modules")).unwrap(),
        b"not a directory"
    );
}

#[test]
fn needs_prebuild_is_false_when_expo_tracks_android_as_a_submodule() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "android/.git",
        "gitdir: ../.git/modules/android\n",
    );
    let found = js(dir.path(), JsManager::Npm, true);
    let tracked = [PathBuf::from("app.json"), PathBuf::from("android")];

    // Act
    let needed = needs_prebuild(Some(&tracked), dir.path(), &found).unwrap();

    // Assert
    assert!(!needed);
}

#[test]
fn needs_prebuild_is_exit_19_when_an_untracked_android_is_a_checkout_of_its_own() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "android/.git",
        "gitdir: ../.git/modules/android\n",
    );
    let found = js(dir.path(), JsManager::Npm, true);
    let tracked = [PathBuf::from("app.json")];

    // Act
    let error = needs_prebuild(Some(&tracked), dir.path(), &found).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        format!(
            "[prepare] {} is a git submodule or a checkout of its own, which expo prebuild \
             --clean would delete — remove it, or commit a real android/ project",
            dir.path().join("android").display()
        )
    );
}

#[test]
#[cfg(unix)]
fn needs_prebuild_is_exit_19_when_an_untracked_android_is_a_symlink() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    write(elsewhere.path(), "build.gradle", "");
    std::os::unix::fs::symlink(elsewhere.path(), dir.path().join("android")).unwrap();
    let found = js(dir.path(), JsManager::Npm, true);

    // Act
    let error = needs_prebuild(Some(&[]), dir.path(), &found).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        format!(
            "[prepare] {} is a symlink, which expo prebuild --clean would replace — remove it, \
             or commit a real android/ project",
            dir.path().join("android").display()
        )
    );
    assert!(elsewhere.path().join("build.gradle").exists());
}
