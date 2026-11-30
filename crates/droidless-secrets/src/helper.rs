//! `HelperStore`: secrets kept through an external credential-helper program, in the shape of
//! Docker's credential helpers.
//!
//! The program is `droidless-credential-<name>`. It is run once per operation with its verb
//! (`store`, `get`, `erase`, `list`) as its only argument, the request on its stdin and the answer
//! on its stdout. The value travels as `b64:<base64>`, built in a wiped buffer, never in an
//! argument or the environment. Nothing a helper prints is quoted in an error.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use droidless_core::{
    Command, Env, EnvPolicy, Error, Os, Output, ProcessRunner, Result, Secret, Stage, fs,
};
use serde::Deserialize;
use serde_json::Value;
use zeroize::Zeroizing;

use crate::model::{Adapter, Entry, EntryName, Metadata, StoreStatus};
use crate::store::{SecretStore, VALUE_MAX, check_value_size};

/// How long a helper has to answer; it may open a keyring's own unlock window.
const TIMEOUT: Duration = Duration::from_secs(120);

/// What of droidless's environment a helper gets: what a keyring or a `pass` store needs.
const ENVIRONMENT: [&str; 17] = [
    "HOME",
    "PATH",
    "LANG",
    "LC_*",
    "XDG_*",
    "DBUS_SESSION_BUS_ADDRESS",
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "XAUTHORITY",
    "GNUPGHOME",
    "GPG_TTY",
    "PASSWORD_STORE_*",
    "TMPDIR",
    "TERM",
    "TZ",
    "USER",
    "LOGNAME",
];

const NOT_FOUND: &[u8] = b"credentials not found in native keychain";
const PREFIX: &str = "droidless:";
const VALUE_PREFIX: &[u8] = b"b64:";

/// The secret store behind a `droidless-credential-<name>` program.
#[derive(Debug)]
pub struct HelperStore {
    /// The program's name without a platform suffix, as errors show it.
    shown: String,
    program: PathBuf,
    runner: Arc<dyn ProcessRunner>,
    /// The lock `put` and `remove` hold while the helper changes what it keeps.
    lock: PathBuf,
}

fn failed(shown: &str, verb: &str, status: i32) -> Error {
    Error::new(
        Stage::Config,
        format!("the helper {shown} failed ({verb}, exit {status})"),
    )
    .with_fix("run the helper by hand to see why, or choose another store with secrets.backend")
}

fn not_understood(shown: &str, verb: &str, what: &str) -> Error {
    Error::new(
        Stage::Config,
        format!("the helper {shown} answered {verb} with {what}"),
    )
    .with_fix("use a helper made for droidless, or choose another store with secrets.backend")
}

/// The first `file` in an absolute directory of `PATH` that is a runnable regular file, after
/// following links.
fn find(env: &Env, file: &str) -> Option<PathBuf> {
    let separator = if env.os() == Os::Windows { ';' } else { ':' };
    env.get("PATH")?
        .split(separator)
        .map(Path::new)
        .filter(|directory| directory.is_absolute())
        .map(|directory| directory.join(file))
        .find(|candidate| fs::is_executable_file(candidate))
}

fn changeable(helper: &Path) -> Error {
    Error::new(
        Stage::Config,
        format!("the helper {} can be changed by others", helper.display()),
    )
    .with_fix("make it and its directory writable by you alone")
}

/// Whether `user_id` or root owns `path`, and, when `mode_too`, the group and others cannot write
/// it. `owner_and_mode` looks at a link itself, not at what it points to.
fn is_safe(path: &Path, user_id: u32, mode_too: bool) -> Result<bool> {
    // windows: there is no owner or mode to read, and `owner_and_mode` reports none, so nothing is
    // checked there.
    let Some((owner, mode)) = fs::owner_and_mode(path)? else {
        return Ok(true);
    };
    Ok((owner == user_id || owner == 0) && (!mode_too || mode & 0o022 == 0))
}

/// Checks a path the way a link needs: who owns the link itself (a link's mode means nothing, it
/// is 0777 on Linux), then the owner and mode of what it resolves to.
fn check_through(path: &Path, user_id: u32, helper: &Path) -> Result<PathBuf> {
    let resolved = fs::canonicalize(path)?;
    if resolved != path && !is_safe(path, user_id, false)? {
        return Err(changeable(helper));
    }
    if !is_safe(&resolved, user_id, true)? {
        return Err(changeable(helper));
    }
    Ok(resolved)
}

/// Resolves the helper found in a `PATH` directory and refuses it when others could change it:
/// the `PATH` directory (who may replace a link), the link, the file it resolves to and that
/// file's directory. The resolved path is what runs, so a link swapped later redirects nothing.
fn resolve_helper(found: &Path, user_id: u32) -> Result<PathBuf> {
    let program = fs::canonicalize(found)?;
    if let Some(path_directory) = found.parent() {
        check_through(path_directory, user_id, &program)?;
    }
    check_through(found, user_id, &program)?;
    if let Some(directory) = program.parent() {
        check_through(directory, user_id, &program)?;
    }
    Ok(program)
}

fn is_helper_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
}

/// What `get` and `erase` are given: the credential's `ServerURL`.
fn name_request(name: &EntryName) -> Secret {
    Secret::from(format!("{PREFIX}{}", name.as_str()))
}

/// The object a helper answers `get` with.
#[derive(Deserialize)]
struct Stored {
    #[serde(rename = "Username")]
    description: String,
    #[serde(rename = "Secret")]
    secret: Secret,
}

impl HelperStore {
    /// The helper `droidless-credential-<name>` found in `env`'s `PATH`, refused when others could
    /// change it on Unix. `runner` runs it; writers hold the lock at `lock`.
    pub fn new(
        name: &str,
        env: &Env,
        runner: Arc<dyn ProcessRunner>,
        lock: PathBuf,
        user_id: u32,
    ) -> Result<Self> {
        if !is_helper_name(name) {
            return Err(Error::new(
                Stage::Usage,
                format!("\"{name}\" is not a credential helper name"),
            )
            .with_fix("use lower-case letters, digits, . _ - only"));
        }
        let shown = format!("droidless-credential-{name}");
        let file = if env.os() == Os::Windows {
            format!("{shown}.exe")
        } else {
            shown.clone()
        };
        let program = find(env, &file).ok_or_else(|| {
            Error::new(Stage::Config, format!("{shown} is not on PATH")).with_fix(
                "install the helper in an absolute directory of PATH, or choose another store \
                 with secrets.backend",
            )
        })?;
        let program = resolve_helper(&program, user_id)?;
        Ok(Self {
            shown,
            program,
            runner,
            lock,
        })
    }

    /// Whether the helper runs and lists what it keeps.
    pub fn probe(&self) -> Result<()> {
        self.scan().map(drop)
    }

    /// Runs the helper once; any exit status is returned.
    fn exec(&self, verb: &str, stdin: Option<&Secret>) -> Result<Output> {
        let mut command = Command::new(self.program.to_string_lossy())
            .arg(verb)
            .env_policy(EnvPolicy::Only(
                ENVIRONMENT.iter().map(ToString::to_string).collect(),
            ))
            .timeout(TIMEOUT);
        if let Some(request) = stdin {
            command = command.stdin_secret(request);
        }
        self.runner.run(&command)
    }

    /// Runs the helper once and refuses any exit status but 0.
    fn call(&self, verb: &str, stdin: Option<&Secret>) -> Result<Output> {
        let output = self.exec(verb, stdin)?;
        if output.status != 0 {
            return Err(failed(&self.shown, verb, output.status));
        }
        Ok(output)
    }

    /// The helper's answer to `get`, or `None` when it has no such credential.
    fn fetch(&self, name: &EntryName) -> Result<Option<Output>> {
        let request = name_request(name);
        let output = self.exec("get", Some(&request))?;
        let said_missing = [&output.stdout, &output.stderr]
            .iter()
            .any(|stream| stream.windows(NOT_FOUND.len()).any(|w| w == NOT_FOUND));
        if output.status == 1 && said_missing {
            return Ok(None);
        }
        if output.status != 0 {
            return Err(failed(&self.shown, "get", output.status));
        }
        Ok(Some(output))
    }

    /// The droidless entries the helper lists, and how many of its descriptions did not parse.
    fn scan(&self) -> Result<(Vec<Entry>, usize)> {
        let output = self.call("list", None)?;
        let listed: BTreeMap<String, String> = serde_json::from_slice(&output.stdout)
            .map_err(|_| not_understood(&self.shown, "list", "something that is not an object"))?;
        let mut entries = BTreeMap::new();
        let mut skipped = 0;
        for (url, description) in &listed {
            // Other programs' credentials are none of droidless's business.
            let Some(name) = url
                .strip_prefix(PREFIX)
                .and_then(|text| EntryName::parse(text).ok())
            else {
                continue;
            };
            match Metadata::from_description(description) {
                Ok(metadata) => {
                    entries.insert(name.clone(), Entry { name, metadata });
                }
                Err(_) => skipped += 1,
            }
        }
        Ok((entries.into_values().collect(), skipped))
    }
}

/// `{"ServerURL":…,"Username":…,"Secret":"b64:…"}`, in a buffer that is wiped when dropped. The
/// description is not secret, and `Value` escapes it as JSON does.
fn store_request(entry: &Entry, value: &[u8]) -> Result<Secret> {
    let too_big = || Error::new(Stage::Config, "a secret is too large to send to a helper");
    let description = Value::String(entry.metadata.describe()).to_string();
    let head = format!(
        "{{\"ServerURL\":\"{PREFIX}{}\",\"Username\":{description},\"Secret\":\"b64:",
        entry.name.as_str()
    );
    let encoded = base64::encoded_len(value.len(), true).ok_or_else(too_big)?;
    // Sized for all of it, so the buffer is never copied to a larger one that is left unwiped.
    let mut json = Zeroizing::new(Vec::with_capacity(head.len() + encoded + 2));
    json.extend_from_slice(head.as_bytes());
    json.resize(head.len() + encoded, 0);
    let target = json.get_mut(head.len()..).ok_or_else(too_big)?;
    STANDARD
        .encode_slice(value, target)
        .map_err(|_| too_big())?;
    json.extend_from_slice(b"\"}");
    Ok(Secret::new(std::mem::take(&mut *json)))
}

impl SecretStore for HelperStore {
    fn adapter(&self) -> Adapter {
        Adapter::Helper
    }

    fn get(&self, name: &EntryName) -> Result<Option<(Entry, Secret)>> {
        let Some(output) = self.fetch(name)? else {
            return Ok(None);
        };
        let stored: Stored = serde_json::from_slice(&output.stdout).map_err(|_| {
            not_understood(&self.shown, "get", "something that is not a credential")
        })?;
        // The description is the helper's text: its parse error would quote it.
        let metadata = Metadata::from_description(&stored.description)
            .map_err(|_| not_understood(&self.shown, "get", "a description that does not parse"))?;
        let encoded = stored
            .secret
            .expose()
            .strip_prefix(VALUE_PREFIX)
            .ok_or_else(|| {
                not_understood(&self.shown, "get", "a secret that does not start with b64:")
            })?;
        let value = STANDARD
            .decode(encoded)
            .map_err(|_| not_understood(&self.shown, "get", "a secret that is not base64"))?;
        let entry = Entry {
            name: name.clone(),
            metadata,
        };
        Ok(Some((entry, Secret::new(value))))
    }

    fn put(&self, entry: &Entry, secret: &Secret) -> Result<()> {
        check_value_size(secret)?;
        let request = store_request(entry, secret.expose())?;
        let _lock = fs::lock_exclusive(&self.lock)?;
        self.call("store", Some(&request)).map(drop)
    }

    fn remove(&self, name: &EntryName) -> Result<bool> {
        let _lock = fs::lock_exclusive(&self.lock)?;
        // `erase` does not say whether there was anything to erase, so ask first.
        if self.fetch(name)?.is_none() {
            return Ok(false);
        }
        let request = name_request(name);
        self.call("erase", Some(&request))?;
        Ok(true)
    }

    fn list(&self) -> Result<Vec<Entry>> {
        Ok(self.scan()?.0)
    }

    /// The inherent probe above (inherent functions win over the trait's), which reads no entry.
    fn probe(&self) -> Result<()> {
        Self::probe(self)
    }

    fn value_max(&self) -> usize {
        VALUE_MAX
    }

    fn status(&self) -> Result<StoreStatus> {
        let status = |available, entries, detail| StoreStatus {
            adapter: Adapter::Helper,
            location: format!("the credential helper {}", self.shown),
            available,
            locked: None,
            entries,
            detail,
        };
        Ok(match self.scan() {
            Ok((entries, 0)) => status(true, entries.len(), String::new()),
            Ok((entries, skipped)) => status(
                true,
                entries.len(),
                format!("{skipped} skipped: their description does not parse"),
            ),
            Err(error) => status(false, 0, error.to_string()),
        })
    }
}

#[cfg(test)]
#[path = "helper_test.rs"]
mod tests;
