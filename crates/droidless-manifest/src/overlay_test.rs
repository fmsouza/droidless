use std::path::{Path, PathBuf};

use super::*;
use crate::ProjectType;

/// A directory holding `home/`, `overlays/<name>` with `text`, and `overlays/app/`.
struct Fixture {
    root: tempfile::TempDir,
    file: PathBuf,
}

impl Fixture {
    fn new(name: &str, text: &str) -> Self {
        let root = tempfile::tempdir().unwrap();
        let overlays = root.path().join("overlays");
        std::fs::create_dir_all(overlays.join("app")).unwrap();
        std::fs::create_dir_all(root.path().join("home")).unwrap();
        let file = overlays.join(name);
        std::fs::write(&file, text).unwrap();
        Self { root, file }
    }

    fn home(&self) -> PathBuf {
        self.root.path().join("home")
    }

    fn load(&self) -> droidless_core::Result<Overlay> {
        load_overlay(&self.file, || Ok(self.home()))
    }
}

#[test]
fn load_overlay_resolves_source_against_the_overlay_directory_when_relative() {
    // Arrange
    let fixture = Fixture::new(
        "hello.yml",
        "type: tauri\nsource: app\ndir: src\npackage: com.example.hello\n",
    );
    // Act
    let overlay = fixture.load().unwrap();
    // Assert
    assert_eq!(overlay.file, fixture.file);
    assert_eq!(
        overlay.source,
        fixture.root.path().join("overlays").join("app")
    );
    assert_eq!(overlay.dir, Path::new("src"));
    assert_eq!(overlay.project.kind, Some(ProjectType::Tauri));
    assert_eq!(
        overlay.project.package.as_deref(),
        Some("com.example.hello")
    );
}

#[test]
fn load_overlay_is_the_source_itself_when_dir_is_left_out() {
    // Arrange
    let fixture = Fixture::new("hello.yml", "type: cargo\nsource: .\n");
    // Act
    let overlay = fixture.load().unwrap();
    // Assert
    assert_eq!(overlay.dir, Path::new("."));
    assert_eq!(overlay.source, fixture.root.path().join("overlays"));
}

#[test]
fn load_overlay_expands_a_leading_tilde_to_home_when_source_starts_with_it() {
    // Arrange
    let fixture = Fixture::new("hello.yml", "type: gradle\nsource: ~/apps/hello\n");
    let app = fixture.home().join("apps").join("hello");
    std::fs::create_dir_all(&app).unwrap();
    // Act
    let overlay = fixture.load().unwrap();
    // Assert
    assert_eq!(overlay.source, app);
}

#[test]
fn load_overlay_is_exit_10_when_type_is_missing() {
    // Arrange
    let fixture = Fixture::new("hello.yml", "source: app\n");
    // Act
    let error = fixture.load().unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(
        error.to_string(),
        format!(
            "[config] {} names no type — add type: gradle, react-native, tauri or cargo",
            fixture.file.display()
        )
    );
}

#[test]
fn load_overlay_is_exit_10_when_source_is_missing() {
    // Arrange
    let fixture = Fixture::new("hello.yml", "type: gradle\n");
    // Act
    let error = fixture.load().unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(error.to_string().contains("names no source"), "{error}");
}

#[test]
fn load_overlay_is_exit_10_when_source_is_not_a_directory() {
    // Arrange
    let fixture = Fixture::new("hello.yml", "type: gradle\nsource: missing\n");
    let resolved = fixture.root.path().join("overlays").join("missing");
    // Act
    let error = fixture.load().unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(
        error.to_string(),
        format!(
            "[config] source in {} is {}, which is not a directory — fix source",
            fixture.file.display(),
            resolved.display()
        )
    );
}

#[test]
fn load_overlay_is_exit_10_when_the_file_name_cannot_name_a_work_copy() {
    // Arrange
    let spaced = Fixture::new("my app.yml", "type: gradle\nsource: app\n");
    let dots = Fixture::new("...yml", "type: gradle\nsource: app\n");
    // Act
    let error = spaced.load().unwrap_err();
    let dotted = dots.load().unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(
        error.to_string(),
        "[config] the overlay's file name my app.yml cannot name a work copy — rename it with \
         letters, digits, ., _ and -"
    );
    assert_eq!(dotted.exit_code(), 10);
}

#[test]
fn load_overlay_is_exit_10_when_a_key_is_unknown() {
    // Arrange
    let fixture = Fixture::new("hello.yml", "type: gradle\nsource: app\nsources: app\n");
    // Act
    let error = fixture.load().unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(
        error
            .to_string()
            .starts_with(&format!("[config] {}:", fixture.file.display())),
        "{error}"
    );
}

#[test]
fn load_overlay_is_exit_10_when_dir_or_env_is_refused() {
    // Arrange
    let climbing = Fixture::new("hello.yml", "type: gradle\nsource: app\ndir: ../x\n");
    let secret = Fixture::new(
        "hello.yml",
        "type: gradle\nsource: app\nenv:\n  MAPS_API_KEY: k\n",
    );
    // Act
    let dir = climbing.load().unwrap_err();
    let env = secret.load().unwrap_err();
    // Assert
    assert_eq!(
        dir.to_string(),
        format!(
            "[config] dir in {} must be a relative path inside the project — fix dir",
            climbing.file.display()
        )
    );
    assert!(env.to_string().contains("names MAPS_API_KEY"), "{env}");
}

#[test]
fn load_overlay_is_exit_10_when_a_cargo_overlay_has_a_gradle_section() {
    // Arrange
    let fixture = Fixture::new(
        "hello.yml",
        "type: cargo\nsource: app\ngradle:\n  variant: release\n",
    );
    // Act
    let error = fixture.load().unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        format!(
            "[config] gradle in {} does not apply to a cargo project — remove it",
            fixture.file.display()
        )
    );
}

#[test]
fn load_overlay_names_the_work_copy_after_the_file_when_it_ends_in_yml() {
    // Arrange
    let fixture = Fixture::new("hello-tauri.overlay.yml", "type: tauri\nsource: app\n");
    // Act
    let overlay = fixture.load().unwrap();
    // Assert
    assert_eq!(overlay.name, "hello-tauri.overlay");
}

#[test]
fn load_overlay_asks_for_no_home_when_the_source_has_no_tilde() {
    // Arrange
    let fixture = Fixture::new(
        "hello.yml",
        "type: gradle\nsource: app\npackage: com.example.hello\n",
    );
    let unknown = || Err(Error::new(Stage::Config, "no home").with_fix("set it"));
    // Act
    let overlay = load_overlay(&fixture.file, unknown);
    // Assert
    assert_eq!(
        overlay.unwrap().source,
        fixture.file.parent().unwrap().join("app")
    );
}

#[test]
fn load_overlay_fails_with_the_home_error_when_the_source_starts_with_tilde() {
    // Arrange
    let fixture = Fixture::new(
        "hello.yml",
        "type: gradle\nsource: ~/app\npackage: com.example.hello\n",
    );
    let unknown = || Err(Error::new(Stage::Config, "no home").with_fix("set it"));
    // Act
    let error = load_overlay(&fixture.file, unknown).unwrap_err();
    // Assert
    assert_eq!(error.to_string(), "[config] no home — set it");
}
