use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{Env, Interaction, Messages, Secret, Stage, Ui, fs};
use droidless_secrets::{
    Adapter, Choice, Entry, EntryName, Kind, Metadata, remember, remembered, state_file,
    system_adapter,
};
use droidless_testkit::{
    FakeClock, MemoryStore, RecordingSleeper, ScriptedPassphrase, ScriptedProcessRunner,
    SequenceRandom,
};
use droidless_vault::{
    Held, Hold, KdfParams, KeyCache, Place, VaultDeps, VaultLocation, VaultStore,
};
use tempfile::TempDir;

use super::*;
use crate::registry::prompts_at;

const PASS: &str = "correct horse";
const HINT: &str = "Run droidless unlock to be asked once per terminal.";

/// Cheap to derive, so a test vault opens fast.
const KDF: KdfParams = KdfParams {
    log_n: 10,
    r: 8,
    p: 1,
};

/// An unlock agent that keeps its keys in memory.
#[derive(Debug, Default)]
struct HeldKeys(Mutex<BTreeMap<String, Secret>>);

impl KeyCache for HeldKeys {
    fn get(&self, store_id: &str) -> Result<Option<Secret>> {
        Ok(self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(store_id)
            .cloned())
    }

    fn put(&self, store_id: &str, data_key: &Secret, _hold: Hold) -> Result<Held> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(store_id.to_owned(), data_key.clone());
        Ok(Held {
            store_id: store_id.to_owned(),
            place: Place::Agent,
            until: 0,
            idle_until: None,
            lease: false,
        })
    }

    fn forget(&self) -> Result<usize> {
        let mut keys = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let count = keys.len();
        keys.clear();
        Ok(count)
    }

    fn held(&self) -> Result<Vec<Held>> {
        Ok(Vec::new())
    }
}

/// A scratch home: its directories, the passphrases the user will type, a system store that
/// answers and an unlock agent.
struct Home {
    _dir: TempDir,
    env: Env,
    dirs: Dirs,
    user: u32,
    asker: Arc<ScriptedPassphrase>,
    system: Arc<MemoryStore>,
    holder: Arc<HeldKeys>,
}

impl Home {
    fn new(answers: &[&str]) -> Self {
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
            system: Arc::new(MemoryStore::new(system_adapter(Env::default().os()))),
            holder: Arc::new(HeldKeys::default()),
        }
    }

    fn config(&self, yaml: &str) {
        fs::create_private_dir(&self.dirs.config).unwrap();
        std::fs::write(self.dirs.config.join("config.yml"), yaml).unwrap();
    }

    /// A vault holding `names`, made with a passphrase typed elsewhere.
    fn vault(&self, names: &[&str]) {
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
                clock: Arc::new(FakeClock::at(now())),
                random: Arc::new(SequenceRandom::new()),
                kdf: KDF,
                user_id: self.user,
            },
        );
        vault.init().unwrap();
        for name in names {
            vault.put(&entry(name), &value()).unwrap();
        }
    }

    fn seams(&self) -> Seams {
        Seams {
            clock: Arc::new(FakeClock::at(now())),
            sleeper: Arc::new(RecordingSleeper::new()),
            runner: Arc::new(ScriptedProcessRunner::new()),
            random: Arc::new(SequenceRandom::new()),
            asker: self.asker.clone(),
            program: PathBuf::from("droidless"),
            user_id: self.user,
            system_store: Some(self.system.clone()),
            holder: Some(self.holder.clone()),
        }
    }
}

fn now() -> std::time::SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_700_000_000)
}

fn entry(name: &str) -> Entry {
    Entry {
        name: EntryName::parse(name).unwrap(),
        metadata: Metadata {
            kind: Kind::Generic,
            developer: None,
            created: 1_700_000_000,
            expires: None,
            fields: BTreeMap::new(),
        },
    }
}

fn value() -> Secret {
    Secret::from("s3cret".to_owned())
}

fn global() -> GlobalArgs {
    GlobalArgs {
        developer: None,
        app: None,
        json: false,
        yes: false,
        no_input: false,
        verbose: false,
        project: None,
        config: None,
    }
}

/// Runs `act` in the context of the command at `path`, on a terminal; its result and the messages.
fn with_context<T>(
    home: &Home,
    global: &GlobalArgs,
    path: &'static str,
    act: impl FnOnce(&mut Context<'_>) -> T,
) -> (T, String) {
    let settings = Settings::from(global, &home.env, true, prompts_at(path)).unwrap();
    let (messages, captured) = Messages::capture();
    let mut out = Vec::new();
    let mut input = Cursor::new(b"y\n".to_vec());
    let ui = Ui::new(&mut out, messages, settings.mode);
    let mut context = Context::new(
        &home.env,
        global,
        settings,
        home.seams(),
        ui,
        &mut input,
        path,
    )
    .unwrap();
    let result = act(&mut context);
    (result, captured.text())
}

#[test]
fn confirm_is_a_run_error_when_the_command_is_registered_as_never_prompting() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let (answer, _) = with_context(&home, &global(), "secrets list", |context| {
        context.confirm("Remove it?")
    });
    // Assert
    let error = answer.unwrap_err();
    assert_eq!(error.stage(), Stage::Run);
    assert_eq!(error.exit_code(), 2);
    assert_eq!(
        error.cause(),
        "secrets list is registered as never prompting"
    );
}

#[test]
fn passphrase_is_a_run_error_when_the_command_is_registered_as_never_prompting() {
    // Arrange
    let home = Home::new(&[PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["P"]);
    // Act
    let (read, _) = with_context(&home, &global(), "secrets list", |context| {
        let (store, _) = context.store().unwrap();
        store.get(&EntryName::parse("P").unwrap()).map(drop)
    });
    // Assert
    let error = read.unwrap_err();
    assert_eq!(error.stage(), Stage::Run);
    assert_eq!(
        error.cause(),
        "secrets list is registered as never prompting"
    );
    assert!(home.asker.asked().is_empty());
}

#[test]
fn store_is_the_same_instance_when_asked_twice() {
    // Arrange
    let home = Home::new(&[PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&[]);
    // Act
    let ((first, second, put), _) = with_context(&home, &global(), "secrets import", |context| {
        let first = context.store().unwrap().0;
        let second = context.store().unwrap().0;
        context.vault().unwrap().data_key().unwrap();
        let put = second.put(&entry("P"), &value());
        (first, second, put)
    });
    // Assert
    assert!(Arc::ptr_eq(&first, &second));
    put.unwrap();
    assert_eq!(home.asker.asked().len(), 1);
}

#[test]
fn store_remembers_the_adapter_when_the_first_entry_is_put_under_a_named_backend() {
    // Arrange
    let home = Home::new(&[PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&[]);
    let before = remembered(&home.dirs).unwrap();
    // Act
    with_context(&home, &global(), "secrets import", |context| {
        context.store().unwrap().0.put(&entry("P"), &value())
    })
    .0
    .unwrap();
    // Assert
    assert_eq!(before, None);
    assert_eq!(remembered(&home.dirs).unwrap(), Some(Adapter::Vault));
}

#[test]
fn store_does_not_remember_when_only_read() {
    // Arrange
    let home = Home::new(&[PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["P"]);
    // Act
    let (found, _) = with_context(&home, &global(), "secrets export", |context| {
        let (store, _) = context.store().unwrap();
        store.list().unwrap();
        store.get(&EntryName::parse("P").unwrap()).unwrap()
    });
    // Assert
    assert!(found.is_some());
    assert_eq!(remembered(&home.dirs).unwrap(), None);
}

#[test]
fn store_does_not_remember_when_the_first_put_fails() {
    // Arrange
    let home = Home::new(&[]);
    home.system.fail_puts(true);
    // Act
    let (put, _) = with_context(&home, &global(), "secrets import", |context| {
        context.store().unwrap().0.put(&entry("P"), &value())
    });
    // Assert
    assert!(put.is_err());
    assert_eq!(remembered(&home.dirs).unwrap(), None);
}

#[test]
fn store_keeps_the_remembered_adapter_when_another_is_configured_and_an_entry_is_put() {
    // Arrange
    let home = Home::new(&[PASS]);
    let system = system_adapter(home.env.os());
    remember(&home.dirs, system, now(), &SequenceRandom::new()).unwrap();
    home.config("secrets:\n  backend: vault\n");
    home.vault(&[]);
    // Act
    with_context(&home, &global(), "secrets import", |context| {
        context.store().unwrap().0.put(&entry("P"), &value())
    })
    .0
    .unwrap();
    // Assert
    assert_eq!(remembered(&home.dirs).unwrap(), Some(system));
}

#[test]
fn store_keeps_the_vault_when_it_has_entries_and_the_state_file_is_gone() {
    // Arrange
    let home = Home::new(&[]);
    home.vault(&["P"]);
    remember(&home.dirs, Adapter::Vault, now(), &SequenceRandom::new()).unwrap();
    fs::remove(&state_file(&home.dirs)).unwrap();
    // Act
    let (choice, _) = with_context(&home, &global(), "secrets list", |context| {
        context.store().map(|(_, choice)| choice.clone())
    });
    // Assert
    let choice: Choice = choice.unwrap();
    assert_eq!(choice.adapter, Adapter::Vault);
    assert_eq!(choice.reason, "it holds your entries");
}

#[test]
fn store_notes_once_where_the_entries_stay_when_the_config_names_another_store() {
    // Arrange
    let home = Home::new(&[]);
    let system = system_adapter(home.env.os());
    remember(&home.dirs, system, now(), &SequenceRandom::new()).unwrap();
    home.config("secrets:\n  backend: vault\n");
    // Act
    let (_, messages) = with_context(&home, &global(), "secrets list", |context| {
        context.store().unwrap();
        context.store().unwrap();
    });
    // Assert
    let note = format!(
        "the entries in the {} store stay there; move them with droidless secrets migrate --to vault",
        system.label()
    );
    assert_eq!(messages, format!("{note}\n"));
}

#[test]
fn developer_prefers_the_option_over_the_config_when_both_are_set() {
    // Arrange
    let home = Home::new(&[]);
    home.config("developer: \"111\"\n");
    let mut global = global();
    global.developer = Some("222".to_owned());
    // Act
    let (developer, _) = with_context(&home, &global, "secrets list", |context| {
        context.developer().map(str::to_owned)
    });
    // Assert
    assert_eq!(developer.as_deref(), Some("222"));
}

#[test]
fn vault_is_a_config_error_when_the_chosen_store_is_the_systems() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let (vault, _) = with_context(&home, &global(), "secrets list", |context| {
        context.vault().map(drop)
    });
    // Assert
    assert_eq!(vault.unwrap_err().stage(), Stage::Config);
}

#[test]
fn resolver_reads_the_chosen_store_when_no_variable_names_the_secret() {
    // Arrange
    let home = Home::new(&[]);
    home.system.put(&entry("P"), &value()).unwrap();
    // Act
    let (resolved, _) = with_context(&home, &global(), "secrets export", |context| {
        context.resolver().resolve("P", None)
    });
    // Assert
    let resolved = resolved.unwrap().unwrap();
    assert_eq!(resolved.secret.expose(), b"s3cret");
}

#[test]
fn finish_writes_the_unlock_hint_when_the_vault_asked_the_passphrase() {
    // Arrange
    let home = Home::new(&[PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["P"]);
    // Act
    let (_, messages) = with_context(&home, &global(), "secrets export", |context| {
        let (store, _) = context.store().unwrap();
        store.get(&EntryName::parse("P").unwrap()).unwrap();
        context.finish();
    });
    // Assert
    assert_eq!(messages, format!("{HINT}\n"));
}

#[test]
fn finish_writes_no_hint_when_the_output_is_json() {
    // Arrange
    let home = Home::new(&[PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["P"]);
    let mut global = global();
    global.json = true;
    // Act
    let (_, messages) = with_context(&home, &global, "secrets export", |context| {
        let (store, _) = context.store().unwrap();
        store.get(&EntryName::parse("P").unwrap()).unwrap();
        context.finish();
    });
    // Assert
    assert_eq!(home.asker.asked().len(), 1);
    assert_eq!(messages, "");
}

#[cfg(unix)]
#[test]
fn run_ends_at_the_timeout_when_a_tool_leaves_a_grandchild() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let leader = dir.path().join("leader");
    let seams = Seams::real(&Env::from_process()).unwrap();
    let command = droidless_core::Command::new("sh")
        .arg("-c")
        .arg("echo $$ > \"$1\"; sleep 30 & wait")
        .arg("sh")
        .arg(leader.display().to_string())
        .timeout(Duration::from_millis(200));
    // While the tool runs: its process id, and whether it leads a group of its own.
    let watcher = std::thread::spawn(move || {
        (0..2_000).find_map(|_| {
            let pid = std::fs::read_to_string(&leader)
                .ok()
                .and_then(|text| text.trim().parse::<u32>().ok());
            if pid.is_none() {
                ThreadSleeper.sleep(Duration::from_millis(1));
            }
            pid.map(|pid| (pid, droidless_sys::unix::group_has_a_process(pid)))
        })
    });
    // Act
    let outcome = seams.runner.run(&command);
    // Assert
    assert_eq!(outcome.unwrap_err().stage(), Stage::Run);
    let (group, led) = watcher.join().unwrap().unwrap();
    assert!(led, "the tool did not lead a process group of its own");
    let gone = (0..500).any(|_| {
        let left = droidless_sys::unix::group_has_a_process(group);
        if left {
            ThreadSleeper.sleep(Duration::from_millis(10));
        }
        !left
    });
    assert!(gone, "the group {group} still has a process");
}
