use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use droidless_core::{Command, Output, child_env, fs};
use droidless_sys::cleanup::is_registered;
use droidless_testkit::ScriptedProcessRunner;

use crate::home::{Home, Ran};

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
    Path::new(&command.program)
        .file_stem()
        .is_some_and(|stem| stem == "sh")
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
    let home = Home::new(&[]);
    let project = home.project(&[("droidless.yml", b"type: react-native\n")]);
    // Act
    let ran = prepare(&home, &project, &[]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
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
        ran.messages.contains(
            "[prepare] prepare.run: exit 3 failed with exit 3 — read its output above, fix it, \
             then run droidless run --from prepare"
        ),
        "{}",
        ran.messages
    );
    assert_eq!(home.runner.ran().len(), 2);
    let build = project.join(".droidless").join("build");
    assert!(!build.join("prepare").exists());
    assert!(!build.join("prepare.partial").exists());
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
fn prepare_is_exit_19_in_docker_when_the_type_is_not_gradle() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[("droidless.yml", b"type: tauri\n")]);
    let path = project.display().to_string();
    // Act
    let ran = home.run(
        &["run", "--project", &path, "--docker", "--to", "prepare"],
        false,
    );
    // Assert
    assert_eq!(ran.code, 19, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[prepare] droidless prepares a tauri project in Docker from milestone 8's last step \
             — leave out --docker"
        ),
        "{}",
        ran.messages
    );
    assert!(home.runner.ran().is_empty());
    assert!(!project.join(".droidless").exists());
}

#[test]
fn prepare_json_names_the_gradle_dir_when_the_type_is_tauri() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[("droidless.yml", b"type: tauri\n")]);
    // Act
    let ran = prepare(&home, &project, &["--json"]);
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
