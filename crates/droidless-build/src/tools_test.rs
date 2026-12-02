use droidless_manifest::ProjectType;
use droidless_testkit::ScriptedProcessRunner;

use super::*;

fn row(name: &str, found: bool, fix: Option<&str>) -> ToolStatus {
    ToolStatus {
        name: name.to_owned(),
        found,
        version: found.then(|| "1.0.0".to_owned()),
        fix: fix.map(str::to_owned),
        cause: None,
    }
}

#[test]
fn tool_report_is_empty_and_runs_nothing_when_the_type_is_gradle() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    let runner = ScriptedProcessRunner::new();

    // Act
    let report = tool_report(ProjectType::Gradle, Probe::at(project.path()), &runner);

    // Assert
    assert!(report.is_empty());
    assert!(runner.ran().is_empty());
}

#[test]
fn require_tools_passes_when_every_tool_is_found() {
    // Arrange
    let report = [row("node", true, None)];

    // Act
    let checked = require_tools(&report);

    // Assert
    assert!(checked.is_ok());
}

#[test]
fn require_tools_is_exit_19_naming_the_first_missing_tool_when_two_are_missing() {
    // Arrange
    let report = [
        row("node", true, None),
        row(
            "corepack",
            false,
            Some("install it with npm install -g corepack, or use Node.js 24"),
        ),
        row("other", false, Some("install it")),
    ];

    // Act
    let error = require_tools(&report).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        "[prepare] corepack is not on PATH — install it with npm install -g corepack, or use \
         Node.js 24"
    );
}

#[test]
fn tool_status_serializes_its_four_fields_when_shown_as_json() {
    // Arrange
    let status = row("node", true, None);

    // Act
    let json = serde_json::to_value(&status).unwrap();

    // Assert
    assert_eq!(
        json,
        serde_json::json!({"name": "node", "found": true, "version": "1.0.0", "fix": null})
    );
}

fn version(text: &str) -> droidless_core::Output {
    droidless_core::Output {
        status: 0,
        stdout: text.as_bytes().to_vec().into(),
        stderr: Vec::new().into(),
    }
}

#[test]
fn tool_report_asks_node_alone_when_react_native_installs_with_npm() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("package.json"), "{}").unwrap();
    std::fs::write(project.path().join("package-lock.json"), "{}").unwrap();
    let runner = ScriptedProcessRunner::new().then(version("v24.11.1\n"));

    // Act
    let report = tool_report(ProjectType::ReactNative, Probe::at(project.path()), &runner);

    // Assert
    assert_eq!(
        report,
        [ToolStatus {
            name: "node".to_owned(),
            found: true,
            version: Some("v24.11.1".to_owned()),
            fix: None,
            cause: None,
        }]
    );
    let ran = runner.ran();
    assert_eq!(ran.len(), 1);
    assert_eq!(
        std::path::Path::new(&ran[0].program).file_stem().unwrap(),
        "node"
    );
    assert_eq!(ran[0].args, ["--version"]);
}

#[test]
fn tool_report_asks_corepack_too_when_react_native_has_a_pnpm_lockfile() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    std::fs::write(project.path().join("package.json"), "{}").unwrap();
    std::fs::write(project.path().join("pnpm-lock.yaml"), "").unwrap();
    let runner = ScriptedProcessRunner::new()
        .then(version("v25.2.0\n"))
        .then(droidless_core::Output {
            status: 127,
            stdout: Vec::new().into(),
            stderr: Vec::new().into(),
        });

    // Act
    let report = tool_report(ProjectType::ReactNative, Probe::at(project.path()), &runner);
    let error = require_tools(&report).unwrap_err();

    // Assert
    assert_eq!(report.len(), 2);
    assert!(report[0].found);
    assert_eq!(report[1].name, "corepack");
    assert!(!report[1].found);
    assert_eq!(
        error.to_string(),
        "[prepare] corepack is not on PATH — install it with npm install -g corepack, or use \
         Node.js 24"
    );
}

#[test]
fn tool_report_marks_node_missing_when_it_cannot_be_run() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    let runner = ScriptedProcessRunner::new();

    // Act
    let report = tool_report(ProjectType::ReactNative, Probe::at(project.path()), &runner);
    let error = require_tools(&report).unwrap_err();

    // Assert
    assert_eq!(report.len(), 1);
    assert!(!report[0].found);
    assert_eq!(report[0].version, None);
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        "[prepare] node is not on PATH — install Node.js 22 or later"
    );
}

/// `rustup target list --installed` answering `targets`, one per line.
fn installed(targets: &[&str]) -> droidless_core::Output {
    version(
        &targets
            .iter()
            .map(|target| format!("{target}\n"))
            .collect::<String>(),
    )
}

/// A Tauri app with a JavaScript side that installs with npm, its CLI from `node_modules`.
fn tauri_app() -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    std::fs::write(
        project.path().join("package.json"),
        r#"{"devDependencies": {"@tauri-apps/cli": "^2"}}"#,
    )
    .unwrap();
    std::fs::write(project.path().join("package-lock.json"), "{}").unwrap();
    std::fs::create_dir(project.path().join("src-tauri")).unwrap();
    project
}

#[test]
fn tool_report_asks_node_then_rustup_for_the_targets_when_the_type_is_tauri() {
    // Arrange
    let project = tauri_app();
    let runner = ScriptedProcessRunner::new()
        .then(version("v24.11.1\n"))
        .then(installed(&[
            "aarch64-apple-darwin",
            "aarch64-linux-android",
            "armv7-linux-androideabi",
            "i686-linux-android",
            "x86_64-linux-android",
        ]));

    // Act
    let report = tool_report(ProjectType::Tauri, Probe::at(project.path()), &runner);

    // Assert
    let names: Vec<&str> = report.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, ["node", "@tauri-apps/cli", "rust targets"]);
    assert!(report.iter().all(|row| row.found && row.fix.is_none()));
    assert!(require_tools(&report).is_ok());
    let ran = runner.ran();
    assert_eq!(ran.len(), 2);
    assert_eq!(
        std::path::Path::new(&ran[1].program).file_stem().unwrap(),
        "rustup"
    );
    assert_eq!(ran[1].args, ["target", "list", "--installed"]);
    assert_eq!(
        ran[1].cwd.as_deref(),
        Some(project.path().join("src-tauri").as_path())
    );
}

#[test]
fn require_tools_names_rustup_target_add_when_a_tauri_target_is_missing() {
    // Arrange
    let project = tauri_app();
    let runner = ScriptedProcessRunner::new()
        .then(version("v24.11.1\n"))
        .then(installed(&[
            "aarch64-linux-android",
            "x86_64-linux-android",
        ]));
    let report = tool_report(ProjectType::Tauri, Probe::at(project.path()), &runner);

    // Act
    let error = require_tools(&report).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        "[prepare] the Rust targets armv7-linux-androideabi i686-linux-android are not installed \
         — run rustup target add armv7-linux-androideabi i686-linux-android"
    );
    assert_eq!(
        report[2].fix.as_deref(),
        Some("run rustup target add armv7-linux-androideabi i686-linux-android")
    );
}

#[test]
fn tool_report_has_no_target_row_when_rustup_does_not_answer() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    let runner = ScriptedProcessRunner::new().then(version("tauri-cli 2.13.0\n"));

    // Act
    let report = tool_report(ProjectType::Tauri, Probe::at(project.path()), &runner);

    // Assert
    let names: Vec<&str> = report.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, ["cargo tauri"]);
    let ran = runner.ran();
    assert_eq!(ran.len(), 2);
    assert_eq!(ran[1].cwd.as_deref(), Some(project.path()));
}

#[test]
fn tool_report_finds_the_npm_cli_without_running_it_when_package_json_names_it() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    std::fs::write(
        project.path().join("package.json"),
        r#"{"dependencies": {"@tauri-apps/cli": "^2"}}"#,
    )
    .unwrap();
    std::fs::write(project.path().join("package-lock.json"), "{}").unwrap();
    let runner = ScriptedProcessRunner::new().then(version("v24.11.1\n"));

    // Act
    let report = tool_report(ProjectType::Tauri, Probe::at(project.path()), &runner);

    // Assert
    assert_eq!(report.len(), 2);
    assert_eq!(
        report[1],
        ToolStatus {
            name: "@tauri-apps/cli".to_owned(),
            found: true,
            version: None,
            fix: None,
            cause: None,
        }
    );
    let programs: Vec<String> = runner
        .ran()
        .iter()
        .map(|command| {
            std::path::Path::new(&command.program)
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(programs, ["node", "rustup"]);
}

#[test]
fn tool_report_asks_cargo_tauri_when_package_json_names_no_tauri_cli() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir(project.path().join("src-tauri")).unwrap();
    let runner = ScriptedProcessRunner::new().then(droidless_core::Output {
        status: 101,
        stdout: Vec::new().into(),
        stderr: b"error: no such command: `tauri`\n".to_vec().into(),
    });

    // Act
    let report = tool_report(ProjectType::Tauri, Probe::at(project.path()), &runner);
    let error = require_tools(&report).unwrap_err();

    // Assert
    assert_eq!(report.len(), 1);
    assert_eq!(report[0].name, "cargo tauri");
    assert!(!report[0].found);
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        "[prepare] cargo tauri does not answer, and package.json names no @tauri-apps/cli — add \
         @tauri-apps/cli to devDependencies, or run cargo install tauri-cli --locked"
    );
    let ran = runner.ran();
    assert_eq!(
        std::path::Path::new(&ran[0].program).file_stem().unwrap(),
        "cargo"
    );
    assert_eq!(ran[0].args, ["tauri", "--version"]);
    assert_eq!(ran[0].cwd.as_deref(), Some(project.path()));
}

#[test]
fn tool_status_keeps_its_cause_out_of_json_when_it_has_one() {
    // Arrange
    let status = ToolStatus {
        cause: Some("the Rust targets x are not installed".to_owned()),
        ..row("rust targets", false, Some("run rustup target add x"))
    };

    // Act
    let json = serde_json::to_value(&status).unwrap();

    // Assert
    assert_eq!(
        json,
        serde_json::json!({
            "name": "rust targets",
            "found": false,
            "version": null,
            "fix": "run rustup target add x",
        })
    );
}

#[test]
fn cargo_tool_report_asks_cargo_ndk_then_the_targets_of_its_abis_when_the_type_is_cargo() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    let runner = ScriptedProcessRunner::new()
        .then(version("cargo-ndk 4.1.2\n"))
        .then(version("aarch64-linux-android\naarch64-apple-darwin\n"));

    // Act
    let report = cargo_tool_report(
        &[crate::Abi::Arm64V8a, crate::Abi::X86],
        Probe::at(project.path()),
        &runner,
    );
    let error = require_tools(&report).unwrap_err();

    // Assert
    let names: Vec<&str> = report.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, ["cargo-ndk", "rust targets"]);
    assert_eq!(report[0].version.as_deref(), Some("cargo-ndk 4.1.2"));
    assert_eq!(
        error.to_string(),
        "[prepare] the Rust targets i686-linux-android are not installed — run rustup target \
         add i686-linux-android"
    );
    let ran = runner.ran();
    assert_eq!(
        std::path::Path::new(&ran[0].program).file_stem().unwrap(),
        "cargo"
    );
    assert_eq!(ran[0].args, ["ndk", "--version"]);
    assert_eq!(ran[0].cwd.as_deref(), Some(project.path()));
    assert_eq!(ran[1].args, ["target", "list", "--installed"]);
    assert_eq!(ran[1].cwd.as_deref(), Some(project.path()));
}

#[test]
fn require_tools_says_cargo_ndk_is_not_installed_when_cargo_ndk_does_not_answer() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    let runner = ScriptedProcessRunner::new().then(droidless_core::Output {
        status: 101,
        stdout: Vec::new().into(),
        stderr: Vec::new().into(),
    });

    // Act
    let report = tool_report(ProjectType::Cargo, Probe::at(project.path()), &runner);
    let error = require_tools(&report).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        "[prepare] cargo-ndk is not installed — run cargo install cargo-ndk --locked"
    );
    let json = serde_json::to_value(&report[0]).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "name": "cargo-ndk",
            "found": false,
            "version": null,
            "fix": "run cargo install cargo-ndk --locked",
        })
    );
}

#[test]
fn tool_report_asks_the_default_abis_targets_when_the_type_is_cargo() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    let runner = ScriptedProcessRunner::new()
        .then(version("cargo-ndk 4.1.2\n"))
        .then(version(
            "aarch64-linux-android\narmv7-linux-androideabi\nx86_64-linux-android\n",
        ));

    // Act
    let report = tool_report(ProjectType::Cargo, Probe::at(project.path()), &runner);

    // Assert
    assert_eq!(report.len(), 2);
    assert!(report.iter().all(|row| row.found), "{report:?}");
}

#[test]
fn unprepared_cwd_is_the_nearest_existing_dir_above_the_work_copy_when_nothing_pins_rust() {
    // Arrange
    let home = tempfile::tempdir().unwrap();
    let source = home.path().join("app");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(home.path().join("rust-toolchain.toml"), "[toolchain]\n").unwrap();
    let cache = home.path().join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    let work = cache.join("work").join("app").join("mobile");

    // Act
    let cwd = unprepared_cwd(&source.join("mobile"), &source, &work);

    // Assert
    assert_eq!(cwd, cache);
}

#[test]
fn unprepared_cwd_is_the_source_project_when_a_toolchain_file_in_the_source_pins_rust() {
    // Arrange
    let home = tempfile::tempdir().unwrap();
    let source = home.path().join("app");
    let files = source.join("mobile");
    std::fs::create_dir_all(files.join(SRC_TAURI)).unwrap();
    std::fs::write(files.join(SRC_TAURI).join("rust-toolchain"), "1.90\n").unwrap();
    let work = home
        .path()
        .join("cache")
        .join("work")
        .join("app")
        .join("mobile");

    // Act
    let cwd = unprepared_cwd(&files, &source, &work);

    // Assert
    assert_eq!(cwd, files);
}
