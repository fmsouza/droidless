use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::time::Duration;

#[cfg(unix)]
use droidless_core::{EnvPolicy, Streams};
use droidless_core::{Output, Stage, fs};
use droidless_testkit::ScriptedProcessRunner;
use tempfile::TempDir;

use super::*;

fn answered(status: i32, stdout: &[u8]) -> Output {
    Output {
        status,
        stdout: stdout.to_vec().into(),
        stderr: Vec::new().into(),
    }
}

/// A runner whose `git` says `source` is in a checkout, then lists `tracked`.
fn git(tracked: &[&str]) -> ScriptedProcessRunner {
    let listed: Vec<u8> = tracked
        .iter()
        .flat_map(|path| path.bytes().chain([0]))
        .collect();
    ScriptedProcessRunner::new()
        .then(answered(0, b"/checkout\n"))
        .then(answered(0, &listed))
}

/// A scratch directory holding the app's source and the cache the work copy lives in.
struct Scratch {
    dir: TempDir,
}

impl Scratch {
    fn new() -> Self {
        Self {
            dir: TempDir::new().unwrap(),
        }
    }

    /// The source `name`, with each of `files` written under it.
    fn source(&self, name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let root = self.dir.path().join(name);
        std::fs::create_dir_all(&root).unwrap();
        for (file, bytes) in files {
            let path = file
                .split('/')
                .fold(root.clone(), |path, part| path.join(part));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        root
    }

    fn work(&self) -> PathBuf {
        work_copy_path(&self.dir.path().join("cache"), "shop")
    }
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

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::symlink_metadata(path)
        .unwrap()
        .permissions()
        .mode()
        & 0o777
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn work_copy_path_is_under_the_cache_when_given_a_name() {
    // Arrange
    let cache = Path::new("cache");
    // Act
    let path = work_copy_path(cache, "shop");
    // Assert
    assert_eq!(path, cache.join("work").join("shop"));
}

#[cfg(unix)]
#[test]
fn sync_copies_tracked_files_and_keeps_the_executable_bit_when_the_work_copy_is_new() {
    // Arrange
    let scratch = Scratch::new();
    let source = scratch.source(
        "app",
        &[
            ("gradlew", b"#!/bin/sh\n"),
            ("settings.gradle", b"include ':app'\n"),
            ("app/build.gradle", b"plugins {}\n"),
            ("untracked.txt", b"not listed\n"),
        ],
    );
    set_mode(&source.join("gradlew"), 0o755);
    set_mode(&source.join("settings.gradle"), 0o600);
    let runner = git(&["app/build.gradle", "gradlew", "settings.gradle"]);
    let work = scratch.work();
    // Act
    let synced = sync(&runner, &source, &work, false).unwrap();
    // Assert
    assert_eq!((synced.copied, synced.removed, synced.unchanged), (3, 0, 0));
    assert_eq!(
        synced.tracked,
        [
            Path::new("app").join("build.gradle"),
            PathBuf::from("gradlew"),
            PathBuf::from("settings.gradle"),
        ]
    );
    assert_eq!(std::fs::read(work.join("gradlew")).unwrap(), b"#!/bin/sh\n");
    assert_eq!(
        std::fs::read(work.join("app").join("build.gradle")).unwrap(),
        b"plugins {}\n"
    );
    assert!(!work.join("untracked.txt").exists());
    assert_eq!(mode(&work.join("gradlew")), 0o755);
    assert_eq!(mode(&work.join("settings.gradle")), 0o644);
    let own = work.join(".droidless");
    let canonical = std::fs::canonicalize(&source).unwrap();
    assert_eq!(
        std::fs::read_to_string(own.join("source")).unwrap(),
        format!("{}\n", canonical.display())
    );
    assert_eq!(
        std::fs::read_to_string(own.join("synced")).unwrap(),
        "app/build.gradle\ngradlew\nsettings.gradle\n"
    );
    let ran = runner.ran();
    let shown = source.to_string_lossy().into_owned();
    assert_eq!(ran.len(), 2);
    assert_eq!(ran[0].args, ["-C", &shown, "rev-parse", "--show-toplevel"]);
    assert_eq!(ran[1].args, ["-C", &shown, "ls-files", "-z"]);
    for command in &ran {
        assert_eq!(command.program, "git");
        assert_eq!(command.env_policy, EnvPolicy::Tool);
        assert_eq!(command.streams, Streams::Captured);
        assert_eq!(command.timeout, Some(Duration::from_secs(60)));
    }
}

#[test]
fn sync_removes_a_file_untracked_since_the_last_sync_when_run_again() {
    // Arrange
    let scratch = Scratch::new();
    let source = scratch.source("app", &[("a.txt", b"a"), ("old/b.txt", b"b")]);
    let work = scratch.work();
    sync(&git(&["a.txt", "old/b.txt"]), &source, &work, false).unwrap();
    // Act
    let synced = sync(&git(&["a.txt"]), &source, &work, false).unwrap();
    // Assert
    assert_eq!((synced.copied, synced.removed, synced.unchanged), (0, 1, 1));
    assert!(work.join("a.txt").exists());
    assert!(!work.join("old").join("b.txt").exists());
    assert_eq!(
        std::fs::read_to_string(work.join(".droidless").join("synced")).unwrap(),
        "a.txt\n"
    );
}

#[test]
fn sync_keeps_node_modules_and_droidless_build_when_run_again() {
    // Arrange
    let scratch = Scratch::new();
    let source = scratch.source("app", &[("package.json", b"{}")]);
    let work = scratch.work();
    sync(&git(&["package.json"]), &source, &work, false).unwrap();
    let installed = work.join("node_modules").join("expo").join("index.js");
    std::fs::create_dir_all(installed.parent().unwrap()).unwrap();
    std::fs::write(&installed, b"module.exports = 1\n").unwrap();
    let built = work.join(".droidless").join("build").join("stage.json");
    std::fs::create_dir_all(built.parent().unwrap()).unwrap();
    std::fs::write(&built, b"{}").unwrap();
    // Act
    let synced = sync(&git(&["package.json"]), &source, &work, false).unwrap();
    // Assert
    assert_eq!((synced.copied, synced.removed, synced.unchanged), (0, 0, 1));
    assert_eq!(std::fs::read(&installed).unwrap(), b"module.exports = 1\n");
    assert_eq!(std::fs::read(&built).unwrap(), b"{}");
}

#[test]
fn sync_leaves_the_source_unchanged_when_it_copies() {
    // Arrange
    let scratch = Scratch::new();
    let source = scratch.source(
        "app",
        &[
            ("droidless.yml", b"type: gradle\n"),
            ("app/build.gradle", b"plugins {}\n"),
        ],
    );
    let before = tree(&source);
    let work = scratch.work();
    // Act
    sync(
        &git(&["app/build.gradle", "droidless.yml"]),
        &source,
        &work,
        false,
    )
    .unwrap();
    sync(&git(&["app/build.gradle"]), &source, &work, false).unwrap();
    // Assert
    assert_eq!(tree(&source), before);
    assert!(!source.join(".droidless").exists());
}

#[test]
fn sync_is_exit_19_when_the_work_copy_came_from_another_source() {
    // Arrange
    let scratch = Scratch::new();
    let first = scratch.source("first", &[("a.txt", b"a")]);
    let second = scratch.source("second", &[("a.txt", b"other")]);
    let work = scratch.work();
    sync(&git(&["a.txt"]), &first, &work, false).unwrap();
    // Act
    let error = sync(&git(&["a.txt"]), &second, &work, false).unwrap_err();
    // Assert
    let canonical = |path: &Path| std::fs::canonicalize(path).unwrap();
    assert_eq!(error.stage(), Stage::Prepare);
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        format!(
            "[prepare] the work copy {} was synced from {}, not {} — rename one overlay file, \
             or remove {}",
            work.display(),
            canonical(&first).display(),
            canonical(&second).display(),
            work.display()
        )
    );
    assert_eq!(std::fs::read(work.join("a.txt")).unwrap(), b"a");
}

#[test]
fn sync_refuses_when_the_work_copy_is_inside_the_source() {
    // Arrange
    let scratch = Scratch::new();
    let source = scratch.source("app", &[("a.txt", b"a")]);
    let work = source.join(".cache").join("work").join("shop");
    let runner = git(&["a.txt"]);
    let variable = if cfg!(windows) {
        "LOCALAPPDATA"
    } else {
        "XDG_CACHE_HOME"
    };
    // Act
    let error = sync(&runner, &source, &work, false).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        format!(
            "[prepare] the work copy {} is inside the overlay's source {} — point droidless's \
             cache ({variable}) at a directory outside {}",
            work.display(),
            std::fs::canonicalize(&source).unwrap().display(),
            std::fs::canonicalize(&source).unwrap().display()
        )
    );
    assert!(runner.ran().is_empty());
    assert!(!work.exists());
    assert!(!source.join(".cache").exists());
}

#[test]
fn sync_is_exit_19_when_the_source_is_not_in_a_git_checkout() {
    // Arrange
    let scratch = Scratch::new();
    let source = scratch.source("app", &[("a.txt", b"a")]);
    let runner = ScriptedProcessRunner::new().then(Output {
        status: 128,
        stdout: Vec::new().into(),
        stderr: b"fatal: not a git repository\n".to_vec().into(),
    });
    let work = scratch.work();
    // Act
    let error = sync(&runner, &source, &work, false).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        format!(
            "[prepare] {} is not in a git checkout; droidless copies an overlay's tracked files \
             — commit the app to git, or build it in place with droidless.yml",
            source.display()
        )
    );
    assert!(!work.exists());
}

#[cfg(unix)]
#[test]
fn sync_is_exit_19_when_a_tracked_path_is_a_symlink() {
    // Arrange
    let scratch = Scratch::new();
    let source = scratch.source("app", &[("a.txt", b"a")]);
    std::os::unix::fs::symlink("/etc/hosts", source.join("hosts")).unwrap();
    let work = scratch.work();
    // Act
    let error = sync(&git(&["a.txt", "hosts"]), &source, &work, false).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        format!(
            "[prepare] hosts in {} is a symlink to a file outside the source; droidless copies \
             files only — replace it with a file, or build in place",
            source.display()
        )
    );
    assert!(!work.join("a.txt").exists());
}

#[cfg(unix)]
#[test]
fn copies_target_bytes_when_symlink_points_at_tracked_file_inside_source() {
    // Arrange
    let scratch = Scratch::new();
    let source = scratch.source(
        "app",
        &[("AGENTS.md", b"rules\n"), ("run.sh", b"#!/bin/sh\n")],
    );
    set_mode(&source.join("run.sh"), 0o755);
    std::os::unix::fs::symlink("AGENTS.md", source.join("CLAUDE.md")).unwrap();
    std::fs::create_dir_all(source.join("docs")).unwrap();
    std::os::unix::fs::symlink("../run.sh", source.join("docs").join("run")).unwrap();
    std::os::unix::fs::symlink("CLAUDE.md", source.join("again.md")).unwrap();
    let work = scratch.work();
    let names = ["AGENTS.md", "CLAUDE.md", "again.md", "docs/run", "run.sh"];
    // Act
    let synced = sync(&git(&names), &source, &work, false).unwrap();
    // Assert
    assert_eq!(synced.copied, 5);
    for name in ["CLAUDE.md", "again.md"] {
        assert!(!fs::is_symlink(&work.join(name)));
        assert_eq!(std::fs::read(work.join(name)).unwrap(), b"rules\n");
        assert_eq!(mode(&work.join(name)), 0o644);
    }
    let run = work.join("docs").join("run");
    assert!(!fs::is_symlink(&run));
    assert_eq!(std::fs::read(&run).unwrap(), b"#!/bin/sh\n");
    assert_eq!(mode(&run), 0o755);
    assert_eq!(
        std::fs::read_to_string(work.join(".droidless").join("synced")).unwrap(),
        "AGENTS.md\nCLAUDE.md\nagain.md\ndocs/run\nrun.sh\n"
    );
    let again = sync(&git(&names), &source, &work, false).unwrap();
    assert_eq!((again.copied, again.unchanged), (0, 5));
}

#[cfg(unix)]
#[test]
fn refuses_when_symlink_points_outside_source() {
    // Arrange
    let scratch = Scratch::new();
    let source = scratch.source("app", &[("a.txt", b"a")]);
    let outside = scratch.source("elsewhere", &[("secret.txt", b"s")]);
    std::os::unix::fs::symlink(outside.join("secret.txt"), source.join("link")).unwrap();
    let work = scratch.work();
    // Act
    let error = sync(&git(&["a.txt", "link"]), &source, &work, false).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        format!(
            "[prepare] link in {} is a symlink to a file outside the source; droidless copies \
             files only — replace it with a file, or build in place",
            source.display()
        )
    );
    assert!(!work.join("a.txt").exists());
}

#[cfg(unix)]
#[test]
fn refuses_when_symlink_dangles() {
    // Arrange
    let scratch = Scratch::new();
    let source = scratch.source("app", &[("a.txt", b"a")]);
    std::os::unix::fs::symlink("gone.txt", source.join("link")).unwrap();
    let work = scratch.work();
    // Act
    let error = sync(&git(&["a.txt", "link"]), &source, &work, false).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        format!(
            "[prepare] link in {} is a symlink whose target does not exist; droidless copies \
             files only — replace it with a file, or build in place",
            source.display()
        )
    );
}

#[cfg(unix)]
#[test]
fn refuses_when_symlink_points_at_directory() {
    // Arrange
    let scratch = Scratch::new();
    let source = scratch.source("app", &[("lib/a.txt", b"a")]);
    std::os::unix::fs::symlink("lib", source.join("link")).unwrap();
    let work = scratch.work();
    // Act
    let error = sync(&git(&["lib/a.txt", "link"]), &source, &work, false).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        format!(
            "[prepare] link in {} is a symlink to a directory, not a file; droidless copies \
             files only — replace it with a file, or build in place",
            source.display()
        )
    );
}

#[cfg(unix)]
#[test]
fn updates_copy_when_symlink_target_changes() {
    // Arrange
    let scratch = Scratch::new();
    let source = scratch.source("app", &[("one.md", b"one"), ("two.md", b"two")]);
    std::os::unix::fs::symlink("one.md", source.join("link.md")).unwrap();
    let names = ["link.md", "one.md", "two.md"];
    let work = scratch.work();
    sync(&git(&names), &source, &work, false).unwrap();
    std::fs::remove_file(source.join("link.md")).unwrap();
    std::os::unix::fs::symlink("two.md", source.join("link.md")).unwrap();
    // Act
    let synced = sync(&git(&names), &source, &work, false).unwrap();
    // Assert
    assert_eq!(synced.copied, 1);
    assert_eq!(std::fs::read(work.join("link.md")).unwrap(), b"two");
    let removed = sync(&git(&["one.md", "two.md"]), &source, &work, false).unwrap();
    assert_eq!(removed.removed, 1);
    assert!(!work.join("link.md").exists());
}

#[test]
fn sync_is_exit_19_when_git_lists_a_path_outside_the_source() {
    // Arrange
    let scratch = Scratch::new();
    let source = scratch.source("app", &[("a.txt", b"a")]);
    let work = scratch.work();
    // Act
    let error = sync(&git(&["a.txt", "../escape"]), &source, &work, false).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 19);
    assert!(
        error.cause().starts_with("git lists \"../escape\" in "),
        "{error}"
    );
    assert!(!work.exists());
}

#[test]
fn sync_is_exit_19_when_the_synced_list_names_a_path_outside_the_work_copy() {
    // Arrange
    let scratch = Scratch::new();
    let source = scratch.source("app", &[("a.txt", b"a")]);
    let outside = scratch.source("outside", &[("keep.txt", b"keep")]);
    let work = scratch.work();
    sync(&git(&["a.txt"]), &source, &work, false).unwrap();
    let synced = work.join(".droidless").join("synced");
    std::fs::write(&synced, b"a.txt\n../../../outside/keep.txt\n").unwrap();
    // Act
    let error = sync(&git(&["a.txt"]), &source, &work, false).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 19);
    assert_eq!(
        error.to_string(),
        format!(
            "[prepare] {} names ../../../outside/keep.txt, outside the work copy — remove {}",
            synced.display(),
            work.display()
        )
    );
    assert_eq!(std::fs::read(outside.join("keep.txt")).unwrap(), b"keep");
}

#[cfg(unix)]
#[test]
fn sync_replaces_a_link_in_the_work_copy_with_a_file_when_run_again() {
    // Arrange
    let scratch = Scratch::new();
    let source = scratch.source("app", &[("a.txt", b"a"), ("lib/b.txt", b"b")]);
    let outside = scratch.source(
        "outside",
        &[("a.txt", b"outside a"), ("b.txt", b"outside b")],
    );
    let work = scratch.work();
    sync(&git(&["a.txt", "lib/b.txt"]), &source, &work, false).unwrap();
    std::fs::remove_file(work.join("a.txt")).unwrap();
    std::os::unix::fs::symlink(outside.join("a.txt"), work.join("a.txt")).unwrap();
    std::fs::remove_dir_all(work.join("lib")).unwrap();
    std::os::unix::fs::symlink(&outside, work.join("lib")).unwrap();
    // Act
    let synced = sync(&git(&["a.txt", "lib/b.txt"]), &source, &work, false).unwrap();
    // Assert
    assert_eq!(synced.copied, 2);
    assert!(!fs::is_symlink(&work.join("a.txt")));
    assert!(!fs::is_symlink(&work.join("lib")));
    assert_eq!(std::fs::read(work.join("a.txt")).unwrap(), b"a");
    assert_eq!(std::fs::read(work.join("lib").join("b.txt")).unwrap(), b"b");
    assert_eq!(std::fs::read(outside.join("a.txt")).unwrap(), b"outside a");
    assert_eq!(std::fs::read(outside.join("b.txt")).unwrap(), b"outside b");
}

#[test]
fn sync_skips_a_tracked_file_with_a_line_when_it_is_deleted_from_the_working_tree() {
    // Arrange
    let scratch = Scratch::new();
    let source = scratch.source("app", &[("a.txt", b"a")]);
    let work = scratch.work();
    // Act
    let synced = sync(&git(&["a.txt", "gone/b.txt"]), &source, &work, false).unwrap();
    // Assert
    assert_eq!(synced.copied, 1);
    assert_eq!(synced.skipped, [Path::new("gone").join("b.txt")]);
    assert_eq!(synced.tracked, [PathBuf::from("a.txt")]);
    assert_eq!(
        skipped_line(&synced.skipped[0], &source),
        format!(
            "{} is tracked by git but deleted from {}; droidless skipped it.",
            Path::new("gone").join("b.txt").display(),
            source.display()
        )
    );
    assert!(!work.join("gone").exists());
}

#[cfg(unix)]
#[test]
fn sync_recopies_a_file_when_only_its_executable_bit_changed() {
    // Arrange
    let scratch = Scratch::new();
    let source = scratch.source("app", &[("gradlew", b"#!/bin/sh\n"), ("a.txt", b"a")]);
    let work = scratch.work();
    sync(&git(&["a.txt", "gradlew"]), &source, &work, false).unwrap();
    set_mode(&source.join("gradlew"), 0o755);
    // Act
    let synced = sync(&git(&["a.txt", "gradlew"]), &source, &work, false).unwrap();
    // Assert
    assert_eq!((synced.copied, synced.removed, synced.unchanged), (1, 0, 1));
    assert_eq!(mode(&work.join("gradlew")), 0o755);
}

#[test]
fn sync_recopies_a_file_when_its_content_changed() {
    // Arrange
    let scratch = Scratch::new();
    let source = scratch.source("app", &[("a.txt", b"one")]);
    let work = scratch.work();
    sync(&git(&["a.txt"]), &source, &work, false).unwrap();
    std::fs::write(source.join("a.txt"), b"two").unwrap();
    // Act
    let synced = sync(&git(&["a.txt"]), &source, &work, false).unwrap();
    // Assert
    assert_eq!(synced.copied, 1);
    assert_eq!(std::fs::read(work.join("a.txt")).unwrap(), b"two");
}

#[test]
fn sync_writes_nothing_when_dry_run() {
    // Arrange
    let scratch = Scratch::new();
    let source = scratch.source("app", &[("a.txt", b"a"), ("b.txt", b"b")]);
    let work = scratch.work();
    // Act
    let synced = sync(&git(&["a.txt", "b.txt"]), &source, &work, true).unwrap();
    // Assert
    assert_eq!((synced.copied, synced.removed, synced.unchanged), (2, 0, 0));
    assert!(!work.exists());
}

#[test]
fn lock_work_copy_is_exit_19_while_another_holds_it_and_frees_it_when_dropped() {
    // Arrange
    let scratch = Scratch::new();
    let work = scratch.work();
    let held = lock_work_copy(&work).unwrap();
    // Act
    let refused = lock_work_copy(&work).unwrap_err();
    drop(held);
    let again = lock_work_copy(&work);
    // Assert
    assert_eq!(refused.exit_code(), 19);
    assert_eq!(
        refused.to_string(),
        format!(
            "[prepare] another droidless is using {} — wait for it, or remove {}",
            work.display(),
            work.join(".droidless").join("lock").display()
        )
    );
    assert!(again.is_ok());
}

#[test]
#[cfg(unix)]
fn remove_tree_below_is_exit_12_and_removes_nothing_when_a_part_above_is_a_link() {
    // Arrange: what a container wrote, `shell/app/src`, links to a directory elsewhere.
    let root = TempDir::new().unwrap();
    let elsewhere = TempDir::new().unwrap();
    let outside = elsewhere.path().join("main").join("jniLibs");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("keep.so"), b"elf").unwrap();
    std::fs::create_dir_all(root.path().join("shell").join("app")).unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), root.path().join("shell/app/src")).unwrap();

    // Act
    let error =
        remove_tree_below(root.path(), Path::new("shell/app/src/main/jniLibs")).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 12);
    assert_eq!(
        error.to_string(),
        format!(
            "[build] {} is a symlink, which droidless does not follow to remove \
             shell/app/src/main/jniLibs — replace the symlink {} with a directory, or remove \
             .droidless/build, then run droidless run --from prepare",
            root.path().join("shell/app/src").display(),
            root.path().join("shell/app/src").display()
        )
    );
    assert!(outside.join("keep.so").exists());
}

#[test]
#[cfg(unix)]
fn remove_tree_below_refuses_when_a_folder_above_the_project_is_a_symlink() {
    // Arrange: the checkout's `apps` links to a directory elsewhere that holds the project.
    let root = TempDir::new().unwrap();
    let elsewhere = TempDir::new().unwrap();
    let relative = Path::new("apps/game/.droidless/build/prepare/shell/app/src/main/jniLibs");
    let outside = elsewhere
        .path()
        .join(relative.strip_prefix("apps").unwrap());
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("keep.so"), b"elf").unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), root.path().join("apps")).unwrap();

    // Act
    let error = remove_tree_below(root.path(), relative).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 12);
    assert!(
        error.cause().starts_with(&format!(
            "{} is a symlink",
            root.path().join("apps").display()
        )),
        "{error}"
    );
    assert!(outside.join("keep.so").exists());
}

#[test]
fn remove_tree_below_removes_the_directory_when_no_part_is_a_link() {
    // Arrange
    let root = TempDir::new().unwrap();
    let libs = root.path().join("shell").join("jniLibs").join("x86");
    std::fs::create_dir_all(&libs).unwrap();
    std::fs::write(libs.join("libold.so"), b"elf").unwrap();

    // Act
    remove_tree_below(root.path(), Path::new("shell/jniLibs")).unwrap();

    // Assert
    assert!(!root.path().join("shell").join("jniLibs").exists());
    assert!(root.path().join("shell").exists());
}
