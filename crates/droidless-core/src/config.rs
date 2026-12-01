//! The user config, `<config>/config.yml`.

use std::time::Duration;

use serde::Deserialize;

use crate::{Dirs, Error, Random, Result, Stage, fs, parse_duration};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UserConfig {
    pub developer: Option<String>,
    pub store: StoreConfig,
    pub unlock: UnlockConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StoreConfig {
    pub backend: Backend,
    pub helper: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Backend {
    #[default]
    Auto,
    Keychain,
    CredentialManager,
    SecretService,
    Vault,
    Helper,
}

impl Backend {
    /// The name used in the config file and in messages.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Keychain => "keychain",
            Self::CredentialManager => "credential-manager",
            Self::SecretService => "secret-service",
            Self::Vault => "vault",
            Self::Helper => "helper",
        }
    }

    #[must_use]
    pub fn from_label(label: &str) -> Option<Self> {
        [
            Self::Auto,
            Self::Keychain,
            Self::CredentialManager,
            Self::SecretService,
            Self::Vault,
            Self::Helper,
        ]
        .into_iter()
        .find(|backend| backend.label() == label)
    }
}

/// When an unlock ends: after `duration`, after `idle` without use, never later than `maximum`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnlockConfig {
    pub duration: Duration,
    pub idle: Duration,
    pub maximum: Duration,
    pub lock_on_sleep: bool,
    pub lock_on_screen_lock: bool,
}

impl Default for UnlockConfig {
    fn default() -> Self {
        Self {
            duration: Duration::from_secs(8 * HOUR),
            idle: Duration::from_secs(2 * HOUR),
            maximum: Duration::from_secs(MAXIMUM_DAYS * DAY),
            lock_on_sleep: true,
            lock_on_screen_lock: true,
        }
    }
}

const HOUR: u64 = 3_600;
const DAY: u64 = 24 * HOUR;
/// No unlock may last longer than this.
const MAXIMUM_DAYS: u64 = 7;
const MAX_DEVELOPER_DIGITS: usize = 32;

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    developer: Option<String>,
    #[serde(rename = "secrets", default)]
    store: RawStore,
    #[serde(default)]
    unlock: RawUnlock,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawStore {
    backend: Option<String>,
    helper: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct RawUnlock {
    duration: Option<String>,
    idle: Option<String>,
    maximum: Option<String>,
    lock_on_sleep: Option<bool>,
    lock_on_screen_lock: Option<bool>,
}

impl UserConfig {
    /// The config in `<config>/config.yml`; no file means the defaults.
    pub fn load(dirs: &Dirs) -> Result<Self> {
        let path = dirs.config.join("config.yml");
        let shown = path.display().to_string();
        let Some(bytes) = fs::read_optional(&path)? else {
            return Ok(Self::default());
        };
        let text = String::from_utf8(bytes)
            .map_err(|_| refused(&shown, "the file is not valid UTF-8", "save it as UTF-8"))?;
        Self::parse(&text, &shown)
    }

    /// Reads the config text. Every refusal is a config error that starts with `shown_path`.
    pub fn parse(text: &str, shown_path: &str) -> Result<Self> {
        let raw: RawConfig = parse_yaml(
            text,
            shown_path,
            "fix the YAML and use only the documented keys and values",
        )?;
        let fail = |cause: String, fix: &str| refused(shown_path, &cause, fix);
        if let Some(developer) = &raw.developer {
            let digits = developer.bytes().all(|b| b.is_ascii_digit());
            if !digits || developer.is_empty() || developer.len() > MAX_DEVELOPER_DIGITS {
                return Err(fail(
                    format!("developer {developer:?} is not 1 to 32 digits"),
                    "copy the developer ID from the Play Console",
                ));
            }
        }
        let backend = match raw.store.backend.as_deref() {
            None => Backend::Auto,
            Some(label) => Backend::from_label(label).ok_or_else(|| {
                fail(
                    format!("secrets.backend {label:?} is not a backend"),
                    "use auto, keychain, credential-manager, secret-service, vault or helper",
                )
            })?,
        };
        if let Some(helper) = &raw.store.helper {
            let valid = !helper.is_empty()
                && helper
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b));
            if !valid {
                return Err(fail(
                    format!("secrets.helper {helper:?} is not a helper name"),
                    "use lower-case letters, digits, '.', '_' and '-'",
                ));
            }
        }
        if backend == Backend::Helper && raw.store.helper.is_none() {
            return Err(fail(
                "secrets.backend is helper but secrets.helper is not set".to_owned(),
                "set secrets.helper to the helper's name",
            ));
        }
        let defaults = UnlockConfig::default();
        let duration = span(
            &raw.unlock.duration,
            "duration",
            defaults.duration,
            shown_path,
        )?;
        let idle = span(&raw.unlock.idle, "idle", defaults.idle, shown_path)?;
        let maximum = span(&raw.unlock.maximum, "maximum", defaults.maximum, shown_path)?;
        if maximum > defaults.maximum {
            return Err(fail(
                "unlock.maximum is more than 7d".to_owned(),
                "use 7d or less",
            ));
        }
        if duration > maximum {
            return Err(fail(
                "unlock.duration is longer than unlock.maximum".to_owned(),
                "shorten duration or raise maximum",
            ));
        }
        Ok(Self {
            developer: raw.developer,
            store: StoreConfig {
                backend,
                helper: raw.store.helper,
            },
            unlock: UnlockConfig {
                duration,
                idle,
                maximum,
                lock_on_sleep: raw.unlock.lock_on_sleep.unwrap_or(defaults.lock_on_sleep),
                lock_on_screen_lock: raw
                    .unlock
                    .lock_on_screen_lock
                    .unwrap_or(defaults.lock_on_screen_lock),
            },
        })
    }

    /// Sets `developer` in `<config>/config.yml` by editing the file's text, so every other line
    /// and comment stays as it is: the one `developer:` line is replaced, or one is appended.
    /// Nothing is written when the result would not read back as `developer: id`.
    pub fn set_developer(dirs: &Dirs, id: &str, random: &dyn Random) -> Result<()> {
        let path = dirs.config.join("config.yml");
        let shown = path.display().to_string();
        let line = format!("developer: \"{id}\"");
        let Some(bytes) = fs::read_optional(&path)? else {
            fs::create_private_dir(&dirs.config)?;
            return fs::write_atomic(&path, format!("{line}\n").as_bytes(), random);
        };
        let before = String::from_utf8(bytes)
            .map_err(|_| refused(&shown, "the file is not valid UTF-8", "save it as UTF-8"))?;
        let cannot = || {
            Error::new(
                Stage::Config,
                format!("{shown}: droidless cannot place the developer line in this file"),
            )
            .with_fix(format!("add {line} yourself"))
        };
        let is_line = |line: &&str| line.starts_with("developer:");
        let after = match before.split_inclusive('\n').filter(is_line).count() {
            0 => {
                let gap = if before.is_empty() || before.ends_with('\n') {
                    ""
                } else {
                    "\n"
                };
                format!("{before}{gap}{line}\n")
            }
            1 => before
                .split_inclusive('\n')
                .map(|text| {
                    if is_line(&text) {
                        replaced_line(text, &line)
                    } else {
                        text.to_owned()
                    }
                })
                .collect(),
            _ => return Err(cannot()),
        };
        let reads_back =
            Self::parse(&after, &shown).is_ok_and(|config| config.developer.as_deref() == Some(id));
        if !reads_back {
            return Err(cannot());
        }
        fs::write_atomic(&path, after.as_bytes(), random)
    }
}

/// `old`, a `developer:` line, with its value replaced by `line`'s and its comment and line
/// ending kept.
fn replaced_line(old: &str, line: &str) -> String {
    let ending = &old[old.trim_end_matches(['\r', '\n']).len()..];
    let body = old.trim_end_matches(['\r', '\n']);
    let value = body["developer:".len()..].trim_start();
    let end = match value.strip_prefix('"') {
        Some(quoted) => quoted.find('"').map_or(value.len(), |close| close + 2),
        None => value.find(" #").unwrap_or(value.len()),
    };
    let rest = &value[end..];
    let comment = rest.trim_start();
    let kept = if comment.starts_with('#') {
        format!(" {comment}")
    } else {
        String::new()
    };
    format!("{line}{kept}{ending}")
}

fn span(text: &Option<String>, key: &str, default: Duration, shown: &str) -> Result<Duration> {
    let Some(text) = text else {
        return Ok(default);
    };
    parse_duration(text).ok_or_else(|| {
        refused(
            shown,
            &format!("unlock.{key} {text:?} is not a duration"),
            "write it like 90s, 30m, 8h or 2d",
        )
    })
}

/// Reads YAML `text` into `T`. A refusal is a config error that starts with `shown`, holds
/// serde-saphyr's one-line message and ends with `fix`.
///
/// The default rendering quotes the source lines, which would echo the file's values and span
/// several lines; only the one-line message with its position is kept.
pub fn parse_yaml<T: serde::de::DeserializeOwned>(text: &str, shown: &str, fix: &str) -> Result<T> {
    serde_saphyr::from_str(text).map_err(|e| {
        let message = e.without_snippet().to_string();
        let first = message.lines().next().unwrap_or_default();
        let first = without_quoted_value(first.strip_prefix("error: ").unwrap_or(first));
        refused(shown, &first, fix)
    })
}

/// `message` without the value serde quotes after `invalid value:` or `invalid type:`: a `"…"` or
/// `` `…` `` span, and the space before it, are dropped. Any other message is returned as it is.
fn without_quoted_value(message: &str) -> String {
    for marker in ["invalid value:", "invalid type:"] {
        let Some(at) = message.find(marker) else {
            continue;
        };
        let after = at + marker.len();
        let rest = &message[after..];
        let Some(open) = rest.find(['"', '`']) else {
            return message.to_string();
        };
        let quote = rest[open..].chars().next().unwrap_or('"');
        let mut escaped = false;
        let mut close = None;
        for (index, c) in rest[open + 1..].char_indices() {
            if escaped {
                escaped = false;
            } else if c == '\\' && quote == '"' {
                escaped = true;
            } else if c == quote {
                close = Some(open + 1 + index + c.len_utf8());
                break;
            }
        }
        let Some(close) = close else {
            return message.to_string();
        };
        let before = rest[..open].trim_end_matches(' ');
        return format!("{}{}{}", &message[..after], before, &rest[close..]);
    }
    message.to_string()
}

fn refused(shown: &str, cause: &str, fix: &str) -> Error {
    Error::new(Stage::Config, format!("{shown}: {cause}")).with_fix(fix)
}

#[cfg(test)]
#[path = "config_test.rs"]
mod tests;
