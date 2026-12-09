use std::path::Path;

use droidless_core::{Stage, fs};

use super::*;

fn project() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn record(stage: StageName, input: Option<FileRecord>, output: Option<FileRecord>) -> StageRecord {
    StageRecord {
        stage,
        droidless: "0.0.0".to_owned(),
        started_at: "2026-12-01T10:00:00Z".to_owned(),
        finished_at: "2026-12-01T10:00:01Z".to_owned(),
        input,
        output,
    }
}

/// Runs `stage` to the end, writing `bytes` as its bundle when given.
fn run_stage(dir: &BuildDir, stage: StageName, bytes: Option<&[u8]>) {
    let partial = dir.begin(stage).unwrap();
    let output = bytes.map(|bytes| {
        let file = partial.path().join("app.aab");
        fs::create_file(&file, bytes).unwrap();
        FileRecord::of("app.aab", &file).unwrap()
    });
    partial.finish(&record(stage, None, output)).unwrap();
}

fn exists(project: &Path, parts: &[&str]) -> bool {
    let mut path = project.join(".droidless").join("build");
    for part in parts {
        path = path.join(part);
    }
    fs::exists(&path)
}

#[test]
fn begin_removes_later_stages_when_an_earlier_stage_starts() {
    // Arrange
    let project = project();
    let dir = BuildDir::new(project.path());
    run_stage(&dir, StageName::Build, Some(b"built"));
    run_stage(&dir, StageName::Sign, Some(b"signed"));
    run_stage(&dir, StageName::Upload, None);
    // Act
    let partial = dir.begin(StageName::Check).unwrap();
    // Assert
    assert!(exists(project.path(), &["build"]));
    assert!(!exists(project.path(), &["sign"]));
    assert!(!exists(project.path(), &["upload"]));
    assert!(exists(project.path(), &["check.partial"]));
    assert_eq!(
        partial.path(),
        project.path().join(".droidless/build/check.partial")
    );
}

#[test]
fn begin_removes_a_leftover_partial_when_starting() {
    // Arrange
    let project = project();
    let dir = BuildDir::new(project.path());
    let leftover = dir.begin(StageName::Build).unwrap();
    fs::create_file(&leftover.path().join("stale.txt"), b"x").unwrap();
    drop(leftover);
    // Act
    let partial = dir.begin(StageName::Build).unwrap();
    // Assert
    assert!(!fs::exists(&partial.path().join("stale.txt")));
}

#[test]
fn begin_then_finish_succeed_when_the_stage_finished_once_before() {
    // Arrange
    let project = project();
    let dir = BuildDir::new(project.path());
    run_stage(&dir, StageName::Build, Some(b"first"));
    // Act
    run_stage(&dir, StageName::Build, Some(b"second"));
    // Assert
    let bundle = dir.bundle(StageName::Build).unwrap().unwrap();
    assert_eq!(fs::read(&bundle).unwrap(), b"second");
}

#[test]
fn finish_renames_partial_and_writes_stage_json_when_the_stage_succeeds() {
    // Arrange
    let project = project();
    let dir = BuildDir::new(project.path());
    let partial = dir.begin(StageName::Build).unwrap();
    // Act
    let done = partial
        .finish(&record(StageName::Build, None, None))
        .unwrap();
    // Assert
    assert_eq!(done, project.path().join(".droidless/build/build"));
    assert!(!exists(project.path(), &["build.partial"]));
    let read: StageRecord = dir.record(StageName::Build).unwrap().unwrap();
    assert_eq!(read.stage, StageName::Build);
    assert_eq!(read.started_at, "2026-12-01T10:00:00Z");
    let text = String::from_utf8(fs::read(&done.join("stage.json")).unwrap()).unwrap();
    assert!(text.contains("\"startedAt\""));
    assert!(text.contains("\"stage\": \"build\""));
}

#[test]
fn record_is_none_when_the_stage_never_ran() {
    // Arrange
    let project = project();
    let dir = BuildDir::new(project.path());
    // Act
    let read: Option<StageRecord> = dir.record(StageName::Sign).unwrap();
    // Assert
    assert!(read.is_none());
}

#[test]
fn input_returns_the_predecessors_bundle_when_its_hash_matches() {
    // Arrange
    let project = project();
    let dir = BuildDir::new(project.path());
    run_stage(&dir, StageName::Build, Some(b"built"));
    // Act
    let input = dir.input(StageName::Check).unwrap();
    // Assert
    assert_eq!(input, project.path().join(".droidless/build/build/app.aab"));
}

#[test]
fn input_is_an_error_when_the_bundle_changed_after_its_stage() {
    // Arrange
    let project = project();
    let dir = BuildDir::new(project.path());
    run_stage(&dir, StageName::Build, Some(b"built"));
    let bundle = dir.bundle(StageName::Build).unwrap().unwrap();
    std::fs::write(&bundle, b"tampered").unwrap();
    // Act
    let error = dir.input(StageName::Check).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Check);
    assert_eq!(
        error.to_string(),
        "[check] .droidless/build/build/app.aab changed after droidless build wrote it — run droidless run --from build"
    );
}

#[test]
fn input_is_an_error_when_the_predecessor_never_finished() {
    // Arrange
    let project = project();
    let dir = BuildDir::new(project.path());
    // Act
    let error = dir.input(StageName::Sign).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Sign);
    assert!(error.to_string().contains("run droidless run --from check"));
}

#[test]
fn begin_writes_a_gitignore_of_star_when_first_run() {
    // Arrange
    let project = project();
    let dir = BuildDir::new(project.path());
    // Act
    dir.begin(StageName::Prepare).unwrap();
    // Assert
    let ignore = fs::read(&project.path().join(".droidless/.gitignore")).unwrap();
    assert_eq!(ignore, b"*\n");
}

#[test]
fn begin_keeps_an_existing_gitignore_when_run_again() {
    // Arrange
    let project = project();
    let dir = BuildDir::new(project.path());
    dir.begin(StageName::Prepare).unwrap();
    let path = project.path().join(".droidless/.gitignore");
    std::fs::write(&path, b"mine\n").unwrap();
    // Act
    dir.begin(StageName::Build).unwrap();
    // Assert
    assert_eq!(fs::read(&path).unwrap(), b"mine\n");
}

#[test]
fn complete_lists_the_finished_stages_in_order_when_some_ran() {
    // Arrange
    let project = project();
    let dir = BuildDir::new(project.path());
    run_stage(&dir, StageName::Prepare, None);
    run_stage(&dir, StageName::Build, Some(b"built"));
    dir.begin(StageName::Check).unwrap();
    // Act
    let complete = dir.complete().unwrap();
    // Assert
    assert_eq!(complete, [StageName::Prepare, StageName::Build]);
}

#[test]
fn stage_name_is_its_lower_case_word_when_asked_for_a_str() {
    // Arrange / Act / Assert
    assert_eq!(StageName::Upload.as_str(), "upload");
    assert_eq!(StageName::Prepare.as_str(), "prepare");
}

#[test]
fn input_is_an_error_when_stage_json_names_a_file_outside_its_directory() {
    // Arrange
    let project = project();
    let dir = BuildDir::new(project.path());
    run_stage(&dir, StageName::Build, Some(b"built"));
    let path = project.path().join(".droidless/build/build/stage.json");
    let text = String::from_utf8(fs::read(&path).unwrap()).unwrap();
    std::fs::write(&path, text.replace("\"app.aab\"", "\"../../../secret\"")).unwrap();
    // Act
    let error = dir.input(StageName::Check).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Check);
    assert!(
        error
            .to_string()
            .contains("not a file in its stage directory")
    );
    assert!(error.to_string().contains("run droidless run --from build"));
}

#[test]
fn input_is_an_error_with_a_fix_when_the_stage_reads_no_earlier_one() {
    // Arrange
    let project = project();
    let dir = BuildDir::new(project.path());
    // Act
    let error = dir.input(StageName::Prepare).unwrap_err();
    // Assert
    assert!(error.fix().is_some());
}

/// `<tmp>/outer` holding `build/check/precious`, and the project `<tmp>/outer/project`.
#[cfg(unix)]
fn outer_with_precious() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let tmp = project();
    let outer = tmp.path().join("outer");
    let precious = outer.join("build").join("check").join("precious");
    std::fs::create_dir_all(precious.parent().unwrap()).unwrap();
    std::fs::write(&precious, b"keep").unwrap();
    let project = outer.join("project");
    std::fs::create_dir_all(&project).unwrap();
    (tmp, project, precious)
}

#[cfg(unix)]
#[test]
fn begin_is_a_config_error_and_removes_nothing_when_droidless_links_to_the_parent() {
    // Arrange
    let (_tmp, project, precious) = outer_with_precious();
    std::os::unix::fs::symlink("..", project.join(".droidless")).unwrap();
    let dir = BuildDir::new(&project);
    // Act
    let error = dir.begin(StageName::Check).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(
        error.cause().ends_with(".droidless is a symlink"),
        "{error}"
    );
    assert!(precious.exists());
    assert!(!project.parent().unwrap().join(".gitignore").exists());
}

#[cfg(unix)]
#[test]
fn begin_is_a_config_error_and_removes_nothing_when_the_build_dir_is_a_symlink() {
    // Arrange
    let (_tmp, project, precious) = outer_with_precious();
    std::fs::create_dir_all(project.join(".droidless")).unwrap();
    let elsewhere = project.parent().unwrap().join("build");
    std::os::unix::fs::symlink(&elsewhere, project.join(".droidless").join("build")).unwrap();
    let dir = BuildDir::new(&project);
    // Act
    let error = dir.begin(StageName::Check).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert!(error.cause().ends_with("build is a symlink"), "{error}");
    assert!(precious.exists());
}

#[cfg(unix)]
#[test]
fn reading_the_stages_is_a_config_error_when_droidless_is_a_symlink() {
    // Arrange
    let (_tmp, project, _) = outer_with_precious();
    std::os::unix::fs::symlink("..", project.join(".droidless")).unwrap();
    let dir = BuildDir::new(&project);
    // Act
    let errors = [
        dir.root().unwrap_err(),
        dir.complete().unwrap_err(),
        dir.bundle(StageName::Check).unwrap_err(),
        dir.input(StageName::Sign).unwrap_err(),
    ];
    // Assert
    for error in errors {
        assert_eq!(error.stage(), Stage::Config, "{error}");
    }
}

/// The build stage, finished with `files` beside its bundle and `listed` as its `debugFiles`.
fn built_with(dir: &BuildDir, files: &[(&str, &[u8])], listed: &[(&str, &str)]) {
    let partial = dir.begin(StageName::Build).unwrap();
    let bundle = partial.path().join("app.aab");
    fs::create_file(&bundle, b"built").unwrap();
    for (name, bytes) in files {
        fs::create_file(&partial.path().join(name), bytes).unwrap();
    }
    let debug: Vec<_> = listed
        .iter()
        .map(|(file, sha256)| serde_json::json!({"file": file, "sha256": sha256}))
        .collect();
    let json = serde_json::json!({"debugFiles": debug});
    fs::create_file(
        &partial.path().join("build.json"),
        json.to_string().as_bytes(),
    )
    .unwrap();
    let output = FileRecord::of("app.aab", &bundle).unwrap();
    partial
        .finish(&record(StageName::Build, None, Some(output)))
        .unwrap();
}

#[test]
fn debug_files_lists_the_kept_files_when_their_hashes_match() {
    // Arrange
    let project = project();
    let dir = BuildDir::new(project.path());
    let sha = droidless_testkit::sha256_hex(b"a -> b:");
    built_with(
        &dir,
        &[("mapping.txt", b"a -> b:")],
        &[("mapping.txt", &sha)],
    );
    // Act
    let files = dir.debug_files(StageName::Upload).unwrap();
    // Assert
    assert_eq!(
        files,
        vec![project.path().join(".droidless/build/build/mapping.txt")]
    );
}

#[test]
fn debug_files_is_empty_when_the_build_stage_has_not_finished() {
    // Arrange
    let project = project();
    let dir = BuildDir::new(project.path());
    // Act
    let files = dir.debug_files(StageName::Upload).unwrap();
    // Assert
    assert!(files.is_empty());
}

#[test]
fn debug_files_is_empty_when_the_record_lists_none() {
    // Arrange
    let project = project();
    let dir = BuildDir::new(project.path());
    built_with(&dir, &[], &[]);
    // Act
    let files = dir.debug_files(StageName::Upload).unwrap();
    // Assert
    assert!(files.is_empty());
}

#[test]
fn debug_files_is_an_error_naming_the_build_stage_when_a_file_changed() {
    // Arrange
    let project = project();
    let dir = BuildDir::new(project.path());
    let sha = droidless_testkit::sha256_hex(b"a -> b:");
    built_with(
        &dir,
        &[("mapping.txt", b"changed")],
        &[("mapping.txt", &sha)],
    );
    // Act
    let error = dir.debug_files(StageName::Upload).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Upload);
    assert!(
        error
            .to_string()
            .contains("mapping.txt changed after droidless build wrote it"),
        "{error}"
    );
}

#[test]
fn debug_files_is_an_error_when_the_record_names_a_path() {
    // Arrange
    let project = project();
    let dir = BuildDir::new(project.path());
    built_with(&dir, &[], &[("../app.aab", "00")]);
    // Act
    let error = dir.debug_files(StageName::Upload).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Upload);
}
