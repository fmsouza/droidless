use std::path::{Path, PathBuf};

use droidless_manifest::{GradleSection, ProjectFile, ProjectType};
use droidless_sdk::{Kit, Requires};

use super::*;

fn typed(kind: ProjectType) -> ProjectFile {
    ProjectFile {
        kind: Some(kind),
        ..ProjectFile::default()
    }
}

/// `project` with each of `parts` joined one at a time.
fn under(project: &Path, parts: &[&str]) -> PathBuf {
    parts
        .iter()
        .fold(project.to_path_buf(), |path, part| path.join(part))
}

#[test]
fn layout_is_android_app_release_when_the_type_is_react_native() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    let file = typed(ProjectType::ReactNative);

    // Act
    let found = layout(Some(&file), project.path()).unwrap();

    // Assert
    assert_eq!(
        found,
        Layout {
            kind: ProjectType::ReactNative,
            gradle_dir: under(project.path(), &["android"]),
            module: "app".to_owned(),
            variant: "release".to_owned(),
            requires: Requires {
                ndk: true,
                cmake: true,
            },
        }
    );
}

#[test]
fn layout_is_tauri_gen_android_universal_release_when_the_type_is_tauri() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    let file = typed(ProjectType::Tauri);

    // Act
    let found = layout(Some(&file), project.path()).unwrap();

    // Assert
    assert_eq!(found.kind, ProjectType::Tauri);
    assert_eq!(
        found.gradle_dir,
        under(project.path(), &["src-tauri", "gen", "android"])
    );
    assert_eq!(found.module, "app");
    assert_eq!(found.variant, "universalRelease");
    assert_eq!(
        found.requires,
        Requires {
            ndk: true,
            cmake: false,
        }
    );
}

#[test]
fn layout_is_the_prepare_shell_when_the_type_is_cargo() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    let file = typed(ProjectType::Cargo);

    // Act
    let found = layout(Some(&file), project.path()).unwrap();

    // Assert
    assert_eq!(
        found.gradle_dir,
        under(
            project.path(),
            &[".droidless", "build", "prepare", SHELL_DIR]
        )
    );
    assert_eq!(found.module, "app");
    assert_eq!(found.variant, "release");
    assert_eq!(
        found.requires,
        Requires {
            ndk: true,
            cmake: false,
        }
    );
}

#[test]
fn layout_takes_gradle_dir_when_droidless_yml_sets_it() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    let file = ProjectFile {
        gradle: Some(GradleSection {
            dir: Some("mobile/android".to_owned()),
            module: Some(":phone".to_owned()),
            variant: Some("freeRelease".to_owned()),
        }),
        ..typed(ProjectType::ReactNative)
    };

    // Act
    let found = layout(Some(&file), project.path()).unwrap();

    // Assert
    assert_eq!(
        found.gradle_dir,
        under(project.path(), &["mobile", "android"])
    );
    assert_eq!(found.module, ":phone");
    assert_eq!(found.variant, "freeRelease");
}

#[test]
fn layout_is_the_project_itself_when_there_is_no_droidless_yml() {
    // Arrange
    let project = tempfile::tempdir().unwrap();

    // Act
    let found = layout(None, project.path()).unwrap();

    // Assert
    assert_eq!(found.kind, ProjectType::Gradle);
    assert_eq!(found.gradle_dir, project.path());
    assert_eq!(found.module, "app");
    assert_eq!(found.variant, "release");
    assert_eq!(found.requires, Requires::default());
}

#[test]
fn layout_is_exit_10_when_gradle_dir_leaves_the_project() {
    // Arrange
    let project = tempfile::tempdir().unwrap();
    let file = ProjectFile {
        gradle: Some(GradleSection {
            dir: Some("../elsewhere".to_owned()),
            module: None,
            variant: None,
        }),
        ..ProjectFile::default()
    };

    // Act
    let error = layout(Some(&file), project.path()).unwrap_err();

    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(error.cause().contains("gradle.dir"), "{error}");
}

#[test]
fn kit_is_each_types_tools_when_the_type_is_named() {
    // Arrange
    let kinds = [
        ProjectType::Gradle,
        ProjectType::ReactNative,
        ProjectType::Tauri,
        ProjectType::Cargo,
    ];
    // Act
    let kits = kinds.map(kit);
    // Assert
    assert_eq!(kits, [Kit::Base, Kit::Node, Kit::NodeRust, Kit::Rust]);
}
