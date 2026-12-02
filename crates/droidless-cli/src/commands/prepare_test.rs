use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use droidless_core::{Command, Output, child_env, fs};
use droidless_sys::cleanup::is_registered;
use droidless_testkit::ScriptedProcessRunner;

use crate::home::{Home, Ran, hint};

fn prepare(home: &Home, project: &Path, extra: &[&str]) -> Ran {
    let path = project.display().to_string();
    let mut args = vec!["prepare", "--project", &path];
    args.extend_from_slice(extra);
    home.run(&args, false)
}

fn prepare_overlay(home: &Home, overlay: &Path, extra: &[&str]) -> Ran {
    let path = overlay.display().to_string();
    let mut args = vec!["prepare", "--config", &path];
    args.extend_from_slice(extra);
    home.run(&args, false)
}

fn status(status: i32) -> Output {
    Output {
        status,
        stdout: Vec::new().into(),
        stderr: Vec::new().into(),
    }
}

/// `runner` answering git's two reads: a checkout, then `tracked` listed.
fn git(runner: ScriptedProcessRunner, tracked: &[&str]) -> ScriptedProcessRunner {
    let listed: Vec<u8> = tracked
        .iter()
        .flat_map(|path| path.bytes().chain([0]))
        .collect();
    runner
        .then(Output {
            status: 0,
            stdout: b"/checkout\n".to_vec().into(),
            stderr: Vec::new().into(),
        })
        .then(Output {
            status: 0,
            stdout: listed.into(),
            stderr: Vec::new().into(),
        })
}

/// Every file under `dir` and its bytes.
fn tree(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fs::walk(dir)
        .unwrap()
        .into_iter()
        .map(|file| {
            let bytes = std::fs::read(dir.join(&file)).unwrap();
            (file, bytes)
        })
        .collect()
}

/// The source as the overlay names it: `../project` against the overlay's directory.
fn resolved(overlay: &Path) -> PathBuf {
    overlay.parent().unwrap().join("../project")
}

fn is_sh(command: &Command) -> bool {
    stem(command) == "sh"
}

/// The program's name without its directory or extension (`npm.cmd` is `npm`).
fn stem(command: &Command) -> String {
    Path::new(&command.program)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// A run that exits 0 and prints `text`.
fn said(text: &str) -> Output {
    Output {
        status: 0,
        stdout: text.as_bytes().to_vec().into(),
        stderr: Vec::new().into(),
    }
}

/// Asserts that `command` gets no upload key name or value, and no `DROIDLESS_*` name but the
/// store marker.
fn assert_no_secret(home: &Home, command: &Command) {
    let env = child_env(&home.env, command);
    let names: Vec<&str> = env.iter().map(|(name, _)| name.as_str()).collect();
    for secret in ["MY_KEY", "MY_KEY_PASSWORD", "MY_KEY_FILE"] {
        assert!(!names.contains(&secret), "{secret} in {names:?}");
    }
    let droidless: Vec<&str> = names
        .iter()
        .copied()
        .filter(|name| name.starts_with("DROIDLESS_"))
        .collect();
    assert_eq!(droidless, ["DROIDLESS_NO_SECRET_STORE"]);
    assert!(!command.args.iter().any(|arg| arg.contains("hunter2")));
}

/// `home` given an upload key, so a test can see it never reaches a tool.
fn with_key(home: Home) -> Home {
    home.with_env("MY_KEY", "a2V5c3RvcmU=")
        .with_env("MY_KEY_PASSWORD", "hunter2")
        .with_env("DROIDLESS_SERVICE_ACCOUNT", "{}")
}

/// The overlay app's source: `<home>/project`, a gradle project in `mobile/`.
const SOURCE_FILES: &[(&str, &[u8])] = &[
    ("mobile/settings.gradle", b"include ':app'\n"),
    ("mobile/app/build.gradle", b"plugins {}\n"),
    ("mobile/droidless.yml", b"type: react-native\n"),
];

const OVERLAY: &str = "type: gradle\npackage: com.example.app\nsource: ../project\ndir: mobile\n\
                       prepare:\n  run: [\"./gen.sh\"]\n";

#[test]
fn prepare_marks_the_stage_done_when_the_type_is_gradle() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[("droidless.yml", b"type: gradle\n")]);
    // Act
    let ran = prepare(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "Nothing to prepare for a gradle project.\n");
    let record = project.join(".droidless/build/prepare/stage.json");
    let stage: serde_json::Value = serde_json::from_slice(&std::fs::read(record).unwrap()).unwrap();
    assert_eq!(stage["stage"], "prepare");
    assert_eq!(stage["output"], serde_json::Value::Null);
    assert!(home.runner.ran().is_empty());
}

#[test]
fn prepare_records_the_type_in_stage_json_when_it_finishes() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(status(128))
        .then(said("v24.11.1\n"));
    let home = Home::new(&[]).with_runner(runner);
    let mut files = BARE.to_vec();
    files.push(("node_modules/react-native/package.json", b"{}"));
    let project = home.project(&files);
    // Act
    let ran = prepare(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages.contains("Using the project's node_modules."),
        "{}",
        ran.messages
    );
    assert_eq!(home.runner.ran().len(), 2);
    let record = project.join(".droidless/build/prepare/stage.json");
    let stage: serde_json::Value = serde_json::from_slice(&std::fs::read(record).unwrap()).unwrap();
    assert_eq!(stage["stage"], "prepare");
    assert_eq!(stage["type"], "react-native");
}

#[test]
fn prepare_writes_nothing_when_dry_run() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[]);
    // Act
    let ran = prepare(&home, &project, &["--dry-run", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["dryRun"], true);
    assert_eq!(ran.json()["type"], "gradle");
    assert_eq!(ran.json()["workCopy"], serde_json::Value::Null);
    assert_eq!(ran.json()["steps"], serde_json::json!([]));
    assert_eq!(ran.json()["gradleDir"], project.display().to_string());
    assert!(!project.join(".droidless").exists());
}

#[test]
fn prepare_runs_prepare_run_in_order_without_secrets_when_droidless_yml_has_it() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then(status(0)).then(status(0));
    let home = Home::new(&[])
        .with_runner(runner)
        .with_env("MY_KEY", "a2V5c3RvcmU=")
        .with_env("MY_KEY_PASSWORD", "hunter2")
        .with_env("DROIDLESS_SERVICE_ACCOUNT", "{}");
    let project = home.project(&[(
        "droidless.yml",
        b"type: gradle\nsigning:\n  uploadKey: MY_KEY\nenv:\n  APP_FLAVOUR: beta\n\
          prepare:\n  run: [\"npm run icons\", \"make assets\"]\n",
    )]);
    // Act
    let ran = prepare(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let commands = home.runner.ran();
    assert_eq!(commands.len(), 2);
    let scripts: Vec<&[String]> = commands.iter().map(|c| c.args.as_slice()).collect();
    assert_eq!(
        scripts,
        [
            ["-c", "npm run icons"].as_slice(),
            ["-c", "make assets"].as_slice()
        ]
    );
    for command in &commands {
        assert!(is_sh(command), "{command:?}");
        assert_eq!(command.cwd.as_deref(), Some(project.as_path()));
        let env = child_env(&home.env, command);
        let names: Vec<&str> = env.iter().map(|(name, _)| name.as_str()).collect();
        for secret in ["MY_KEY", "MY_KEY_PASSWORD", "MY_KEY_FILE"] {
            assert!(!names.contains(&secret), "{secret} in {names:?}");
        }
        let droidless: Vec<&str> = names
            .iter()
            .copied()
            .filter(|name| name.starts_with("DROIDLESS_"))
            .collect();
        assert_eq!(droidless, ["DROIDLESS_NO_SECRET_STORE"]);
        assert!(env.contains(&("APP_FLAVOUR".to_owned(), "beta".to_owned())));
        assert!(!command.args.iter().any(|arg| arg.contains("hunter2")));
    }
    assert!(
        ran.messages
            .contains("Running prepare.run: npm run icons …")
    );
    assert_eq!(
        ran.json()["steps"],
        serde_json::json!([
            {"what": "prepare.run: npm run icons", "command": "sh -c npm run icons"},
            {"what": "prepare.run: make assets", "command": "sh -c make assets"},
        ])
    );
    assert!(project.join(".droidless/build/prepare/stage.json").exists());
}

#[test]
fn prepare_is_exit_19_naming_the_command_when_prepare_run_fails() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then(status(0)).then(status(3));
    let home = Home::new(&[]).with_runner(runner);
    let project = home.project(&[(
        "droidless.yml",
        b"type: gradle\nprepare:\n  run: [\"true\", \"exit 3\", \"never\"]\n",
    )]);
    // Act
    let ran = prepare(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 19, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[prepare] prepare.run: exit 3 failed with exit 3 — read its output above, fix it, \
             then run droidless run --project {} --from prepare",
            hint(&project)
        )),
        "{}",
        ran.messages
    );
    assert_eq!(home.runner.ran().len(), 2);
    let build = project.join(".droidless").join("build");
    assert!(!build.join("prepare").exists());
    assert!(!build.join("prepare.partial").exists());
}

#[test]
fn prepare_is_exit_19_when_the_cache_is_inside_the_overlay_source() {
    // Arrange
    let runner = git(ScriptedProcessRunner::new(), &["mobile/droidless.yml"]);
    let home = Home::new(&[]).with_runner(runner);
    let source = home.project(SOURCE_FILES);
    let home = home.with_cache_home(&source.join(".cache"));
    let before = tree(&source);
    let overlay = home.overlay("shop", OVERLAY, &[]);
    // Act
    let ran = prepare_overlay(&home, &overlay, &[]);
    // Assert
    assert_eq!(ran.code, 19, "{}", ran.messages);
    assert!(
        ran.messages.contains("is inside the overlay's source"),
        "{}",
        ran.messages
    );
    let variable = if cfg!(windows) {
        "LOCALAPPDATA"
    } else {
        "XDG_CACHE_HOME"
    };
    assert!(
        ran.messages
            .contains(&format!("point droidless's cache ({variable})")),
        "{}",
        ran.messages
    );
    assert_eq!(tree(&source), before);
}

#[test]
fn prepare_syncs_the_work_copy_then_runs_steps_there_when_config_is_given() {
    // Arrange
    let runner = git(
        ScriptedProcessRunner::new(),
        &[
            "mobile/app/build.gradle",
            "mobile/droidless.yml",
            "mobile/settings.gradle",
        ],
    )
    .then(status(0));
    let home = Home::new(&[]).with_runner(runner);
    let source = home.project(SOURCE_FILES);
    let before = tree(&source);
    let overlay = home.overlay("shop", OVERLAY, &[]);
    let work = home.work_copy("shop");
    // Act
    let ran = prepare_overlay(&home, &overlay, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let project = work.join("mobile");
    assert_eq!(
        std::fs::read(project.join("app").join("build.gradle")).unwrap(),
        b"plugins {}\n"
    );
    let commands = home.runner.ran();
    assert_eq!(commands.len(), 3);
    assert_eq!(Path::new(&commands[0].program).file_stem().unwrap(), "git");
    assert!(is_sh(&commands[2]));
    assert_eq!(commands[2].args, ["-c", "./gen.sh"]);
    assert_eq!(commands[2].cwd.as_deref(), Some(project.as_path()));
    assert!(
        ran.messages.contains(&format!(
            "Synced 3 files from {} into {} (0 removed).",
            resolved(&overlay).display(),
            work.display()
        )),
        "{}",
        ran.messages
    );
    assert!(
        ran.messages.contains(&format!(
            "{} is not read: {} describes the app.",
            resolved(&overlay)
                .join("mobile")
                .join("droidless.yml")
                .display(),
            overlay.display()
        )),
        "{}",
        ran.messages
    );
    let json = ran.json();
    assert_eq!(json["type"], "gradle");
    assert_eq!(json["workCopy"]["path"], work.display().to_string());
    assert_eq!(
        json["workCopy"]["source"],
        resolved(&overlay).display().to_string()
    );
    assert_eq!(json["workCopy"]["copied"], 3);
    assert!(project.join(".droidless/build/prepare/stage.json").exists());
    assert!(!work.join(".droidless").join("lock").exists());
    assert_eq!(tree(&source), before);
}

#[test]
fn prepare_names_config_in_the_fix_when_an_overlay_step_fails() {
    // Arrange
    let runner = git(
        ScriptedProcessRunner::new(),
        &[
            "mobile/app/build.gradle",
            "mobile/droidless.yml",
            "mobile/settings.gradle",
        ],
    )
    .then(status(3));
    let home = Home::new(&[]).with_runner(runner);
    home.project(SOURCE_FILES);
    let overlay = home.overlay("shop", OVERLAY, &[]);
    // Act
    let ran = prepare_overlay(&home, &overlay, &[]);
    // Assert
    assert_eq!(ran.code, 19, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[prepare] prepare.run: ./gen.sh failed with exit 3 — read its output above, fix \
             it, then run droidless run --config {} --from prepare",
            hint(&overlay)
        )),
        "{}",
        ran.messages
    );
}

#[test]
fn prepare_dry_run_lists_the_sync_and_steps_and_writes_nothing_when_config_is_given() {
    // Arrange
    let runner = git(ScriptedProcessRunner::new(), &["mobile/settings.gradle"]);
    let home = Home::new(&[]).with_runner(runner);
    let source = home.project(SOURCE_FILES);
    let before = tree(&source);
    let overlay = home.overlay("shop", OVERLAY, &[]);
    let work = home.work_copy("shop");
    // Act
    let ran = prepare_overlay(&home, &overlay, &["--dry-run", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "Would sync from {} into {}.",
            resolved(&overlay).display(),
            work.display()
        )),
        "{}",
        ran.messages
    );
    assert!(
        ran.messages
            .contains("Would run prepare.run: ./gen.sh: sh -c ./gen.sh."),
        "{}",
        ran.messages
    );
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["workCopy"]["path"], work.display().to_string());
    assert_eq!(json["workCopy"]["copied"], 1);
    assert_eq!(json["workCopy"]["removed"], 0);
    assert_eq!(json["workCopy"]["unchanged"], 0);
    assert_eq!(
        json["steps"],
        serde_json::json!([{"what": "prepare.run: ./gen.sh", "command": "sh -c ./gen.sh"}])
    );
    assert_eq!(json["gradleDir"], work.join("mobile").display().to_string());
    assert!(home.runner.ran().iter().all(|command| !is_sh(command)));
    assert!(!work.exists());
    assert_eq!(tree(&source), before);
}

#[test]
fn prepare_is_exit_19_when_another_droidless_holds_the_work_copy_lock() {
    // Arrange
    let home = Home::new(&[]);
    let source = home.project(SOURCE_FILES);
    let before = tree(&source);
    let overlay = home.overlay("shop", OVERLAY, &[]);
    let work = home.work_copy("shop");
    let lock = work.join(".droidless").join("lock");
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    std::fs::write(&lock, b"").unwrap();
    // Act
    let ran = prepare_overlay(&home, &overlay, &[]);
    // Assert
    assert_eq!(ran.code, 19, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[prepare] another droidless is using {} — wait for it, or remove {}",
            work.display(),
            lock.display()
        )),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
    assert!(lock.exists());
    assert_eq!(tree(&source), before);
}

#[test]
fn prepare_registers_the_lock_for_removal_on_a_signal_when_it_runs_steps() {
    // Arrange
    let seen = Arc::new(AtomicBool::new(false));
    let runner = git(ScriptedProcessRunner::new(), &["mobile/settings.gradle"]);
    let home = Home::new(&[]);
    let lock = home.work_copy("shop").join(".droidless").join("lock");
    let (watched, observed) = (lock.clone(), Arc::clone(&seen));
    let runner = runner.then_doing(
        status(0),
        Box::new(move |_| {
            observed.store(
                watched.exists() && is_registered(&watched),
                Ordering::SeqCst,
            );
            Ok(())
        }),
    );
    let home = home.with_runner(runner);
    home.project(SOURCE_FILES);
    let overlay = home.overlay("shop", OVERLAY, &[]);
    // Act
    let ran = prepare_overlay(&home, &overlay, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        seen.load(Ordering::SeqCst),
        "the lock was not registered while the step ran"
    );
    assert!(!lock.exists());
    assert!(!is_registered(&lock), "the lock is still registered");
}

#[test]
fn prepare_json_names_the_gradle_dir_when_the_type_is_tauri() {
    // Arrange
    let home = Home::new(&[]).with_runner(ScriptedProcessRunner::new().then(status(128)));
    let project = home.project(TAURI);
    // Act
    let ran = prepare(&home, &project, &["--json", "--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json()["gradleDir"],
        project
            .join("src-tauri")
            .join("gen")
            .join("android")
            .display()
            .to_string()
    );
}

/// A bare React Native project, its `android/` committed, installing with npm.
const BARE: &[(&str, &[u8])] = &[
    (
        "droidless.yml",
        b"type: react-native\nsigning:\n  uploadKey: MY_KEY\n",
    ),
    (
        "package.json",
        br#"{"dependencies": {"react-native": "0.82.1"}}"#,
    ),
    ("package-lock.json", b"{}\n"),
    ("android/settings.gradle", b"include ':app'\n"),
    ("android/app/build.gradle", b"plugins {}\n"),
];

/// An Expo project without `android/`, installing with npm, with a `prepare.run`.
const EXPO: &[(&str, &[u8])] = &[
    (
        "droidless.yml",
        b"type: react-native\nsigning:\n  uploadKey: MY_KEY\nprepare:\n  run: [\"npm run icons\"]\n",
    ),
    ("package.json", br#"{"dependencies": {"expo": "~54.0.0"}}"#),
    ("package-lock.json", b"{}\n"),
    ("app.json", br#"{"expo": {"android": {"package": "com.example.app"}}}"#),
];

#[test]
fn prepare_is_exit_19_when_bare_react_native_has_no_android_directory() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then(status(128));
    let home = Home::new(&[]).with_runner(runner);
    let project = home.project(&BARE[..3]);
    // Act
    let ran = prepare(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 19, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[prepare] {} is a React Native project without android/ — add the android \
             project, or add expo and let droidless run expo prebuild",
            fs::canonicalize(&project).unwrap().display()
        )),
        "{}",
        ran.messages
    );
    let commands = home.runner.ran();
    assert_eq!(commands.len(), 1);
    assert_eq!(stem(&commands[0]), "git");
    assert!(!project.join(".droidless").exists());
}

#[test]
fn prepare_is_exit_19_when_node_is_not_on_path() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(status(128))
        .then(status(127));
    let home = Home::new(&[]).with_runner(runner);
    let project = home.project(BARE);
    // Act
    let ran = prepare(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 19, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[prepare] node is not on PATH — install Node.js 22 or later"),
        "{}",
        ran.messages
    );
    let commands = home.runner.ran();
    assert_eq!(commands.len(), 2);
    assert_eq!(stem(&commands[1]), "node");
    assert_eq!(commands[1].args, ["--version"]);
    assert!(
        !project
            .join(".droidless")
            .join("build")
            .join("prepare")
            .exists()
    );
}

#[test]
fn prepare_runs_install_then_prepare_run_then_prebuild_when_the_project_is_expo() {
    // Arrange
    let home = with_key(Home::new(&[]));
    let project = home.project(EXPO);
    let canonical = fs::canonicalize(&project).unwrap();
    let runner = ScriptedProcessRunner::new()
        .then(said(&format!("{}\n", canonical.display())))
        .then(said(""))
        .then(said("v24.11.1\n"))
        .then(status(0))
        .then(status(0))
        .then(status(0));
    let home = home.with_runner(runner);
    // Act
    let ran = prepare(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let commands = home.runner.ran();
    let programs: Vec<String> = commands.iter().map(stem).collect();
    assert_eq!(programs, ["git", "git", "node", "npm", "sh", "expo"]);
    assert_eq!(commands[1].args[2..], ["ls-files", "-z", "--", "android"]);
    assert_eq!(commands[3].args, ["ci", "--no-audit", "--no-fund"]);
    assert_eq!(commands[4].args, ["-c", "npm run icons"]);
    let expo = &commands[5];
    assert_eq!(
        Path::new(&expo.program),
        canonical.join("node_modules").join(".bin").join("expo")
    );
    assert_eq!(
        expo.args,
        [
            "prebuild",
            "--platform",
            "android",
            "--no-install",
            "--clean"
        ]
    );
    for (name, value) in [
        ("CI", "1"),
        ("EXPO_NO_TELEMETRY", "1"),
        ("EXPO_NO_GIT_STATUS", "1"),
    ] {
        assert!(
            expo.env.contains(&(name.to_owned(), value.to_owned())),
            "{name} in {:?}",
            expo.env
        );
    }
    for command in &commands[3..] {
        assert_eq!(command.cwd.as_deref(), Some(canonical.as_path()));
        assert_no_secret(&home, command);
    }
    assert!(
        ran.messages.contains("Running npm ci …"),
        "{}",
        ran.messages
    );
    assert!(
        ran.messages.contains("Running expo prebuild …"),
        "{}",
        ran.messages
    );
    let json = ran.json();
    let what: Vec<&str> = json["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["what"].as_str().unwrap())
        .collect();
    assert_eq!(
        what,
        ["npm ci", "prepare.run: npm run icons", "expo prebuild"]
    );
    assert!(project.join(".droidless/build/prepare/stage.json").exists());
}

#[test]
fn prepare_runs_no_prebuild_when_the_project_is_bare_react_native() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(status(128))
        .then(said("v24.11.1\n"))
        .then(status(0));
    let home = with_key(Home::new(&[]).with_runner(runner));
    let project = home.project(BARE);
    // Act
    let ran = prepare(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let commands = home.runner.ran();
    let programs: Vec<String> = commands.iter().map(stem).collect();
    assert_eq!(programs, ["git", "node", "npm"]);
    assert_eq!(commands[0].args[2..], ["rev-parse", "--show-toplevel"]);
    assert_eq!(
        commands[2].cwd.as_deref(),
        Some(fs::canonicalize(&project).unwrap().as_path())
    );
    assert_no_secret(&home, &commands[2]);
    assert!(project.join(".droidless/build/prepare/stage.json").exists());
}

/// An overlay of the Expo app in `<home>/project/mobile`.
const EXPO_OVERLAY: &str = "type: react-native\npackage: com.example.app\nsource: ../project\n\
                            dir: mobile\nsigning:\n  uploadKey: MY_KEY\n";

/// The Expo app's source: [`EXPO`]'s files under `mobile/`, which its overlay describes.
fn expo_source(home: &Home) -> PathBuf {
    let files: Vec<(String, &[u8])> = EXPO
        .iter()
        .filter(|(name, _)| *name != "droidless.yml")
        .map(|(name, bytes)| (format!("mobile/{name}"), *bytes))
        .collect();
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, bytes)| (name.as_str(), *bytes))
        .collect();
    home.project(&files)
}

const EXPO_TRACKED: &[&str] = &[
    "mobile/app.json",
    "mobile/package-lock.json",
    "mobile/package.json",
];

#[test]
fn prepare_leaves_the_source_unchanged_when_an_expo_overlay_is_prepared() {
    // Arrange
    let runner = git(ScriptedProcessRunner::new(), EXPO_TRACKED)
        .then(said("v24.11.1\n"))
        .then(status(0))
        .then_doing(
            status(0),
            Box::new(|command: &Command| {
                let android = command.cwd.clone().unwrap().join("android");
                std::fs::create_dir_all(&android)?;
                std::fs::write(android.join("settings.gradle"), b"include ':app'\n")
            }),
        );
    let home = with_key(Home::new(&[]).with_runner(runner));
    let source = expo_source(&home);
    let before = tree(&source);
    let overlay = home.overlay("expo", EXPO_OVERLAY, &[]);
    let work = home.work_copy("expo");
    // Act
    let ran = prepare_overlay(&home, &overlay, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let commands = home.runner.ran();
    let programs: Vec<String> = commands.iter().map(stem).collect();
    assert_eq!(programs, ["git", "git", "node", "npm", "expo"]);
    let canonical_work = fs::canonicalize(&work).unwrap();
    for command in &commands[3..] {
        assert_eq!(command.cwd.as_deref(), Some(work.join("mobile").as_path()));
    }
    // git and the tool probes too, not only the steps (M8 D5).
    for command in &commands {
        assert_no_secret(&home, command);
    }
    assert!(Path::new(&commands[4].program).starts_with(&canonical_work));
    assert!(
        work.join("mobile")
            .join("android")
            .join("settings.gradle")
            .exists()
    );
    assert_eq!(tree(&source), before);
}

#[test]
fn prepare_dry_run_lists_the_expo_steps_in_the_work_copy_when_it_was_never_synced() {
    // Arrange
    let runner = git(ScriptedProcessRunner::new(), EXPO_TRACKED);
    let home = Home::new(&[]).with_runner(runner);
    let source = expo_source(&home);
    let before = tree(&source);
    let overlay = home.overlay("expo", EXPO_OVERLAY, &[]);
    let work = home.work_copy("expo");
    // Act
    let ran = prepare_overlay(&home, &overlay, &["--dry-run", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let expo = work
        .join("mobile")
        .join("node_modules")
        .join(".bin")
        .join("expo");
    assert_eq!(
        ran.json()["steps"],
        serde_json::json!([
            {"what": "npm ci", "command": "npm ci --no-audit --no-fund"},
            {
                "what": "expo prebuild",
                "command": format!(
                    "{} prebuild --platform android --no-install --clean",
                    expo.display()
                ),
            },
        ])
    );
    assert_eq!(home.runner.ran().len(), 2);
    assert!(!work.exists());
    assert_eq!(tree(&source), before);
}

/// A Tauri app installing with npm, its CLI from `node_modules`, with no `gen/android` yet.
const TAURI: &[(&str, &[u8])] = &[
    (
        "droidless.yml",
        b"type: tauri\nsigning:\n  uploadKey: MY_KEY\n",
    ),
    (
        "package.json",
        br#"{"devDependencies": {"@tauri-apps/cli": "^2"}}"#,
    ),
    ("package-lock.json", b"{}\n"),
    ("src-tauri/Cargo.toml", b"[package]\nname = \"app\"\n"),
];

/// `rustup target list --installed` holding the four targets Tauri builds.
fn all_targets() -> Output {
    said(
        "aarch64-linux-android\narmv7-linux-androideabi\ni686-linux-android\n\
         x86_64-linux-android\n",
    )
}

/// The NDK the pins name, as `ndk/<version>` of `sdk`, made.
fn with_ndk(sdk: &Path) -> PathBuf {
    let ndk = sdk
        .join("ndk")
        .join(droidless_testkit::tools_pins().unwrap().ndk);
    std::fs::create_dir_all(&ndk).unwrap();
    ndk
}

fn env_value(home: &Home, command: &Command, name: &str) -> Option<String> {
    child_env(&home.env, command)
        .into_iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
}

#[test]
fn prepare_is_exit_19_when_the_project_has_no_src_tauri() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&TAURI[..3]);
    // Act
    let ran = prepare(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 19, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[prepare] {} has no src-tauri — set type: tauri only for a Tauri project",
            fs::canonicalize(&project).unwrap().display()
        )),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
    assert!(!project.join(".droidless").exists());
}

#[test]
fn prepare_is_exit_19_naming_rustup_target_add_when_a_tauri_target_is_missing() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(status(128))
        .then(said("v24.11.1\n"))
        .then(said("aarch64-linux-android\nx86_64-linux-android\n"));
    let home = Home::new(&[]).with_tools().with_runner(runner);
    with_ndk(&home.sdk_dir());
    let project = home.project(TAURI);
    // Act
    let ran = prepare(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 19, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[prepare] the Rust targets armv7-linux-androideabi i686-linux-android are not \
             installed — run rustup target add armv7-linux-androideabi i686-linux-android"
        ),
        "{}",
        ran.messages
    );
    let programs: Vec<String> = home.runner.ran().iter().map(stem).collect();
    assert_eq!(programs, ["git", "node", "rustup"]);
    assert!(
        !project
            .join(".droidless")
            .join("build")
            .join("prepare")
            .exists()
    );
}

#[test]
fn prepare_gives_tauri_init_the_sdk_and_ndk_when_the_type_is_tauri() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(status(128))
        .then(said("v24.11.1\n"))
        .then(all_targets())
        .then(status(0))
        .then(status(0));
    let home = with_key(Home::new(&[]).with_tools().with_runner(runner));
    let ndk = with_ndk(&home.sdk_dir());
    let project = home.project(TAURI);
    let canonical = fs::canonicalize(&project).unwrap();
    // Act
    let ran = prepare(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let commands = home.runner.ran();
    let programs: Vec<String> = commands.iter().map(stem).collect();
    assert_eq!(programs, ["git", "node", "rustup", "npm", "tauri"]);
    let init = &commands[4];
    assert_eq!(
        Path::new(&init.program),
        canonical.join("node_modules").join(".bin").join("tauri")
    );
    assert_eq!(
        init.args,
        ["android", "init", "--ci", "--skip-targets-install"]
    );
    assert_eq!(init.cwd.as_deref(), Some(canonical.as_path()));
    let sdk = home.sdk_dir().display().to_string();
    assert_eq!(env_value(&home, init, "ANDROID_HOME"), Some(sdk.clone()));
    assert_eq!(env_value(&home, init, "ANDROID_SDK_ROOT"), Some(sdk));
    let ndk = ndk.display().to_string();
    assert_eq!(env_value(&home, init, "NDK_HOME"), Some(ndk.clone()));
    assert_eq!(env_value(&home, init, "ANDROID_NDK_HOME"), Some(ndk));
    for command in &commands {
        assert_no_secret(&home, command);
    }
    let what: Vec<String> = ran.json()["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["what"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(what, ["npm ci", "tauri android init"]);
    assert!(project.join(".droidless/build/prepare/stage.json").exists());
}

#[test]
fn prepare_gives_tauri_init_the_sdk_flag_when_sdk_is_given() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(status(128))
        .then(said("v24.11.1\n"))
        .then(all_targets())
        .then(status(0))
        .then(status(0));
    let home = Home::new(&[]).with_tools().with_runner(runner);
    let other = home.project(&[]).with_file_name("other-sdk");
    droidless_testkit::fake_sdk(&other, &["platform-tools"]).unwrap();
    let ndk = with_ndk(&other);
    let project = home.project(TAURI);
    let flag = other.display().to_string();
    // Act
    let ran = prepare(&home, &project, &["--sdk", &flag]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let commands = home.runner.ran();
    let init = &commands[4];
    assert_eq!(env_value(&home, init, "ANDROID_HOME"), Some(flag));
    assert_eq!(
        env_value(&home, init, "NDK_HOME"),
        Some(ndk.display().to_string())
    );
}

#[test]
fn prepare_is_exit_11_naming_setup_when_the_ndk_is_missing_for_tauri() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(status(128))
        .then(said("v24.11.1\n"))
        .then(all_targets());
    let home = Home::new(&[]).with_tools().with_runner(runner);
    let project = home.project(TAURI);
    let version = droidless_testkit::tools_pins().unwrap().ndk;
    // Act
    let ran = prepare(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 11, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[sdk] the NDK {version} is not in {} — run droidless setup --download",
            home.sdk_dir().display()
        )),
        "{}",
        ran.messages
    );
    assert_eq!(home.runner.ran().len(), 3);
    assert!(
        !project
            .join(".droidless")
            .join("build")
            .join("prepare")
            .exists()
    );
}

/// An overlay of the Tauri app in `<home>/project`.
const TAURI_OVERLAY: &str = "type: tauri\npackage: com.example.app\nsource: ../project\n\
                             signing:\n  uploadKey: MY_KEY\n";

#[test]
fn prepare_runs_tauri_init_in_the_work_copy_when_a_tauri_overlay_is_prepared() {
    // Arrange
    let runner = git(
        ScriptedProcessRunner::new(),
        &["package-lock.json", "package.json", "src-tauri/Cargo.toml"],
    )
    .then(said("v24.11.1\n"))
    .then(all_targets())
    .then(status(0))
    .then(status(0));
    let home = with_key(Home::new(&[]).with_tools().with_runner(runner));
    with_ndk(&home.sdk_dir());
    let source = home.project(&TAURI[1..]);
    let before = tree(&source);
    let overlay = home.overlay("desk", TAURI_OVERLAY, &[]);
    let work = home.work_copy("desk");
    // Act
    let ran = prepare_overlay(&home, &overlay, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let commands = home.runner.ran();
    let programs: Vec<String> = commands.iter().map(stem).collect();
    assert_eq!(programs, ["git", "git", "node", "rustup", "npm", "tauri"]);
    let canonical_work = fs::canonicalize(&work).unwrap();
    for command in &commands[4..] {
        assert_eq!(command.cwd.as_deref(), Some(work.as_path()));
        assert_no_secret(&home, command);
    }
    assert!(Path::new(&commands[5].program).starts_with(&canonical_work));
    assert_eq!(tree(&source), before);
}

/// A pure-Rust app with its `droidless.yml`.
const CARGO_FILES: &[(&str, &[u8])] = &[
    (
        "droidless.yml",
        b"type: cargo\npackage: com.example.app\nsigning:\n  uploadKey: MY_KEY\n",
    ),
    (
        "Cargo.toml",
        b"[package]\nname = \"hello-cargo\"\n[lib]\ncrate-type = [\"cdylib\"]\n",
    ),
];

/// What `cargo metadata` prints for the app at `project` (canonical): `hello-cargo` 0.1.0, its
/// library `hello_cargo`.
fn cargo_metadata(project: &Path) -> Output {
    let metadata = serde_json::json!({
        "packages": [{
            "name": "hello-cargo",
            "version": "0.1.0",
            "manifest_path": project.join("Cargo.toml"),
            "targets": [{"name": "hello_cargo", "kind": ["cdylib"], "crate_types": ["cdylib"]}],
        }],
        "workspace_root": project,
    });
    said(&metadata.to_string())
}

/// `rustup target list --installed` holding the targets of the default ABIs.
fn default_targets() -> Output {
    said("aarch64-linux-android\narmv7-linux-androideabi\nx86_64-linux-android\n")
}

#[test]
fn prepare_is_exit_19_when_cargo_ndk_is_not_installed() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(status(101))
        .then(default_targets());
    let home = Home::new(&[]).with_runner(runner);
    let project = home.project(CARGO_FILES);
    // Act
    let ran = prepare(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 19, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[prepare] cargo-ndk is not installed — run cargo install cargo-ndk --locked"
        ),
        "{}",
        ran.messages
    );
    let commands = home.runner.ran();
    let programs: Vec<String> = commands.iter().map(stem).collect();
    assert_eq!(programs, ["cargo", "rustup"]);
    assert_eq!(commands[0].args, ["ndk", "--version"]);
    assert!(
        !project
            .join(".droidless")
            .join("build")
            .join("prepare")
            .exists()
    );
}

#[test]
fn prepare_writes_the_shell_into_the_prepare_stage_when_the_type_is_cargo() {
    // Arrange
    let home = with_key(Home::new(&[]));
    let project = home.project(CARGO_FILES);
    let canonical = fs::canonicalize(&project).unwrap();
    let runner = ScriptedProcessRunner::new()
        .then(said("cargo-ndk 4.1.2\n"))
        .then(default_targets())
        .then(cargo_metadata(&canonical));
    let home = home.with_runner(runner);
    // Act
    let ran = prepare(&home, &project, &["--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let commands = home.runner.ran();
    let metadata = &commands[2];
    assert_eq!(stem(metadata), "cargo");
    assert_eq!(
        metadata.args,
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
    assert_eq!(metadata.cwd.as_deref(), Some(project.as_path()));
    assert_no_secret(&home, metadata);
    let done = project.join(".droidless").join("build").join("prepare");
    let shell = done.join("shell");
    assert!(shell.join("gradlew").exists());
    assert!(
        shell
            .join("gradle")
            .join("wrapper")
            .join("gradle-wrapper.jar")
            .exists()
    );
    let manifest = std::fs::read_to_string(
        shell
            .join("app")
            .join("src")
            .join("main")
            .join("AndroidManifest.xml"),
    )
    .unwrap();
    assert!(
        manifest.contains("android:value=\"hello_cargo\""),
        "{manifest}"
    );
    assert!(
        manifest.contains("android:label=\"hello-cargo\""),
        "{manifest}"
    );
    let app = std::fs::read_to_string(shell.join("app").join("build.gradle")).unwrap();
    assert!(app.contains("applicationId = 'com.example.app'"), "{app}");
    assert!(app.contains("versionName = '0.1.0'"), "{app}");
    let record: serde_json::Value =
        serde_json::from_slice(&std::fs::read(done.join("stage.json")).unwrap()).unwrap();
    assert_eq!(record["type"], "cargo");
    assert_eq!(
        record["cargo"],
        serde_json::json!({"package": "hello-cargo", "lib": "hello_cargo", "version": "0.1.0",
                           "manifestPath": "Cargo.toml"})
    );
    // The shell's minSdk, which a build must use too.
    assert_eq!(record["minSdk"], 24);
    let what: Vec<String> = ran.json()["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["what"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(what, ["cargo metadata"]);
}

#[test]
fn prepare_is_exit_19_naming_rustup_toolchain_install_when_cargo_metadata_fails() {
    // Arrange
    let runner = ScriptedProcessRunner::new()
        .then(said("cargo-ndk 4.1.2\n"))
        .then(default_targets())
        .then(status(101));
    let home = Home::new(&[]).with_runner(runner);
    let project = home.project(CARGO_FILES);
    // Act
    let ran = prepare(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 19, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[prepare] cargo metadata failed with exit 101 — install the project's toolchain \
             with rustup toolchain install, then run droidless run --project {} --from prepare",
            hint(&project)
        )),
        "{}",
        ran.messages
    );
    assert!(
        !project
            .join(".droidless")
            .join("build")
            .join("prepare")
            .exists()
    );
}

#[test]
fn prepare_is_exit_10_naming_the_overlay_when_cargo_min_sdk_is_above_the_platform() {
    // Arrange
    let runner = git(ScriptedProcessRunner::new(), &["Cargo.toml"]);
    let home = Home::new(&[]).with_runner(runner);
    home.project(&CARGO_FILES[1..]);
    let overlay = home.overlay(
        "game",
        "type: cargo\npackage: com.example.app\nsource: ../project\ncargo:\n  minSdk: 99\n",
        &[],
    );
    let platform = droidless_core::sdk_pins().unwrap().platform;
    // Act
    let ran = prepare_overlay(&home, &overlay, &[]);
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[config] cargo.minSdk in {} is 99, above the platform {platform} droidless builds \
             with — lower it",
            overlay.display()
        )),
        "{}",
        ran.messages
    );
    let programs: Vec<String> = home.runner.ran().iter().map(stem).collect();
    assert!(!programs.contains(&"cargo".to_owned()), "{programs:?}");
}

// `prepare --docker` (M8 D17): the sync and git on this system, each step in a container of the
// type's kit. Docker is refused on Windows, so these are `#[cfg(unix)]`.

/// What `docker info --format '{{.SecurityOptions}}'` prints for a daemon run as root.
#[cfg(unix)]
const ROOTFUL: &str = "[name=seccomp,profile=builtin name=cgroupns]\n";

/// The recipe of droidless's JDK 17 image of `kit`, as its label holds it.
#[cfg(unix)]
fn recipe(kit: droidless_sdk::Kit) -> String {
    droidless_sdk::image_recipe(17, kit).unwrap()
}

/// The tag of droidless's JDK 17 image of `kit`.
#[cfg(unix)]
fn kit_tag(kit: droidless_sdk::Kit) -> String {
    droidless_sdk::Docker::image_tag(env!("CARGO_PKG_VERSION"), 17, kit, &recipe(kit))
}

/// `runner`, then a daemon that answers, holds droidless's image of each of `layers` (from the
/// base up) and runs as root.
#[cfg(unix)]
fn docker_with(
    runner: ScriptedProcessRunner,
    layers: &[droidless_sdk::Kit],
) -> ScriptedProcessRunner {
    let runner = runner.then(said("linux\n"));
    layers
        .iter()
        .fold(runner, |runner, kit| {
            runner.then(said(&format!("{}\n", recipe(*kit))))
        })
        .then(said(ROOTFUL))
}

/// Each `docker run` that ran.
#[cfg(unix)]
fn containers(home: &Home) -> Vec<Command> {
    home.runner
        .ran()
        .into_iter()
        .filter(|command| {
            command.program == "docker" && command.args.first().is_some_and(|arg| arg == "run")
        })
        .collect()
}

/// What `container` runs: its arguments after the image `image`.
#[cfg(unix)]
fn running(container: &Command, image: &str) -> Vec<String> {
    let at = container
        .args
        .iter()
        .position(|arg| arg == image)
        .unwrap_or_else(|| panic!("{image} not in {:?}", container.args));
    container.args[at + 1..].to_vec()
}

/// Whether `args` hold `first` followed by `second`.
#[cfg(unix)]
fn has_pair(args: &[String], first: &str, second: &str) -> bool {
    args.windows(2)
        .any(|pair| pair[0] == first && pair[1] == second)
}

/// The host directory a container binds at `/work`.
#[cfg(unix)]
fn bound(command: &Command) -> PathBuf {
    command
        .args
        .iter()
        .find_map(|arg| arg.strip_prefix("type=bind,source="))
        .and_then(|rest| rest.strip_suffix(",target=/work"))
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// Prepare's record in `project`.
#[cfg(unix)]
fn prepare_record(project: &Path) -> serde_json::Value {
    let file = project
        .join(".droidless")
        .join("build")
        .join("prepare")
        .join("stage.json");
    serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap()
}

#[test]
#[cfg(unix)]
fn prepare_docker_syncs_on_the_host_and_installs_in_the_node_kit_when_the_type_is_expo() {
    // Arrange
    use droidless_sdk::Kit;
    let runner = docker_with(
        git(ScriptedProcessRunner::new(), EXPO_TRACKED),
        &[Kit::Base, Kit::Node],
    )
    .then(status(0))
    .then_doing(
        status(0),
        Box::new(|command: &Command| {
            let android = bound(command).join("mobile").join("android");
            std::fs::create_dir_all(&android)?;
            std::fs::write(android.join("settings.gradle"), b"include ':app'\n")
        }),
    );
    let home = with_key(Home::new(&[]).with_runner(runner));
    let source = expo_source(&home);
    let before = tree(&source);
    let overlay = home.overlay("expo", EXPO_OVERLAY, &[]);
    let work = home.work_copy("expo");
    // Act
    let ran = prepare_overlay(&home, &overlay, &["--docker"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let commands = home.runner.ran();
    let programs: Vec<String> = commands.iter().map(stem).collect();
    assert_eq!(
        programs,
        [
            "git", "git", "docker", "docker", "docker", "docker", "docker", "docker"
        ]
    );
    let containers = containers(&home);
    assert_eq!(containers.len(), 2);
    let node = kit_tag(Kit::Node);
    let install = &containers[0];
    assert_eq!(bound(install), fs::canonicalize(&work).unwrap());
    assert_eq!(
        running(install, &node),
        ["npm", "ci", "--no-audit", "--no-fund"]
    );
    assert!(has_pair(&install.args, "-w", "/work/mobile"));
    assert!(has_pair(&install.args, "--pull", "never"));
    assert!(has_pair(&install.args, "-v", "droidless-npm:/npm"));
    // A work copy's node_modules is never the host's: no volume is laid over it.
    assert!(
        !install.args.iter().any(|arg| arg.contains("node_modules")),
        "{:?}",
        install.args
    );
    let prebuild = &containers[1];
    assert_eq!(
        running(prebuild, &node),
        [
            "/work/mobile/node_modules/.bin/expo",
            "prebuild",
            "--platform",
            "android",
            "--no-install",
            "--clean"
        ]
    );
    assert!(has_pair(&prebuild.args, "-e", "CI"));
    assert!(prebuild.env.contains(&("CI".to_owned(), "1".to_owned())));
    for container in &containers {
        assert_no_secret(&home, container);
    }
    assert!(
        work.join("mobile")
            .join("android")
            .join("settings.gradle")
            .exists()
    );
    let record = prepare_record(&work.join("mobile"));
    assert_eq!(record["type"], "react-native");
    assert_eq!(record["docker"], true);
    assert_eq!(tree(&source), before);
}

#[test]
#[cfg(unix)]
fn prepare_docker_adds_rust_targets_before_cargo_metadata_when_the_type_is_cargo() {
    // Arrange
    use droidless_sdk::Kit;
    // Not in a git checkout: the project alone is mounted.
    let runner = docker_with(
        ScriptedProcessRunner::new().then(status(128)),
        &[Kit::Base, Kit::Rust],
    )
    .then(status(0))
    .then(cargo_metadata(Path::new("/work")));
    let home = with_key(Home::new(&[]).with_runner(runner));
    let project = home.project(CARGO_FILES);
    // Act
    let ran = prepare(&home, &project, &["--docker"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let rust = kit_tag(Kit::Rust);
    let containers = containers(&home);
    assert_eq!(containers.len(), 2);
    let targets = &containers[0];
    assert_eq!(
        running(targets, &rust),
        [
            "rustup",
            "target",
            "add",
            "aarch64-linux-android",
            "armv7-linux-androideabi",
            "x86_64-linux-android"
        ]
    );
    let rustup = format!("droidless-rustup-{}:/usr/local/rustup", recipe(Kit::Rust));
    assert!(has_pair(&targets.args, "-v", &rustup), "{:?}", targets.args);
    let metadata = &containers[1];
    assert_eq!(
        running(metadata, &rust),
        [
            "cargo",
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--offline",
            "--manifest-path",
            "Cargo.toml"
        ]
    );
    assert_eq!(metadata.streams, droidless_core::Streams::Captured);
    for container in &containers {
        assert!(has_pair(&container.args, "-w", "/work"));
        assert!(has_pair(
            &container.args,
            "-v",
            "droidless-cargo:/usr/local/cargo/registry"
        ));
        assert_no_secret(&home, container);
    }
    // No host tool is asked: neither cargo-ndk nor the targets; git only, for the checkout.
    let programs: Vec<String> = home.runner.ran().iter().map(stem).collect();
    assert_eq!(programs[0], "git");
    assert!(
        programs[1..].iter().all(|program| program == "docker"),
        "{programs:?}"
    );
    let done = project.join(".droidless").join("build").join("prepare");
    assert!(done.join("shell").join("app").join("build.gradle").exists());
    let record = prepare_record(&project);
    assert_eq!(record["docker"], true);
    assert_eq!(record["cargo"]["package"], "hello-cargo");
    assert_eq!(record["cargo"]["manifestPath"], "Cargo.toml");
}

#[test]
#[cfg(unix)]
fn prepare_docker_mounts_the_checkout_when_the_cargo_project_is_a_workspace_member() {
    // Arrange: `apps/game` inherits from the workspace at the checkout's root, above it.
    use droidless_sdk::Kit;
    let home = with_key(Home::new(&[]));
    let checkout = home.project(&[
        ("Cargo.toml", b"[workspace]\nmembers = [\"apps/game\"]\n"),
        ("Cargo.lock", b"version = 4\n"),
        ("apps/game/droidless.yml", CARGO_FILES[0].1),
        ("apps/game/Cargo.toml", CARGO_FILES[1].1),
    ]);
    let canonical = fs::canonicalize(&checkout).unwrap();
    let runner = ScriptedProcessRunner::new().then(said(&format!("{}\n", canonical.display())));
    let runner = docker_with(runner, &[Kit::Base, Kit::Rust])
        .then(status(0))
        .then(cargo_metadata(Path::new("/work/apps/game")));
    let home = home.with_runner(runner);
    let project = checkout.join("apps").join("game");
    // Act
    let ran = prepare(&home, &project, &["--docker"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let containers = containers(&home);
    assert_eq!(containers.len(), 2);
    for container in &containers {
        assert_eq!(bound(container), canonical);
        assert!(
            has_pair(&container.args, "-w", "/work/apps/game"),
            "{:?}",
            container.args
        );
    }
    let record = prepare_record(&project);
    assert_eq!(record["cargo"]["manifestPath"], "Cargo.toml");
}

#[cfg(unix)]
#[test]
fn prepare_docker_binds_the_checkouts_git_read_only_when_it_mounts_the_checkout() {
    // Arrange: the checkout mounted for `apps/game` holds its `.git`.
    use droidless_sdk::Kit;
    let home = with_key(Home::new(&[]));
    let checkout = home.project(&[
        ("Cargo.toml", b"[workspace]\nmembers = [\"apps/game\"]\n"),
        ("Cargo.lock", b"version = 4\n"),
        (".git/HEAD", b"ref: refs/heads/main\n"),
        ("apps/game/droidless.yml", CARGO_FILES[0].1),
        ("apps/game/Cargo.toml", CARGO_FILES[1].1),
    ]);
    let canonical = fs::canonicalize(&checkout).unwrap();
    let runner = ScriptedProcessRunner::new().then(said(&format!("{}\n", canonical.display())));
    let runner = docker_with(runner, &[Kit::Base, Kit::Rust])
        .then(status(0))
        .then(cargo_metadata(Path::new("/work/apps/game")));
    let home = home.with_runner(runner);
    // Act
    let ran = prepare(&home, &checkout.join("apps").join("game"), &["--docker"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let git = format!(
        "type=bind,source={},target=/work/.git,readonly",
        canonical.join(".git").display()
    );
    let containers = containers(&home);
    assert_eq!(containers.len(), 2);
    for container in &containers {
        assert!(
            has_pair(&container.args, "--mount", &git),
            "{:?}",
            container.args
        );
    }
}

/// `runner` (git's answers), then a daemon holding the Tauri kit and `pack`, the three steps of a
/// Tauri prepare in Docker, `tauri android init` making `gen/android` in `<bound>/<dir>`.
#[cfg(unix)]
fn tauri_in_docker(
    runner: ScriptedProcessRunner,
    dir: &'static str,
    pack: &str,
) -> ScriptedProcessRunner {
    use droidless_sdk::Kit;
    [Kit::Base, Kit::Node, Kit::NodeRust]
        .iter()
        .fold(runner.then(said("linux\n")), |runner, kit| {
            runner.then(said(&format!("{}\n", recipe(*kit))))
        })
        .then(said("[]"))
        .then(said(pack))
        .then(said(ROOTFUL))
        .then(status(0))
        .then(status(0))
        .then_doing(
            status(0),
            Box::new(move |command| {
                let app = bound(command)
                    .join(dir)
                    .join("src-tauri")
                    .join("gen")
                    .join("android")
                    .join("app");
                std::fs::create_dir_all(&app)?;
                std::fs::write(app.join("build.gradle.kts"), b"android {}\n")
            }),
        )
}

#[test]
#[cfg(unix)]
fn prepare_docker_mounts_the_checkout_when_a_tauri_app_is_below_its_root() {
    // Arrange: the Cargo workspace is the checkout's, above the app in `apps/desk`.
    use droidless_sdk::Kit;
    let pins = droidless_testkit::tools_pins().unwrap();
    let pack = serde_json::json!({
        "packages": [
            "platforms;android-36",
            format!("build-tools;{}", pins.build_tools),
            format!("ndk;{}", pins.ndk),
        ],
        "source": "download",
        "createdAt": "2023-01-01T00:00:00Z",
        "droidless": "0.0.0",
    })
    .to_string();
    let home = with_key(Home::new(&[]));
    let mut files: Vec<(String, &[u8])> = TAURI
        .iter()
        .map(|(name, bytes)| (format!("apps/desk/{name}"), *bytes))
        .collect();
    files.push((
        "Cargo.toml".to_owned(),
        b"[workspace]\nmembers = [\"apps/desk/src-tauri\"]\n",
    ));
    let files: Vec<(&str, &[u8])> = files.iter().map(|(n, b)| (n.as_str(), *b)).collect();
    let checkout = home.project(&files);
    let canonical = fs::canonicalize(&checkout).unwrap();
    let git = ScriptedProcessRunner::new().then(said(&format!("{}\n", canonical.display())));
    let home = home.with_runner(tauri_in_docker(git, "apps/desk", &pack));
    let project = checkout.join("apps").join("desk");
    // Act
    let ran = prepare(&home, &project, &["--docker"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let kit = kit_tag(Kit::NodeRust);
    // The steps' containers: rustup, the install and the init; the pack's read binds nothing.
    let containers: Vec<Command> = containers(&home)
        .into_iter()
        .filter(|container| bound(container) != PathBuf::new())
        .collect();
    assert_eq!(containers.len(), 3);
    for container in &containers {
        assert_eq!(bound(container), canonical);
    }
    let node_modules = droidless_sdk::node_modules_volume(&canonical.join("apps").join("desk"));
    let install = &containers[1];
    assert_eq!(running(install, &kit)[..2], ["npm", "ci"]);
    assert!(
        has_pair(&install.args, "-w", "/work/apps/desk"),
        "{:?}",
        install.args
    );
    assert!(
        has_pair(
            &install.args,
            "--mount",
            &format!("type=volume,source={node_modules},target=/work/apps/desk/node_modules")
        ),
        "{:?}",
        install.args
    );
    let init = &containers[2];
    assert_eq!(
        running(init, &kit)[0],
        "/work/apps/desk/node_modules/.bin/tauri"
    );
    assert!(
        has_pair(&init.args, "-w", "/work/apps/desk"),
        "{:?}",
        init.args
    );
}

#[test]
#[cfg(unix)]
fn prepare_docker_adds_rust_targets_in_src_tauri_when_the_type_is_tauri() {
    // Arrange: Tauri's CLI runs cargo in `src-tauri/`, whose `rust-toolchain.toml` rustup reads
    // from there; the pack holds the NDK `tauri android init` needs.
    use droidless_sdk::Kit;
    let pins = droidless_testkit::tools_pins().unwrap();
    let pack = serde_json::json!({
        "packages": [
            "platforms;android-36",
            format!("build-tools;{}", pins.build_tools),
            format!("ndk;{}", pins.ndk),
        ],
        "source": "download",
        "createdAt": "2023-01-01T00:00:00Z",
        "droidless": "0.0.0",
    })
    .to_string();
    let runner = tauri_in_docker(ScriptedProcessRunner::new().then(status(128)), "", &pack);
    let home = with_key(Home::new(&[]).with_runner(runner));
    let project = home.project(TAURI);
    // Act
    let ran = prepare(&home, &project, &["--docker"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let kit = kit_tag(Kit::NodeRust);
    let containers = containers(&home);
    let targets = containers
        .iter()
        .find(|container| {
            running(container, &kit)
                .first()
                .is_some_and(|arg| arg == "rustup")
        })
        .unwrap();
    assert_eq!(running(targets, &kit)[..3], ["rustup", "target", "add"]);
    assert!(
        has_pair(&targets.args, "-w", "/work/src-tauri"),
        "{:?}",
        targets.args
    );
}

#[test]
#[cfg(unix)]
fn prepare_docker_names_the_step_when_its_command_is_not_found() {
    // Arrange: 127 is the shell's "command not found", not a directory Docker cannot see.
    use droidless_sdk::Kit;
    let runner = docker_with(ScriptedProcessRunner::new(), &[Kit::Base]).then(status(127));
    let home = with_key(Home::new(&[]).with_runner(runner));
    let project = home.project(&[(
        "droidless.yml",
        b"type: gradle\nsigning:\n  uploadKey: MY_KEY\nprepare:\n  run: [\"./gen.sh\"]\n",
    )]);
    // Act
    let ran = prepare(&home, &project, &["--docker"]);
    // Assert
    assert_eq!(ran.code, 19, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[prepare] prepare.run: ./gen.sh failed with exit 127 — read its output above, fix \
             it, then run droidless run --project {} --docker --from prepare",
            hint(&project)
        )),
        "{}",
        ran.messages
    );
    let containers = containers(&home);
    assert_eq!(containers.len(), 1);
    assert_eq!(
        running(&containers[0], &kit_tag(Kit::Base)),
        ["sh", "-c", "./gen.sh"]
    );
    assert_eq!(bound(&containers[0]), fs::canonicalize(&project).unwrap());
    assert_no_secret(&home, &containers[0]);
    assert!(
        !project
            .join(".droidless")
            .join("build")
            .join("prepare")
            .exists()
    );
}

#[test]
#[cfg(unix)]
fn prepare_docker_runs_nothing_in_docker_when_there_is_no_step() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[("droidless.yml", b"type: gradle\n")]);
    // Act
    let ran = prepare(&home, &project, &["--docker", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.runner.ran().is_empty());
    assert_eq!(prepare_record(&project)["docker"], true);
}
