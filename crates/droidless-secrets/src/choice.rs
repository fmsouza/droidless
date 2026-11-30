//! Which secret store droidless uses, and the state file that remembers the choice.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use droidless_core::{Backend, Dirs, Error, Os, Random, Result, Stage, fs};
use serde::{Deserialize, Serialize};

use crate::Adapter;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub adapter: Adapter,
    pub reason: String,
    pub remembered: bool,
}

/// Whether a system store answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probe {
    Answers,
    Absent(String),
}

/// Where the choice is remembered: `<state>/secrets-backend.json`.
#[must_use]
pub fn state_file(dirs: &Dirs) -> PathBuf {
    dirs.state.join(STATE_FILE)
}

const STATE_FILE: &str = "secrets-backend.json";

/// The store to use. The first rule that matches wins; `probe_system` is asked only about a
/// system adapter, and never when the config, a remembered vault or a vault with entries decides.
pub fn choose(
    backend: Backend,
    os: Os,
    remembered: Option<Adapter>,
    vault_has_entries: bool,
    state_file: &Path,
    probe_system: &dyn Fn(Adapter) -> Probe,
) -> Result<Choice> {
    if let Some(adapter) = named(backend) {
        if adapter.is_system() && adapter != system_adapter(os) {
            return Err(Error::new(
                Stage::Config,
                format!(
                    "the {} store exists only on {}",
                    adapter.label(),
                    home_system(adapter)
                ),
            )
            .with_fix("set secrets.backend in config.yml to auto or vault"));
        }
        return Ok(Choice {
            adapter,
            reason: "secrets.backend in config.yml".to_owned(),
            remembered: false,
        });
    }
    if let Some(adapter) = remembered {
        if adapter.is_system() && adapter != system_adapter(os) {
            let path = state_file.display();
            return Err(Error::new(
                Stage::Config,
                format!(
                    "{path} remembers the {} store, which exists only on {}; the file was copied from another system",
                    adapter.label(),
                    home_system(adapter)
                ),
            )
            .with_fix(format!(
                "delete {path}, or set secrets.backend in config.yml to vault"
            )));
        }
        if adapter.is_system()
            && let Probe::Absent(why) = probe_system(adapter)
        {
            return Err(Error::new(
                Stage::Config,
                format!(
                    "the {} store, which holds your secrets, does not answer ({why})",
                    adapter.label()
                ),
            )
            .with_fix(
                "start it, or move the entries with droidless secrets migrate --to vault once it answers",
            ));
        }
        return Ok(Choice {
            adapter,
            reason: "it holds your entries".to_owned(),
            remembered: true,
        });
    }
    if vault_has_entries {
        return Ok(Choice {
            adapter: Adapter::Vault,
            reason: "it holds your entries".to_owned(),
            remembered: false,
        });
    }
    let system = system_adapter(os);
    Ok(match probe_system(system) {
        Probe::Answers => Choice {
            adapter: system,
            reason: "the system's store answers".to_owned(),
            remembered: false,
        },
        Probe::Absent(why) => Choice {
            adapter: Adapter::Vault,
            reason: format!("{why}; using the encrypted file"),
            remembered: false,
        },
    })
}

/// The store the operating system provides.
#[must_use]
pub const fn system_adapter(os: Os) -> Adapter {
    match os {
        Os::Macos => Adapter::Keychain,
        Os::Windows => Adapter::CredentialManager,
        Os::Linux => Adapter::SecretService,
    }
}

/// The adapter a config value names; `auto` names none. The one place the two enums meet.
const fn named(backend: Backend) -> Option<Adapter> {
    match backend {
        Backend::Auto => None,
        Backend::Keychain => Some(Adapter::Keychain),
        Backend::CredentialManager => Some(Adapter::CredentialManager),
        Backend::SecretService => Some(Adapter::SecretService),
        Backend::Vault => Some(Adapter::Vault),
        Backend::Helper => Some(Adapter::Helper),
    }
}

/// The system a system adapter belongs to, as a person names it.
const fn home_system(adapter: Adapter) -> &'static str {
    match adapter {
        Adapter::Keychain => "macOS",
        Adapter::CredentialManager => "Windows",
        Adapter::SecretService => "Linux",
        Adapter::Vault | Adapter::Helper => "every system",
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    adapter: String,
    since: u64,
}

/// The adapter that holds the user's entries, from `<state>/secrets-backend.json`.
pub fn remembered(dirs: &Dirs) -> Result<Option<Adapter>> {
    let path = dirs.state.join(STATE_FILE);
    let Some(bytes) = fs::read_optional(&path)? else {
        return Ok(None);
    };
    serde_json::from_slice::<State>(&bytes)
        .ok()
        .and_then(|state| Adapter::from_label(&state.adapter))
        .map(Some)
        .ok_or_else(|| {
            Error::new(
                Stage::Config,
                format!("{} is not a droidless state file", path.display()),
            )
            .with_fix("delete it")
        })
}

/// Records the adapter that now holds the user's entries, atomically and for the user alone.
pub fn remember(dirs: &Dirs, adapter: Adapter, now: SystemTime, random: &dyn Random) -> Result<()> {
    let since = now
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let state = State {
        adapter: adapter.label().to_owned(),
        since,
    };
    let bytes = serde_json::to_vec(&state).map_err(|e| {
        Error::new(
            Stage::Config,
            format!("the state file could not be written: {e}"),
        )
        .with_fix("report this as a bug")
    })?;
    fs::create_private_dir(&dirs.state)?;
    fs::write_atomic(&dirs.state.join(STATE_FILE), &bytes, random)
}

#[cfg(test)]
#[path = "choice_test.rs"]
mod tests;
