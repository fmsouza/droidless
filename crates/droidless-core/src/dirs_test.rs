use super::*;
use crate::{Os, Stage};
use std::path::PathBuf;

fn env(os: Os, pairs: &[(&str, &str)]) -> Env {
    Env::for_os(os, pairs.iter().copied())
}

#[test]
fn dirs_follow_xdg_when_the_variables_are_absolute() {
    // Arrange
    let pairs = [
        ("HOME", "/h"),
        ("XDG_CONFIG_HOME", "/c"),
        ("XDG_RUNTIME_DIR", "/run/user/7"),
    ];
    // Act
    let all: Vec<_> = [Os::Linux, Os::Macos]
        .map(|os| Dirs::from_env(&env(os, &pairs)).unwrap())
        .into();
    // Assert
    let want = Dirs {
        config: PathBuf::from("/c/droidless"),
        data: PathBuf::from("/h/.local/share/droidless"),
        state: PathBuf::from("/h/.local/state/droidless"),
        cache: PathBuf::from("/h/.cache/droidless"),
        runtime: Some(PathBuf::from("/run/user/7")),
    };
    assert_eq!(all, vec![want.clone(), want]);
}

#[test]
fn cache_is_under_xdg_cache_home_when_it_is_absolute() {
    // Arrange
    let env = env(Os::Linux, &[("HOME", "/h"), ("XDG_CACHE_HOME", "/xc")]);
    let relative = env_relative();
    // Act
    let dirs = Dirs::from_env(&env).unwrap();
    let ignored = Dirs::from_env(&relative).unwrap();
    // Assert
    assert_eq!(dirs.cache, PathBuf::from("/xc/droidless"));
    assert_eq!(ignored.cache, PathBuf::from("/h/.cache/droidless"));
}

fn env_relative() -> Env {
    env(Os::Macos, &[("HOME", "/h"), ("XDG_CACHE_HOME", "cache")])
}

#[test]
fn cache_is_dot_cache_when_xdg_is_unset() {
    // Arrange
    let env = env(Os::Macos, &[("HOME", "/h")]);
    // Act
    let dirs = Dirs::from_env(&env).unwrap();
    // Assert
    assert_eq!(dirs.cache, PathBuf::from("/h/.cache/droidless"));
}

#[test]
fn cache_is_under_localappdata_when_on_windows() {
    // Arrange
    let env = env(
        Os::Windows,
        &[("APPDATA", "C:\\A"), ("LOCALAPPDATA", "C:\\L")],
    );
    // Act
    let dirs = Dirs::from_env(&env).unwrap();
    // Assert
    assert_eq!(dirs.cache, PathBuf::from("C:\\L\\droidless\\cache"));
}

#[test]
fn dirs_ignore_xdg_when_the_variable_is_relative() {
    // Arrange
    let env = env(Os::Linux, &[("HOME", "/h"), ("XDG_DATA_HOME", "data")]);
    // Act
    let dirs = Dirs::from_env(&env).unwrap();
    // Assert
    assert_eq!(dirs.data, PathBuf::from("/h/.local/share/droidless"));
}

#[test]
fn runtime_is_the_temporary_directory_when_macos_has_no_xdg_runtime() {
    // Arrange
    let mac = env(
        Os::Macos,
        &[("HOME", "/h"), ("TMPDIR", "/var/folders/x/T/")],
    );
    let linux = env(
        Os::Linux,
        &[("HOME", "/h"), ("TMPDIR", "/var/folders/x/T/")],
    );
    // Act
    let mac_dirs = Dirs::from_env(&mac).unwrap();
    let linux_dirs = Dirs::from_env(&linux).unwrap();
    // Assert
    assert_eq!(mac_dirs.runtime, Some(PathBuf::from("/var/folders/x/T/")));
    assert_eq!(linux_dirs.runtime, None);
}

#[test]
fn dirs_use_the_profile_when_the_system_is_windows() {
    // Arrange
    let env = env(
        Os::Windows,
        &[("APPDATA", "C:\\A"), ("LOCALAPPDATA", "C:\\L")],
    );
    // Act
    let dirs = Dirs::from_env(&env).unwrap();
    // Assert
    assert_eq!(dirs.config, PathBuf::from("C:\\A\\droidless"));
    assert_eq!(dirs.data, PathBuf::from("C:\\L\\droidless"));
    assert_eq!(dirs.state, PathBuf::from("C:\\L\\droidless"));
    assert_eq!(dirs.runtime, Some(PathBuf::from("C:\\L\\droidless\\run")));
}

#[test]
fn dirs_are_a_config_error_when_a_profile_path_is_not_absolute_on_windows() {
    // Arrange
    let unc = env(
        Os::Windows,
        &[("APPDATA", "\\\\srv\\share"), ("LOCALAPPDATA", "L")],
    );
    let slash = env(Os::Windows, &[("APPDATA", "/x"), ("LOCALAPPDATA", "C:/L")]);
    // Act
    let unc_error = Dirs::from_env(&unc).unwrap_err();
    let slash_error = Dirs::from_env(&slash).unwrap_err();
    // Assert
    assert!(unc_error.to_string().contains("LOCALAPPDATA"));
    assert!(slash_error.to_string().contains("APPDATA"));
    assert!(is_absolute(Os::Windows, "\\\\srv\\share"));
    assert!(is_absolute(Os::Windows, "C:\\x"));
    assert!(!is_absolute(Os::Windows, "/x"));
    assert!(is_absolute(Os::Linux, "/x"));
    assert!(!is_absolute(Os::Macos, "C:\\x"));
}

#[test]
fn dirs_are_a_config_error_when_home_is_missing() {
    // Arrange
    let unix = env(Os::Linux, &[]);
    let windows = env(Os::Windows, &[]);
    // Act
    let unix_error = Dirs::from_env(&unix).unwrap_err();
    let windows_error = Dirs::from_env(&windows).unwrap_err();
    // Assert
    assert_eq!(unix_error.stage(), Stage::Config);
    assert_eq!(
        unix_error.to_string(),
        "[config] HOME is not set — set HOME"
    );
    assert_eq!(
        windows_error.to_string(),
        "[config] APPDATA is not set — set APPDATA"
    );
}
