use std::path::{Path, PathBuf};

use droidless_core::{Command, Env, Output, ProcessRunner, Streams, SystemProcessRunner};
use droidless_sign::keystore_dir;
use droidless_testkit::{ScriptedProcessRunner, fake_sdk};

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

// `clean --all` and Docker (M7b D13): every `docker` command is answered by the scripted runner.

const OLD_IMAGE: &str = "droidless:0.0.0-jdk17-0123456789ab";
const NEW_IMAGE: &str = "droidless:0.0.0-jdk21-ba9876543210";

fn answered(status: i32, stdout: &str) -> Output {
    Output {
        status,
        stdout: stdout.as_bytes().to_vec().into(),
        stderr: Default::default(),
    }
}

/// A daemon that answers, lists droidless's two images and has both of its M7b volumes; then
/// `more`, in turn.
fn docker_with_both_volumes(more: &[(i32, &str)]) -> ScriptedProcessRunner {
    docker_with_volumes("droidless-gradle\ndroidless-sdk\n", more)
}

/// A daemon that answers, lists droidless's two images and the volumes `listed`; then `more`, in
/// turn.
fn docker_with_volumes(listed: &str, more: &[(i32, &str)]) -> ScriptedProcessRunner {
    let runner = ScriptedProcessRunner::new()
        .then(answered(0, "linux\n"))
        .then(answered(0, &format!("{OLD_IMAGE}\n{NEW_IMAGE}\n")))
        .then(answered(0, listed));
    more.iter().fold(runner, |runner, (status, stdout)| {
        runner.then(answered(*status, stdout))
    })
}

/// `docker volume ls` of droidless's volumes, as `clean --all` asks it (M8 D15).
const VOLUME_LS: [&str; 6] = [
    "volume",
    "ls",
    "--filter",
    "name=droidless-",
    "--format",
    "{{.Name}}",
];

/// The arguments of each `docker` command that ran.
fn docker_args(home: &Home) -> Vec<Vec<String>> {
    home.runner
        .ran()
        .into_iter()
        .map(|command| command.args)
        .collect()
}

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn clean_all_removes_images_and_gradle_volume_and_asks_again_when_a_pack_exists() {
    // Arrange: the pack's size, then four removals.
    let runner = docker_with_both_volumes(&[(0, "1.234GB"), (0, ""), (0, ""), (0, ""), (0, "")]);
    let home = Home::new(&[]).with_runner(runner);
    let project = built(&home);
    let cache = cached(&home, 2048);
    // Act
    let ran = clean(&home, &project, &["--all"], true, "y\ny\n");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let first = format!(
        "Remove droidless's cache (2.0 KiB) at {}, the images {OLD_IMAGE} and {NEW_IMAGE} and the \
         Gradle volume droidless-gradle?",
        cache.display()
    );
    assert!(ran.messages.contains(&first), "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "Remove the SDK pack droidless-sdk? You accepted its licences; filling it again \
             downloads 1234 MB."
        ),
        "{}",
        ran.messages
    );
    let ran_args = docker_args(&home);
    assert_eq!(
        ran_args[0],
        args(&["version", "--format", "{{.Server.Os}}"])
    );
    assert_eq!(
        ran_args[1],
        args(&[
            "image",
            "ls",
            "--filter",
            "reference=droidless:*",
            "--format",
            "{{.Repository}}:{{.Tag}}",
        ])
    );
    assert_eq!(ran_args[2], args(&VOLUME_LS));
    assert_eq!(ran_args[3][..2], args(&["system", "df"]));
    assert_eq!(
        ran_args[4..],
        [
            args(&["image", "rm", OLD_IMAGE]),
            args(&["image", "rm", NEW_IMAGE]),
            args(&["volume", "rm", "droidless-gradle"]),
            args(&["volume", "rm", "droidless-sdk"]),
        ]
    );
    let json = ran.json();
    assert_eq!(json["docker"], true);
    assert_eq!(json["images"], serde_json::json!([OLD_IMAGE, NEW_IMAGE]));
    assert_eq!(
        json["volumes"],
        serde_json::json!(["droidless-gradle", "droidless-sdk"])
    );
    assert!(!cache.exists());
    assert!(!build_dir(&project).exists());
}

#[test]
fn clean_all_keeps_the_pack_when_the_second_question_is_declined() {
    // Arrange
    let runner = docker_with_both_volumes(&[(0, "512MB"), (0, ""), (0, ""), (0, "")]);
    let home = Home::new(&[]).with_runner(runner);
    let project = built(&home);
    let cache = cached(&home, 10);
    // Act
    let ran = clean(&home, &project, &["--all"], true, "y\nn\n");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let ran_args = docker_args(&home);
    assert!(
        !ran_args.contains(&args(&["volume", "rm", "droidless-sdk"])),
        "{ran_args:?}"
    );
    assert_eq!(
        ran_args.last().unwrap(),
        &args(&["volume", "rm", "droidless-gradle"])
    );
    assert_eq!(
        ran.json()["volumes"],
        serde_json::json!(["droidless-gradle"])
    );
    assert!(!cache.exists());
}

#[test]
fn clean_all_removes_the_cache_and_skips_docker_when_docker_is_not_running() {
    // Arrange
    let runner = ScriptedProcessRunner::new().then(Output {
        status: 1,
        stdout: Default::default(),
        stderr: b"Cannot connect to the Docker daemon".to_vec().into(),
    });
    let home = Home::new(&[]).with_runner(runner);
    let project = built(&home);
    let cache = cached(&home, 10);
    // Act
    let ran = clean(&home, &project, &["--all", "--yes"], false, "");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!cache.exists());
    assert!(!build_dir(&project).exists());
    assert!(
        ran.messages.contains(
            "Docker is not running, so droidless's images and volumes, if any, are left."
        ),
        "{}",
        ran.messages
    );
    assert_eq!(home.runner.ran().len(), 1);
    let json = ran.json();
    assert_eq!(json["docker"], false);
    assert_eq!(json["images"], serde_json::json!([]));
    assert_eq!(json["volumes"], serde_json::json!([]));
}

#[test]
fn clean_all_lists_the_images_without_removing_them_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_runner(docker_with_both_volumes(&[]));
    let project = built(&home);
    let cache = cached(&home, 10);
    // Act
    let ran = clean(&home, &project, &["--all", "--dry-run"], false, "");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.runner.ran().len(), 3);
    assert!(cache.exists());
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["docker"], true);
    assert_eq!(json["images"], serde_json::json!([OLD_IMAGE, NEW_IMAGE]));
    assert_eq!(
        json["volumes"],
        serde_json::json!(["droidless-gradle", "droidless-sdk"])
    );
    assert_eq!(json["removed"], serde_json::json!([]));
}

#[test]
fn clean_all_yes_removes_the_pack_without_asking_when_a_pack_exists() {
    // Arrange: `--yes` answers the second question too, which is droidless's own (pre-flight 38).
    let runner = docker_with_both_volumes(&[(0, "900kB"), (0, ""), (0, ""), (0, ""), (0, "")]);
    let home = Home::new(&[]).with_runner(runner);
    let project = built(&home);
    cached(&home, 10);
    // Act
    let ran = clean(&home, &project, &["--all", "--yes"], false, "");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        docker_args(&home).last().unwrap(),
        &args(&["volume", "rm", "droidless-sdk"])
    );
}

#[test]
fn clean_never_asks_docker_when_all_is_not_given() {
    // Arrange
    let home = Home::new(&[]);
    let project = built(&home);
    // Act
    let ran = clean(&home, &project, &[], false, "");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.runner.ran().is_empty());
    assert_eq!(ran.json()["docker"], false);
}

/// What `docker volume ls --filter name=droidless-` lists: every volume of M7b and M8 D15, and one
/// whose name only holds `droidless-`, which is not droidless's.
const ALL_VOLUMES: &str = "droidless-cargo\ndroidless-gradle\ndroidless-node-0123456789ab\n\
                           droidless-npm\ndroidless-rustup-a1b2c3d4e5f6\ndroidless-sdk\n\
                           my-droidless-cache\n";

#[test]
fn clean_all_removes_the_npm_cargo_rustup_and_node_volumes_when_they_exist() {
    // Arrange: the pack's size, then two images and six volumes removed.
    let more = [
        (0, "1GB"),
        (0, ""),
        (0, ""),
        (0, ""),
        (0, ""),
        (0, ""),
        (0, ""),
        (0, ""),
        (0, ""),
    ];
    let home = Home::new(&[]).with_runner(docker_with_volumes(ALL_VOLUMES, &more));
    let project = built(&home);
    cached(&home, 10);
    // Act
    let ran = clean(&home, &project, &["--all", "--yes"], false, "");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let ran_args = docker_args(&home);
    assert_eq!(ran_args[2], args(&VOLUME_LS));
    assert_eq!(
        ran_args[4..],
        [
            args(&["image", "rm", OLD_IMAGE]),
            args(&["image", "rm", NEW_IMAGE]),
            args(&["volume", "rm", "droidless-cargo"]),
            args(&["volume", "rm", "droidless-gradle"]),
            args(&["volume", "rm", "droidless-node-0123456789ab"]),
            args(&["volume", "rm", "droidless-npm"]),
            args(&["volume", "rm", "droidless-rustup-a1b2c3d4e5f6"]),
            args(&["volume", "rm", "droidless-sdk"]),
        ]
    );
    assert_eq!(
        ran.json()["volumes"],
        serde_json::json!([
            "droidless-cargo",
            "droidless-gradle",
            "droidless-node-0123456789ab",
            "droidless-npm",
            "droidless-rustup-a1b2c3d4e5f6",
            "droidless-sdk"
        ])
    );
}

#[test]
fn clean_all_dry_run_lists_the_kit_volumes_without_removing_them_when_they_exist() {
    // Arrange
    let home = Home::new(&[]).with_runner(docker_with_volumes(ALL_VOLUMES, &[]));
    let project = built(&home);
    // Act
    let ran = clean(&home, &project, &["--all", "--dry-run"], false, "");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.runner.ran().len(), 3);
    assert_eq!(
        ran.json()["volumes"],
        serde_json::json!([
            "droidless-cargo",
            "droidless-gradle",
            "droidless-node-0123456789ab",
            "droidless-npm",
            "droidless-rustup-a1b2c3d4e5f6",
            "droidless-sdk"
        ])
    );
}

#[test]
fn clean_all_dry_run_names_the_kit_volumes_after_the_gradle_volume_when_they_exist() {
    // Arrange
    let home = Home::new(&[]).with_runner(docker_with_volumes(ALL_VOLUMES, &[]));
    let project = built(&home);
    let path = project.display().to_string();
    // Act
    let ran = home.run_typing(
        &["clean", "--project", &path, "--all", "--dry-run"],
        false,
        "",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out.contains(
            "the Gradle volume droidless-gradle, the volumes droidless-cargo, \
             droidless-node-0123456789ab, droidless-npm and droidless-rustup-a1b2c3d4e5f6 and \
             after a question of its own, the SDK pack droidless-sdk."
        ),
        "{}",
        ran.out
    );
}

/// The overlay `shop` of `<home>/project`, its work copy holding a build directory.
fn overlay_built(home: &Home) -> (PathBuf, PathBuf) {
    home.project(&[]);
    let overlay = home.overlay(
        "shop",
        "type: gradle\npackage: com.example.app\nsource: ../project\n",
        &[],
    );
    let work = home.work_copy("shop");
    let kept = build_dir(&work).join("build");
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join("app.aab"), b"bundle").unwrap();
    (overlay, work)
}

#[test]
fn clean_is_exit_19_and_removes_nothing_when_another_droidless_holds_the_work_copy_lock() {
    // Arrange
    let home = Home::new(&[]);
    let (overlay, work) = overlay_built(&home);
    let lock = work.join(".droidless").join("lock");
    std::fs::write(&lock, b"").unwrap();
    let path = overlay.display().to_string();
    // Act
    let ran = home.run(&["clean", "--config", &path], false);
    // Assert
    assert_eq!(ran.code, 19, "{}", ran.messages);
    assert!(
        ran.messages.contains(&format!(
            "[prepare] another droidless is using {}",
            work.display()
        )),
        "{}",
        ran.messages
    );
    assert!(build_dir(&work).join("build").join("app.aab").exists());
    assert!(lock.exists());
}

#[test]
fn clean_removes_the_work_copy_build_and_leaves_no_lock_when_config_names_an_overlay() {
    // Arrange
    let home = Home::new(&[]);
    let (overlay, work) = overlay_built(&home);
    let path = overlay.display().to_string();
    // Act
    let ran = home.run(&["clean", "--config", &path], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!build_dir(&work).exists());
    assert!(!work.join(".droidless").join("lock").exists());
}

#[test]
fn clean_makes_no_work_copy_when_config_names_an_overlay_never_prepared() {
    // Arrange
    let home = Home::new(&[]);
    home.project(&[]);
    let overlay = home.overlay(
        "shop",
        "type: gradle\npackage: com.example.app\nsource: ../project\n",
        &[],
    );
    let path = overlay.display().to_string();
    // Act
    let ran = home.run(&["clean", "--config", &path], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!home.work_copy("shop").exists());
}
