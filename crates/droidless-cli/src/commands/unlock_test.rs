use std::ffi::OsString;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{Dirs, Env, Interaction, Messages, Os, Result, Secret, fs};
use droidless_secrets::{SecretStore, system_adapter};
use droidless_testkit::{
    FakeClock, MemoryStore, RecordingSleeper, ScriptedPassphrase, ScriptedProcessRunner,
    SequenceRandom,
};
use droidless_vault::{
    Held, Hold, KdfParams, KeyCache, Place, VaultDeps, VaultLocation, VaultStore,
};
use serde_json::Value;
use tempfile::TempDir;

use super::*;
use crate::app::{Io, run_with};
use crate::context::Seams;

pub(in crate::commands) const PASS: &str = "correct horse";
const KDF: KdfParams = KdfParams {
    log_n: 10,
    r: 8,
    p: 1,
};
const HOUR: u64 = 3_600;
/// The fake clock's time, in seconds since the epoch.
const NOW: u64 = 1_700_000_000;

/// A scratch home: its directories, the passphrases the user will type, and what the seams give.
pub(in crate::commands) struct Home {
    _dir: TempDir,
    env: Env,
    dirs: Dirs,
    user: u32,
    pub(in crate::commands) asker: Arc<ScriptedPassphrase>,
    pub(in crate::commands) runner: Arc<ScriptedProcessRunner>,
    pub(in crate::commands) holder: Option<Arc<Recorder>>,
    /// Whether the kernel can pin an agent's callers.
    pins_callers: fn() -> bool,
}

/// What a run wrote.
pub(in crate::commands) struct Ran {
    pub(in crate::commands) code: u8,
    pub(in crate::commands) out: String,
    pub(in crate::commands) messages: String,
}

impl Ran {
    fn json(&self) -> Value {
        serde_json::from_str(&self.out).unwrap()
    }
}

/// A key cache that holds nothing and records what it is given.
#[derive(Debug, Default)]
pub(in crate::commands) struct Recorder {
    puts: Mutex<Vec<(String, Hold)>>,
    forgot: Mutex<usize>,
}

impl Recorder {
    pub(in crate::commands) fn puts(&self) -> Vec<(String, Hold)> {
        self.puts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl KeyCache for Recorder {
    fn get(&self, _: &str) -> Result<Option<Secret>> {
        Ok(None)
    }

    fn put(&self, store_id: &str, _: &Secret, hold: Hold) -> Result<Held> {
        self.puts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((store_id.to_owned(), hold));
        let until = NOW + hold.duration.as_secs();
        Ok(Held {
            store_id: store_id.to_owned(),
            place: Place::Agent,
            until,
            idle_until: hold.idle.map(|idle| NOW + idle.as_secs()),
            lease: false,
        })
    }

    fn forget(&self) -> Result<usize> {
        *self.forgot.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        Ok(0)
    }

    fn held(&self) -> Result<Vec<Held>> {
        Ok(Vec::new())
    }
}

impl Home {
    pub(in crate::commands) fn new(answers: &[&str]) -> Self {
        let dir = TempDir::new().unwrap();
        let at = |name: &str| dir.path().join(name).display().to_string();
        let env = Env::from_pairs([
            ("HOME", at("home")),
            ("XDG_CONFIG_HOME", at("config")),
            ("XDG_DATA_HOME", at("data")),
            ("XDG_STATE_HOME", at("state")),
            ("APPDATA", at("appdata")),
            ("LOCALAPPDATA", at("local")),
        ]);
        let dirs = Dirs::from_env(&env).unwrap();
        let user = fs::owner_and_mode(dir.path())
            .unwrap()
            .map_or(0, |(uid, _)| uid);
        Self {
            _dir: dir,
            env,
            dirs,
            user,
            asker: Arc::new(ScriptedPassphrase::new(answers.iter().copied())),
            runner: Arc::new(ScriptedProcessRunner::new()),
            holder: Some(Arc::new(Recorder::default())),
            pins_callers: || true,
        }
    }

    /// The same home, on a kernel that cannot pin an agent's callers (Linux before 6.5).
    pub(in crate::commands) fn unpinned(mut self) -> Self {
        self.pins_callers = || false;
        self
    }

    /// The same home, with `name` set to `value` in the environment.
    pub(in crate::commands) fn with_env(mut self, name: &str, value: &str) -> Self {
        let mut pairs: Vec<(String, String)> = self
            .env
            .pairs()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        pairs.push((name.to_owned(), value.to_owned()));
        self.env = Env::from_pairs(pairs);
        self
    }

    /// The same home with the runner given.
    pub(in crate::commands) fn with_runner(mut self, runner: ScriptedProcessRunner) -> Self {
        self.runner = Arc::new(runner);
        self
    }

    /// No holder: the run uses the real places, which spawn the agent through the runner.
    pub(in crate::commands) fn without_holder(mut self) -> Self {
        self.holder = None;
        self
    }

    pub(in crate::commands) fn config(&self, yaml: &str) {
        fs::create_private_dir(&self.dirs.config).unwrap();
        std::fs::write(self.dirs.config.join("config.yml"), yaml).unwrap();
    }

    /// The config that makes the vault the store.
    pub(in crate::commands) fn vault_config(&self) {
        self.config("secrets:\n  backend: vault\n");
    }

    /// A vault, made with the passphrase `PASS` typed elsewhere.
    pub(in crate::commands) fn vault(&self) {
        let vault = VaultStore::new(
            VaultLocation::from_dirs(&self.dirs),
            VaultDeps {
                asker: Arc::new(ScriptedPassphrase::new([PASS, PASS])),
                interaction: Interaction {
                    yes: false,
                    no_input: false,
                    terminal: true,
                },
                cache: None,
                clock: Arc::new(FakeClock::at(UNIX_EPOCH + Duration::from_secs(NOW))),
                random: Arc::new(SequenceRandom::new()),
                kdf: KDF,
                user_id: self.user,
            },
        );
        vault.init().unwrap();
    }

    fn seams(&self) -> Seams {
        Seams {
            clock: Arc::new(FakeClock::at(UNIX_EPOCH + Duration::from_secs(NOW))),
            sleeper: Arc::new(RecordingSleeper::new()),
            runner: self.runner.clone(),
            random: Arc::new(SequenceRandom::new()),
            asker: self.asker.clone(),
            program: Ok(PathBuf::from("droidless")),
            user_id: self.user,
            system_store: Some(
                Arc::new(MemoryStore::new(system_adapter(Os::current()))) as Arc<dyn SecretStore>
            ),
            holder: self
                .holder
                .clone()
                .map(|holder| holder as Arc<dyn KeyCache>),
            pins_callers: self.pins_callers,
        }
    }

    pub(in crate::commands) fn run(&self, args: &[&str], terminal: bool) -> Ran {
        let mut argv = vec![OsString::from("droidless")];
        argv.extend(args.iter().map(OsString::from));
        let (messages, captured) = Messages::capture();
        let mut out = Vec::new();
        let mut input = Cursor::new(Vec::new());
        let code = run_with(
            argv,
            &self.env,
            self.seams(),
            Io {
                input: &mut input,
                out: &mut out,
                messages,
                terminal,
            },
        );
        Ran {
            code,
            out: String::from_utf8(out).unwrap(),
            messages: captured.text(),
        }
    }
}

/// The scratch home with a vault, as the config makes the vault the store.
fn vault_home() -> Home {
    let home = Home::new(&[PASS]);
    home.vault_config();
    home.vault();
    home
}

#[test]
fn unlock_puts_the_key_for_the_default_times_when_no_option_is_given() {
    // Arrange
    let home = vault_home();
    // Act
    let ran = home.run(&["--json", "unlock"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let puts = home.holder.as_ref().unwrap().puts();
    assert_eq!(puts.len(), 1);
    assert_eq!(puts[0].1.duration, Duration::from_secs(8 * HOUR));
    assert_eq!(puts[0].1.idle, Some(Duration::from_secs(2 * HOUR)));
    assert_eq!(puts[0].1.typed_at, UNIX_EPOCH + Duration::from_secs(NOW));
    assert!(ran.json()["held"].is_object(), "{}", ran.out);
    assert_eq!(home.asker.asked().len(), 1);
}

#[test]
fn unlock_puts_the_key_for_the_times_asked_when_the_options_are_given() {
    // Arrange
    let home = vault_home();
    // Act
    let ran = home.run(&["unlock", "--for", "3h", "--idle", "20m"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let puts = home.holder.as_ref().unwrap().puts();
    assert_eq!(puts[0].1.duration, Duration::from_secs(3 * HOUR));
    assert_eq!(puts[0].1.idle, Some(Duration::from_secs(1_200)));
    assert_eq!(
        ran.out,
        "The secret store stays unlocked for this terminal until 2023-11-15T01:13:20Z \
         (20m without use). droidless lock ends it.\n"
    );
}

#[test]
fn unlock_is_a_usage_error_when_more_than_the_maximum_is_asked() {
    // Arrange
    let home = vault_home();
    // Act
    let ran = home.run(&["unlock", "--for", "8d"], true);
    // Assert
    assert_eq!(ran.code, 64);
    assert!(
        ran.messages
            .starts_with("[usage] --for is more than the maximum of 7d"),
        "{}",
        ran.messages
    );
    assert!(home.asker.asked().is_empty());
    assert!(home.holder.as_ref().unwrap().puts().is_empty());
}

#[test]
fn unlock_is_a_usage_error_when_a_time_is_not_a_duration() {
    // Arrange
    let home = vault_home();
    // Act
    let ran = home.run(&["unlock", "--idle", "soon"], true);
    // Assert
    assert_eq!(ran.code, 64);
    assert!(ran.messages.contains("--idle"), "{}", ran.messages);
    assert!(home.asker.asked().is_empty());
}

#[test]
fn unlock_says_the_system_unlocks_when_the_store_is_the_keychain() {
    // Arrange
    let home = Home::new(&[]);
    let adapter = system_adapter(Os::current());
    home.config(&format!("secrets:\n  backend: {}\n", adapter.label()));
    // Act
    let ran = home.run(&["unlock"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        format!(
            "The {} is unlocked by the system; there is nothing for droidless to hold.\n",
            adapter.label()
        )
    );
    assert!(home.asker.asked().is_empty());
    assert!(home.holder.as_ref().unwrap().puts().is_empty());
}

#[test]
fn unlock_is_exit_10_before_asking_when_the_secret_store_is_closed() {
    // Arrange
    let home = vault_home().with_env("DROIDLESS_NO_SECRET_STORE", "1");
    // Act
    let ran = home.run(&["unlock"], true);
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(
        ran.messages
            .starts_with("[config] the secret store is closed here (DROIDLESS_NO_SECRET_STORE=1)"),
        "{}",
        ran.messages
    );
    assert!(home.asker.asked().is_empty());
}

/// A runtime directory whose agent socket path is too long to bind.
#[cfg(target_os = "macos")]
fn too_long_a_runtime_dir() -> String {
    format!("/{}", "x".repeat(120))
}

/// macOS has no kernel keyring: once the agent's socket cannot be placed, nothing holds an unlock.
#[cfg(target_os = "macos")]
#[test]
fn unlock_is_exit_10_before_asking_when_nothing_can_hold_the_unlock() {
    // Arrange
    let home = vault_home()
        .without_holder()
        .with_env("XDG_RUNTIME_DIR", &too_long_a_runtime_dir());
    // Act
    let ran = home.run(&["unlock"], true);
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(
        ran.messages.starts_with(
            "[config] nothing can hold the unlock here (the agent's socket path is too long"
        ),
        "{}",
        ran.messages
    );
    assert!(home.asker.asked().is_empty());
}

#[test]
fn unlock_starts_no_agent_when_the_passphrase_is_wrong() {
    // Arrange
    let home = Home::new(&["not the passphrase"]).without_holder();
    home.vault_config();
    home.vault();
    // Act
    let ran = home.run(&["unlock"], true);
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(home.runner.ran().is_empty(), "{:?}", home.runner.ran());
}

#[test]
fn unlock_asks_the_passphrase_before_it_starts_the_agent_when_no_holder_is_given() {
    // Arrange
    let home = vault_home().without_holder();
    // Act
    let _ = home.run(&["unlock"], true);
    // Assert
    // Where the kernel cannot pin callers, no agent is started and the passphrase is not asked.
    if !droidless_agent::kernel_pins_callers() {
        assert!(home.runner.ran().is_empty());
        return;
    }
    assert_eq!(home.asker.asked().len(), 1);
    let ran = home.runner.ran();
    assert_eq!(ran.len(), 1, "{ran:?}");
    assert_eq!(ran[0].args.first().map(String::as_str), Some("__agent"));
}

#[test]
fn lock_is_ok_when_nothing_is_held() {
    // Arrange
    let home = vault_home();
    // Act
    let ran = home.run(&["--json", "lock"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["forgotten"], 0);
}

#[test]
fn lock_says_the_system_locks_when_the_store_is_the_keychain() {
    // Arrange
    let home = Home::new(&[]);
    let adapter = system_adapter(Os::current());
    home.config(&format!("secrets:\n  backend: {}\n", adapter.label()));
    // Act
    let ran = home.run(&["lock"], false);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        format!(
            "The {} is locked by the system, not by droidless.\n",
            adapter.label()
        )
    );
}

#[test]
fn span_is_written_in_the_largest_whole_unit_when_a_duration_is_shown() {
    // Arrange / Act
    let texts = [90, 1_800, 3_600, 7_200, 5_400, 86_400, 604_800]
        .map(|seconds| span(Duration::from_secs(seconds)));
    // Assert
    assert_eq!(texts, ["90s", "30m", "1h", "2h", "90m", "1d", "7d"]);
}
