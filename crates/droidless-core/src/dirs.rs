//! Where droidless keeps its files for the user, per operating system.

use std::path::PathBuf;

use crate::{Env, Error, Os, Result, Stage};

const APP: &str = "droidless";

/// The directories droidless uses. `runtime` is `None` where the system offers no private one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dirs {
    pub config: PathBuf,
    pub data: PathBuf,
    pub state: PathBuf,
    /// Downloads, and the container build cache: nothing here is the user's own (D38).
    pub cache: PathBuf,
    pub runtime: Option<PathBuf>,
}

impl Dirs {
    /// Linux and macOS follow the XDG variables, each used only when absolute; Windows uses
    /// the profile. Paths are built as text so they read the same on every host.
    pub fn from_env(env: &Env) -> Result<Self> {
        let os = env.os();
        if os == Os::Windows {
            let roaming = required(env, "APPDATA")?;
            let local = required(env, "LOCALAPPDATA")?;
            let local_app = format!("{local}\\{APP}");
            return Ok(Self {
                config: PathBuf::from(format!("{roaming}\\{APP}")),
                data: PathBuf::from(&local_app),
                state: PathBuf::from(&local_app),
                cache: PathBuf::from(format!("{local_app}\\cache")),
                runtime: Some(PathBuf::from(format!("{local_app}\\run"))),
            });
        }
        let home = required(env, "HOME")?;
        let xdg = |name: &str, fallback: &str| {
            let base = match env.get(name) {
                Some(value) if is_absolute(os, value) => value.to_owned(),
                _ => format!("{home}/{fallback}"),
            };
            PathBuf::from(format!("{base}/{APP}"))
        };
        let runtime = match env.get("XDG_RUNTIME_DIR") {
            Some(value) if is_absolute(os, value) => Some(value),
            _ if os == Os::Macos => env.get("TMPDIR").filter(|v| is_absolute(os, v)),
            _ => None,
        };
        Ok(Self {
            config: xdg("XDG_CONFIG_HOME", ".config"),
            data: xdg("XDG_DATA_HOME", ".local/share"),
            state: xdg("XDG_STATE_HOME", ".local/state"),
            cache: xdg("XDG_CACHE_HOME", ".cache"),
            runtime: runtime.map(PathBuf::from),
        })
    }
}

/// A variable that is set to an absolute path, or a config error naming it.
fn required<'a>(env: &'a Env, name: &str) -> Result<&'a str> {
    env.get(name)
        .filter(|value| is_absolute(env.os(), value))
        .ok_or_else(|| {
            Error::new(Stage::Config, format!("{name} is not set")).with_fix(format!("set {name}"))
        })
}

/// Whether `path` is absolute on `os`, whatever system this program runs on: a root slash on
/// Linux and macOS; a drive letter and separator, or a `\\` prefix, on Windows.
pub(crate) fn is_absolute(os: Os, path: &str) -> bool {
    if os != Os::Windows {
        return path.starts_with('/');
    }
    let mut chars = path.chars();
    let drive = matches!(
        (chars.next(), chars.next(), chars.next()),
        (Some(d), Some(':'), Some('\\' | '/')) if d.is_ascii_alphabetic()
    );
    drive || path.starts_with("\\\\")
}

#[cfg(test)]
#[path = "dirs_test.rs"]
mod tests;
