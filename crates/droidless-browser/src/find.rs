//! Finding the installed Chrome, Chromium, Edge or Brave.

use std::path::{Path, PathBuf};

use droidless_core::{Env, Error, Os, Result, Stage, console_session_on_windows, fs};

const OVERRIDE: &str = "DROIDLESS_BROWSER";

/// Which browser a program is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserKind {
    Chrome,
    Chromium,
    Edge,
    Brave,
}

/// A browser program that can be started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserPath {
    pub kind: BrowserKind,
    pub program: PathBuf,
}

/// macOS: the application's name, which is also its program's.
const MACOS: [(&str, BrowserKind); 4] = [
    ("Google Chrome", BrowserKind::Chrome),
    ("Chromium", BrowserKind::Chromium),
    ("Microsoft Edge", BrowserKind::Edge),
    ("Brave Browser", BrowserKind::Brave),
];

const LINUX: [(&str, BrowserKind); 6] = [
    ("google-chrome", BrowserKind::Chrome),
    ("google-chrome-stable", BrowserKind::Chrome),
    ("chromium", BrowserKind::Chromium),
    ("chromium-browser", BrowserKind::Chromium),
    ("microsoft-edge", BrowserKind::Edge),
    ("brave-browser", BrowserKind::Brave),
];

/// Windows: the directories under a program-files root, and the program in the last one.
const WINDOWS: [(&[&str], BrowserKind); 3] = [
    (
        &["Google", "Chrome", "Application", "chrome.exe"],
        BrowserKind::Chrome,
    ),
    (
        &["Microsoft", "Edge", "Application", "msedge.exe"],
        BrowserKind::Edge,
    ),
    (
        &["BraveSoftware", "Brave-Browser", "Application", "brave.exe"],
        BrowserKind::Brave,
    ),
];

/// Refuses the Play Console session on a system where droidless cannot drive its browser yet:
/// Windows, until milestone 6b. `auth login` checks it before it opens the sign-in window, so no
/// one signs in to Google for a session droidless then cannot use.
///
/// # Errors
///
/// Fails in the `web` stage (exit 24) on Windows.
pub fn check_session_system(os: Os) -> Result<()> {
    if os == Os::Windows {
        return Err(console_session_on_windows());
    }
    Ok(())
}

/// The first browser found: `DROIDLESS_BROWSER`, then the places its system keeps one.
pub fn find_browser(env: &Env) -> Result<BrowserPath> {
    find_with(env, Path::new("/Applications"))
}

/// `find_browser`, with the system-wide applications directory of macOS given.
pub(crate) fn find_with(env: &Env, applications: &Path) -> Result<BrowserPath> {
    if let Some(chosen) = env.get(OVERRIDE).filter(|value| !value.is_empty()) {
        return chosen_program(chosen);
    }
    let found = match env.os() {
        Os::Macos => on_macos(env, applications),
        Os::Linux => on_linux(env),
        Os::Windows => on_windows(env),
    };
    found.ok_or_else(|| {
        Error::new(
            Stage::WebSession,
            "no Chrome, Chromium, Edge or Brave was found",
        )
        .with_fix("install one, or set DROIDLESS_BROWSER to its program")
    })
}

fn chosen_program(chosen: &str) -> Result<BrowserPath> {
    let program = PathBuf::from(chosen);
    // A program is run, not read or written, so a link is followed (golden rule 12 does not apply).
    if !fs::is_executable_file(&program) {
        return Err(Error::new(
            Stage::WebSession,
            format!("DROIDLESS_BROWSER is not a program that can be run: {chosen}"),
        )
        .with_fix("set it to the browser's program, or unset it"));
    }
    let name = program
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let kind = if name.contains("edge") {
        BrowserKind::Edge
    } else if name.contains("brave") {
        BrowserKind::Brave
    } else if name.contains("chromium") {
        BrowserKind::Chromium
    } else {
        BrowserKind::Chrome
    };
    Ok(BrowserPath { kind, program })
}

fn runnable(kind: BrowserKind, program: PathBuf) -> Option<BrowserPath> {
    fs::is_executable_file(&program).then_some(BrowserPath { kind, program })
}

fn on_macos(env: &Env, applications: &Path) -> Option<BrowserPath> {
    let home = env
        .get("HOME")
        .filter(|home| !home.is_empty())
        .map(|home| Path::new(home).join("Applications"));
    let roots = std::iter::once(applications.to_path_buf()).chain(home);
    roots.into_iter().find_map(|root| {
        MACOS.iter().find_map(|(name, kind)| {
            let program = root
                .join(format!("{name}.app"))
                .join("Contents")
                .join("MacOS")
                .join(name);
            runnable(*kind, program)
        })
    })
}

fn on_linux(env: &Env) -> Option<BrowserPath> {
    let path = env.get("PATH")?;
    std::env::split_paths(path)
        .filter(|directory| directory.is_absolute())
        .find_map(|directory| {
            LINUX
                .iter()
                .find_map(|(name, kind)| runnable(*kind, directory.join(name)))
        })
}

fn on_windows(env: &Env) -> Option<BrowserPath> {
    ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(|name| env.get(name).filter(|value| !value.is_empty()))
        .find_map(|root| {
            WINDOWS.iter().find_map(|(parts, kind)| {
                let program = parts
                    .iter()
                    .fold(PathBuf::from(root), |p, part| p.join(part));
                runnable(*kind, program)
            })
        })
}

#[cfg(test)]
#[path = "find_test.rs"]
mod tests;
