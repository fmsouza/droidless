use std::path::{Path, PathBuf};

use droidless_core::{Env, Os, Stage};
use tempfile::TempDir;

use super::*;

fn program(path: &Path) -> PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, "#!/bin/sh\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    path.to_path_buf()
}

fn macos_app(root: &Path, name: &str) -> PathBuf {
    program(&root.join(format!("{name}.app/Contents/MacOS/{name}")))
}

fn env(os: Os, pairs: &[(&str, &Path)]) -> Env {
    Env::for_os(os, pairs.iter().map(|(k, v)| (*k, v.display().to_string())))
}

#[test]
fn find_browser_picks_chrome_when_macos_has_chrome_and_edge() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let apps = dir.path().join("Applications");
    macos_app(&apps, "Microsoft Edge");
    let chrome = macos_app(&apps, "Google Chrome");
    let env = env(Os::Macos, &[("HOME", &dir.path().join("home"))]);

    // Act
    let found = find_with(&env, &apps).unwrap();

    // Assert
    assert_eq!(found.kind, BrowserKind::Chrome);
    assert_eq!(found.program, chrome);
}

#[test]
fn find_browser_looks_in_the_home_applications_when_macos_has_none_system_wide() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let home = dir.path().join("home");
    let brave = macos_app(&home.join("Applications"), "Brave Browser");
    let env = env(Os::Macos, &[("HOME", &home)]);

    // Act
    let found = find_with(&env, &dir.path().join("Applications")).unwrap();

    // Assert
    assert_eq!(found.kind, BrowserKind::Brave);
    assert_eq!(found.program, brave);
}

#[test]
fn find_browser_takes_droidless_browser_when_it_is_set() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let apps = dir.path().join("Applications");
    macos_app(&apps, "Google Chrome");
    let own = program(&dir.path().join("opt/my-microsoft-edge"));
    let env = env(
        Os::Macos,
        &[("HOME", dir.path()), ("DROIDLESS_BROWSER", &own)],
    );

    // Act
    let found = find_with(&env, &apps).unwrap();

    // Assert
    assert_eq!(found.kind, BrowserKind::Edge);
    assert_eq!(found.program, own);
}

#[test]
fn find_browser_refuses_when_droidless_browser_is_not_a_program() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let missing = dir.path().join("nothing");
    let env = env(Os::Linux, &[("DROIDLESS_BROWSER", &missing)]);

    // Act
    let error = find_browser(&env).unwrap_err();

    // Assert
    assert_eq!(error.stage(), Stage::WebSession);
    assert!(error.to_string().contains("DROIDLESS_BROWSER"));
}

#[test]
fn find_browser_walks_path_in_order_when_linux_has_chromium_only() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let first = dir.path().join("first");
    let second = dir.path().join("second");
    std::fs::create_dir_all(&first).unwrap();
    let chromium = program(&second.join("chromium"));
    program(&second.join("chromium-browser"));
    let path = std::env::join_paths([&first, &second]).unwrap();
    let env = env(Os::Linux, &[("PATH", Path::new(&path))]);

    // Act
    let found = find_browser(&env).unwrap();

    // Assert
    assert_eq!(found.kind, BrowserKind::Chromium);
    assert_eq!(found.program, chromium);
}

#[test]
fn find_browser_finds_edge_when_windows_has_it_under_program_files_x86() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let x86 = dir.path().join("x86");
    let edge = program(&x86.join("Microsoft/Edge/Application/msedge.exe"));
    let local = dir.path().join("local");
    program(&local.join("Google/Chrome/Application/chrome.exe"));
    let env = env(
        Os::Windows,
        &[("ProgramFiles(x86)", &x86), ("LOCALAPPDATA", &local)],
    );

    // Act
    let found = find_browser(&env).unwrap();

    // Assert
    assert_eq!(found.kind, BrowserKind::Edge);
    assert_eq!(found.program, edge);
}

#[test]
fn find_browser_refuses_with_a_fix_when_nothing_is_installed() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let env = env(Os::Linux, &[("PATH", dir.path())]);

    // Act
    let error = find_browser(&env).unwrap_err();

    // Assert
    assert_eq!(error.stage(), Stage::WebSession);
    assert_eq!(
        error.cause(),
        "no Chrome, Chromium, Edge or Brave was found"
    );
    assert_eq!(
        error.fix(),
        Some("install one, or set DROIDLESS_BROWSER to its program")
    );
}

#[cfg(unix)]
#[test]
fn find_browser_follows_a_linked_program_when_path_holds_a_symlink() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let real = program(&dir.path().join("opt/chrome-real"));
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::os::unix::fs::symlink(&real, bin.join("google-chrome")).unwrap();
    let env = env(Os::Linux, &[("PATH", &bin)]);

    // Act
    let found = find_browser(&env).unwrap();

    // Assert
    assert_eq!(found.kind, BrowserKind::Chrome);
    assert_eq!(found.program, bin.join("google-chrome"));
}

#[test]
fn check_session_system_refuses_with_24_naming_milestone_6b_when_the_system_is_windows() {
    // Arrange
    let os = Os::Windows;
    // Act
    let refused = check_session_system(os).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::WebSession);
    assert_eq!(refused.exit_code(), 24);
    assert_eq!(
        refused.cause(),
        "the Console session is not available on Windows yet"
    );
    assert!(
        refused.fix().unwrap_or_default().contains("milestone 6b"),
        "{refused}"
    );
}

#[test]
fn check_session_system_allows_the_session_when_the_system_is_linux_or_macos() {
    // Arrange
    let systems = [Os::Linux, Os::Macos];
    // Act
    let checked: Vec<bool> = systems
        .iter()
        .map(|os| check_session_system(*os).is_ok())
        .collect();
    // Assert
    assert_eq!(checked, [true, true]);
}
