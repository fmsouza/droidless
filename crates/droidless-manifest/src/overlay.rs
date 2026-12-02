//! An overlay: a `droidless.yml` kept outside the app, plus where the app is (`source`) and the
//! project inside it (`dir`).

use std::path::{Path, PathBuf};

use droidless_core::{Error, Result, Stage, fs, parse_yaml, quoted};

use crate::project::{ProjectFile, check_project, not_utf8, relative_dir};

/// The longest work copy name.
const NAME_MAX: usize = 64;

/// A read overlay file.
#[derive(Debug, Clone)]
pub struct Overlay {
    /// The overlay file, as given.
    pub file: PathBuf,
    /// The work copy's name: the file name without its last extension.
    pub name: String,
    /// The app's directory, resolved against the overlay file's directory or home; it exists.
    pub source: PathBuf,
    /// The project inside `source`, relative to it; `.` when left out.
    pub dir: PathBuf,
    pub project: ProjectFile,
}

/// Reads the overlay at `path`. `home` gives the user's home, which a leading `~/` in `source`
/// names; it is asked only then, so an overlay without `~` loads where no home is set.
pub fn load_overlay(path: &Path, home: impl FnOnce() -> Result<PathBuf>) -> Result<Overlay> {
    let shown = path.display().to_string();
    let bytes = fs::read(path)?;
    let text = String::from_utf8(bytes).map_err(|_| not_utf8(&shown))?;
    let name = work_copy_name(path)?;
    let project: ProjectFile = parse_yaml(&text, &shown, crate::FIX)?;
    if project.kind.is_none() {
        return Err(Error::new(Stage::Config, format!("{shown} names no type"))
            .with_fix("add type: gradle, react-native, tauri or cargo"));
    }
    let Some(source) = project.source.as_deref() else {
        return Err(
            Error::new(Stage::Config, format!("{shown} names no source"))
                .with_fix("add source: the app's directory"),
        );
    };
    check_project(&project, &shown)?;
    let dir = relative_dir(project.dir.as_deref().unwrap_or("."), "dir", &shown)?;
    let source = resolve(source, path, home)?;
    if !fs::is_dir(&source) {
        return Err(Error::new(
            Stage::Config,
            format!(
                "source in {shown} is {}, which is not a directory",
                source.display()
            ),
        )
        .with_fix("fix source"));
    }
    Ok(Overlay {
        file: path.to_path_buf(),
        name,
        source,
        dir,
        project,
    })
}

/// The file name without its last extension, when it is 1 to 64 of `[A-Za-z0-9._-]` and not `.`
/// or `..`, which would name the work directory or its parent.
fn work_copy_name(path: &Path) -> Result<String> {
    let name = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| {
            (1..=NAME_MAX).contains(&stem.len())
                && *stem != "."
                && *stem != ".."
                && stem
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        });
    match name {
        Some(name) => Ok(name.to_owned()),
        None => {
            let file_name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            Err(Error::new(
                Stage::Config,
                format!(
                    "the overlay's file name {} cannot name a work copy",
                    quoted(&file_name, 80)
                ),
            )
            .with_fix("rename it with letters, digits, ., _ and -"))
        }
    }
}

/// `source` as a path: a leading `~/` (or `~` alone) is `home`; any other relative path is
/// against the overlay file's directory.
fn resolve(source: &str, file: &Path, home: impl FnOnce() -> Result<PathBuf>) -> Result<PathBuf> {
    let under_home = if source == "~" {
        Some("")
    } else {
        source.strip_prefix("~/")
    };
    if let Some(rest) = under_home {
        return Ok(rest
            .split('/')
            .filter(|part| !part.is_empty())
            .fold(home()?, |path, part| path.join(part)));
    }
    let base = file
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    Ok(base.join(source))
}

#[cfg(test)]
#[path = "overlay_test.rs"]
mod tests;
