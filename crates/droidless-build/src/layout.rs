//! Where each project type's Gradle project is, which module and variant it builds, and what it
//! needs of the SDK whatever its build files say (M8 D6, D7).

use std::path::{Component, Path, PathBuf};

use droidless_core::{Result, fs};
use droidless_manifest::{PROJECT_FILE, ProjectFile, ProjectType, relative_dir};
use droidless_sdk::{Kit, Requires};

/// The Cargo-to-Gradle shell's directory under `.droidless/build/prepare` (M8 D11).
pub const SHELL_DIR: &str = "shell";

/// The module built when `gradle.module` names none.
const DEFAULT_MODULE: &str = "app";

/// A project's Gradle side: its type, the Gradle project's directory (absolute), the module and
/// variant built, and what the type needs of the SDK.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub kind: ProjectType,
    pub gradle_dir: PathBuf,
    pub module: String,
    pub variant: String,
    pub requires: Requires,
}

/// The layout of the project at `project` that `file` describes (`gradle` when it names no type):
/// `gradle.dir`, `gradle.module` and `gradle.variant` when set, else the type's own (D6):
/// `gradle` `.`/`app`/`release`; `react-native` `android`/`app`/`release`; `tauri`
/// `src-tauri/gen/android`/`app`/`universalRelease`; `cargo` the prepare's shell/`app`/`release`.
/// A relative `project` is made absolute.
///
/// # Errors
///
/// Fails in the `config` stage when `gradle.dir` is not a relative path inside the project, and
/// when a relative `project` cannot be resolved.
pub fn layout(file: Option<&ProjectFile>, project: &Path) -> Result<Layout> {
    let kind = file
        .and_then(|file| file.kind)
        .unwrap_or(ProjectType::Gradle);
    let gradle = file.and_then(|file| file.gradle.as_ref());
    let (dir, variant, requires): (&[&str], &str, Requires) = match kind {
        ProjectType::Gradle => (&[], "release", Requires::default()),
        ProjectType::ReactNative => (
            &["android"],
            "release",
            Requires {
                ndk: true,
                cmake: true,
            },
        ),
        ProjectType::Tauri => (
            &["src-tauri", "gen", "android"],
            "universalRelease",
            Requires {
                ndk: true,
                cmake: false,
            },
        ),
        ProjectType::Cargo => (
            &[".droidless", "build", "prepare", SHELL_DIR],
            "release",
            Requires {
                ndk: true,
                cmake: false,
            },
        ),
    };
    let project = if project.is_absolute() {
        project.to_path_buf()
    } else {
        fs::canonicalize(project)?
    };
    let gradle_dir = match gradle.and_then(|gradle| gradle.dir.as_deref()) {
        Some(set) => relative_dir(set, "gradle.dir", PROJECT_FILE)?
            .components()
            .filter_map(|part| match part {
                Component::Normal(name) => Some(name.to_owned()),
                _ => None,
            })
            .fold(project, |path, part| path.join(part)),
        None => dir.iter().fold(project, |path, part| path.join(part)),
    };
    Ok(Layout {
        kind,
        gradle_dir,
        module: gradle
            .and_then(|gradle| gradle.module.clone())
            .unwrap_or_else(|| DEFAULT_MODULE.to_owned()),
        variant: gradle
            .and_then(|gradle| gradle.variant.clone())
            .unwrap_or_else(|| variant.to_owned()),
        requires,
    })
}

/// The kit of droidless's image a project of `kind` builds in (M8 D14): `gradle` the base,
/// `react-native` node, `tauri` rust on node, `cargo` rust.
#[must_use]
pub fn kit(kind: ProjectType) -> Kit {
    match kind {
        ProjectType::Gradle => Kit::Base,
        ProjectType::ReactNative => Kit::Node,
        ProjectType::Tauri => Kit::NodeRust,
        ProjectType::Cargo => Kit::Rust,
    }
}

#[cfg(test)]
#[path = "layout_test.rs"]
mod tests;
