use std::path::{Path, PathBuf};

use droidless_core::{Command, Env, ProcessRunner, Streams, SystemProcessRunner};
use droidless_sign::keystore_dir;
use droidless_testkit::fake_sdk;

use crate::home::{Home, Ran};

/// The pid of a process that has ended and been reaped.
fn dead_pid() -> u32 {
    let runner = SystemProcessRunner::new(Env::from_process());
    let program = Env::current_program().unwrap();
    let command = Command::new(program.to_string_lossy().into_owned())
        .arg("--list")
        .streams(Streams::Null);
    let mut child = runner.spawn(&command).unwrap();
    let pid = child.id();
    assert_eq!(child.wait().unwrap(), 0);
    pid
}

/// A project with a build directory holding one file.
fn built(home: &Home) -> PathBuf {
    home.project(&[
        ("droidless.yml", b"package: com.example.app\n"),
        (".droidless/build/build/app.aab", b"bundle"),
    ])
}

/// `<cache>/downloads/tools.zip`, `size` bytes.
fn cached(home: &Home, size: usize) -> PathBuf {
    let dir = home.dirs.cache.join("downloads");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("tools.zip"), vec![7u8; size]).unwrap();
    home.dirs.cache.clone()
}

fn clean(home: &Home, project: &Path, extra: &[&str], terminal: bool, typed: &str) -> Ran {
    let path = project.display().to_string();
    let mut args = vec!["clean", "--project", &path, "--json"];
    args.extend_from_slice(extra);
    home.run_typing(&args, terminal, typed)
}

fn build_dir(project: &Path) -> PathBuf {
    project.join(".droidless").join("build")
}

#[test]
fn clean_removes_the_build_directory_without_asking_when_all_is_not_given() {
    // Arrange
    let home = Home::new(&[]);
    let project = built(&home);
    let cache = cached(&home, 10);
    // Act
    let ran = clean(&home, &project, &[], false, "");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!build_dir(&project).exists());
    assert!(cache.exists());
    assert_eq!(ran.json()["removed"].as_array().unwrap().len(), 1);
}

#[test]
fn clean_is_exit_0_and_removes_nothing_when_there_is_no_build_directory() {
    // Arrange
    let home = Home::new(&[]);
    let project = home.project(&[("droidless.yml", b"package: com.example.app\n")]);
    // Act
    let ran = clean(&home, &project, &[], false, "");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["removed"], serde_json::json!([]));
}

#[test]
fn clean_all_is_exit_23_and_removes_nothing_when_no_input() {
    // Arrange
    let home = Home::new(&[]);
    let project = built(&home);
    let cache = cached(&home, 10);
    // Act
    let ran = clean(&home, &project, &["--all", "--no-input"], true, "");
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(build_dir(&project).exists());
    assert!(cache.join("downloads").exists());
}

#[test]
fn clean_all_lists_and_removes_nothing_when_dry_run() {
    // Arrange
    let home = Home::new(&[]);
    let project = built(&home);
    let cache = cached(&home, 10);
    // Act
    let ran = clean(&home, &project, &["--all", "--dry-run"], false, "");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(build_dir(&project).exists());
    assert!(cache.join("downloads").exists());
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["removed"], serde_json::json!([]));
    assert_eq!(json["wouldRemove"].as_array().unwrap().len(), 2);
}

#[test]
fn clean_all_asks_with_the_cache_size_and_removes_it_when_the_answer_is_yes() {
    // Arrange
    let home = Home::new(&[]);
    let project = built(&home);
    let cache = cached(&home, 2048);
    // Act
    let ran = clean(&home, &project, &["--all"], true, "y\n");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let question = format!("Remove droidless's cache (2.0 KiB) at {}?", cache.display());
    assert!(ran.messages.contains(&question), "{}", ran.messages);
    assert!(!cache.exists());
    assert!(!build_dir(&project).exists());
}

#[test]
fn clean_all_removes_nothing_when_the_answer_is_no() {
    // Arrange
    let home = Home::new(&[]);
    let project = built(&home);
    let cache = cached(&home, 10);
    // Act
    let ran = clean(&home, &project, &["--all"], true, "n\n");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(cache.join("downloads").exists());
    assert!(build_dir(&project).exists());
    assert_eq!(ran.json()["removed"], serde_json::json!([]));
}

#[test]
fn clean_never_touches_the_sdk_when_all() {
    // Arrange
    let home = Home::new(&[]).with_tools();
    let managed = home.dirs.data.join("sdk");
    fake_sdk(&managed, &["platforms;android-36"]).unwrap();
    let project = built(&home);
    cached(&home, 10);
    // Act
    let ran = clean(&home, &project, &["--all", "--yes"], false, "");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!home.dirs.cache.exists());
    assert!(home.sdk_dir().join("platforms").join("android-36").exists());
    assert!(managed.join("platforms").join("android-36").exists());
    assert!(home.dir.path().join("jdk").join("release").exists());
}

#[test]
fn clean_removes_only_the_stale_keystore_when_a_live_one_and_another_file_are_there() {
    // Arrange
    let home = Home::new(&[]);
    let project = built(&home);
    let keys = keystore_dir(&home.dirs).unwrap();
    let stale = keys.join(format!(
        "droidless-sign-{}-00112233aabbccdd.p12",
        dead_pid()
    ));
    let live = keys.join(format!(
        "droidless-sign-{}-00112233aabbccdd.p12",
        std::process::id()
    ));
    let other = keys.join("notes.txt");
    for path in [&stale, &live, &other] {
        std::fs::write(path, b"x").unwrap();
    }
    // Act
    let ran = clean(&home, &project, &[], false, "");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!stale.exists());
    assert!(live.exists());
    assert!(other.exists());
    assert_eq!(ran.json()["staleKeystores"], 1);
}

#[test]
fn clean_leaves_a_stale_keystore_when_dry_run() {
    // Arrange
    let home = Home::new(&[]);
    let project = built(&home);
    let keys = keystore_dir(&home.dirs).unwrap();
    let stale = keys.join(format!(
        "droidless-sign-{}-00112233aabbccdd.p12",
        dead_pid()
    ));
    std::fs::write(&stale, b"x").unwrap();
    // Act
    let ran = clean(&home, &project, &["--dry-run"], false, "");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(stale.exists());
    assert!(build_dir(&project).exists());
}

/// A project whose parent, the scratch home, holds `build/precious`.
#[cfg(unix)]
fn beside_precious(home: &Home) -> (PathBuf, PathBuf) {
    let project = home.project(&[("droidless.yml", b"package: com.example.app\n")]);
    let precious = home.dir.path().join("build").join("precious");
    std::fs::create_dir_all(precious.parent().unwrap()).unwrap();
    std::fs::write(&precious, b"keep").unwrap();
    (project, precious)
}

#[cfg(unix)]
#[test]
fn clean_is_exit_10_and_removes_nothing_outside_when_droidless_links_to_the_parent() {
    // Arrange
    let home = Home::new(&[]);
    let (project, precious) = beside_precious(&home);
    std::os::unix::fs::symlink("..", project.join(".droidless")).unwrap();
    // Act
    let ran = clean(&home, &project, &[], false, "");
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(
        ran.messages.contains(".droidless is a symlink — "),
        "{}",
        ran.messages
    );
    assert!(precious.exists());
}

#[cfg(unix)]
#[test]
fn clean_is_exit_10_and_removes_nothing_outside_when_the_build_dir_is_a_symlink() {
    // Arrange
    let home = Home::new(&[]);
    let (project, precious) = beside_precious(&home);
    std::fs::create_dir_all(project.join(".droidless")).unwrap();
    let elsewhere = home.dir.path().join("build");
    std::os::unix::fs::symlink(&elsewhere, build_dir(&project)).unwrap();
    // Act
    let ran = clean(&home, &project, &[], false, "");
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(
        ran.messages.contains("build is a symlink — "),
        "{}",
        ran.messages
    );
    assert!(precious.exists());
    assert!(elsewhere.exists());
}
