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
    ScriptedTransport, SequenceRandom,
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
            granted: true,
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
/// answers and an unlock agent. The account half's tests (`context/api_test.rs`) share it.
pub(super) struct Home {
    _dir: TempDir,
    pub(super) env: Env,
    pub(super) dirs: Dirs,
    user: u32,
    asker: Arc<ScriptedPassphrase>,
    pub(super) system: Arc<MemoryStore>,
    holder: Arc<HeldKeys>,
}

impl Home {
    /// Whether the tests run as root, which a read-only directory does not stop; a test that
    /// relies on a refused write returns early then, as `rescue_test.rs` does.
    #[cfg(unix)]
    pub(super) fn is_root(&self) -> bool {
        self.user == 0
    }

    pub(super) fn new(answers: &[&str]) -> Self {
        Self::with_vars(answers, &[])
    }

    /// A home whose environment also has `vars`.
    pub(super) fn with_vars(answers: &[&str], vars: &[(&str, &str)]) -> Self {
        let dir = TempDir::new().unwrap();
        let at = |name: &str| dir.path().join(name).display().to_string();
        let mut pairs = vec![
            ("HOME".to_owned(), at("home")),
            ("XDG_CONFIG_HOME".to_owned(), at("config")),
            ("XDG_DATA_HOME".to_owned(), at("data")),
            ("XDG_STATE_HOME".to_owned(), at("state")),
            ("APPDATA".to_owned(), at("appdata")),
            ("LOCALAPPDATA".to_owned(), at("local")),
        ];
        pairs.extend(
            vars.iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned())),
        );
        let env = Env::from_pairs(pairs);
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
                random: Arc::new(OsRandom),
                kdf: KDF,
                user_id: self.user,
            },
        );
        vault.init().unwrap();
        for name in names {
            vault.put(&entry(name), &value()).unwrap();
        }
    }

    pub(super) fn seams(&self) -> Seams {
        Seams {
            clock: Arc::new(FakeClock::at(now())),
            sleeper: Arc::new(RecordingSleeper::new()),
            runner: Arc::new(ScriptedProcessRunner::new()),
            random: Arc::new(OsRandom),
            asker: self.asker.clone(),
            program: Ok(PathBuf::from("droidless")),
            user_id: self.user,
            group_id: crate::home::GROUP,
            system_store: Some(self.system.clone()),
            holder: Some(self.holder.clone()),
            pins_callers: || true,
            system_keyring: false,
            transport: Some(Arc::new(ScriptedTransport::new())),
            media_workers: 1,
            platform: droidless_core::Platform::current(),
            sdk_pins: droidless_core::sdk_pins,
            console: None,
        }
    }
}

fn now() -> std::time::SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_700_000_000)
}

pub(super) fn entry(name: &str) -> Entry {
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

pub(super) fn global() -> GlobalArgs {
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
pub(super) fn with_context<T>(
    home: &Home,
    global: &GlobalArgs,
    path: &'static str,
    act: impl FnOnce(&mut Context<'_>) -> T,
) -> (T, String) {
    with_context_seams(home, global, path, home.seams(), act)
}

/// `with_context`, with the seams given.
pub(super) fn with_context_seams<T>(
    home: &Home,
    global: &GlobalArgs,
    path: &'static str,
    seams: Seams,
    act: impl FnOnce(&mut Context<'_>) -> T,
) -> (T, String) {
    let settings = Settings::from(global, &home.env, true, true, prompts_at(path)).unwrap();
    let (messages, captured) = Messages::capture();
    let mut out = Vec::new();
    let mut input = Cursor::new(b"y\n".to_vec());
    let ui = Ui::new(&mut out, messages, settings.mode);
    let mut context =
        Context::new(&home.env, global, settings, seams, ui, &mut input, path).unwrap();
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
fn accept_licence_is_exit_23_under_json_without_the_flag_when_at_a_terminal() {
    // Arrange
    let home = Home::new(&[]);
    let mut json = global();
    json.json = true;
    // Act
    let (answer, shown) = with_context(&home, &json, "secrets init", |context| {
        context.accept_licence("Accept?", false)
    });
    // Assert
    let error = answer.unwrap_err();
    assert_eq!(error.exit_code(), 23);
    assert_eq!(error.stage(), Stage::Input);
    assert!(!shown.contains("[y/N]"), "{shown}");
}

#[test]
fn accept_licence_is_ok_under_json_when_the_flag_is_given() {
    // Arrange
    let home = Home::new(&[]);
    let mut json = global();
    json.json = true;
    // Act
    let (answer, _) = with_context(&home, &json, "secrets init", |context| {
        context.accept_licence("Accept?", true)
    });
    // Assert
    assert!(answer.is_ok());
}

#[test]
fn accept_licence_takes_a_typed_y_and_ignores_yes_when_at_a_terminal() {
    // Arrange
    let home = Home::new(&[]);
    let mut yes = global();
    yes.yes = true;
    // Act
    let (answer, shown) = with_context(&home, &yes, "secrets init", |context| {
        context.accept_licence("Accept?", false)
    });
    // Assert
    assert!(answer.is_ok());
    assert!(shown.contains("Accept? [y/N]"), "{shown}");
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
    let developer = developer_of(&home, &global);
    // Assert
    assert_eq!(developer.unwrap().as_deref(), Some("222"));
}

fn developer_of(home: &Home, global: &GlobalArgs) -> Result<Option<String>> {
    let (developer, _) = with_context(home, global, "secrets list", |context| {
        context
            .developer()
            .map(|developer| developer.map(str::to_owned))
    });
    developer
}

fn in_project(yaml: &str) -> (TempDir, GlobalArgs) {
    let project = TempDir::new().unwrap();
    std::fs::write(project.path().join("droidless.yml"), yaml).unwrap();
    let mut global = global();
    global.project = Some(project.path().to_path_buf());
    (project, global)
}

#[test]
fn developer_comes_from_droidless_yml_when_no_flag_is_given() {
    // Arrange
    let home = Home::new(&[]);
    home.config("developer: \"111\"\n");
    let (_project, global) = in_project("developer: \"222\"\n");
    // Act
    let developer = developer_of(&home, &global);
    // Assert
    assert_eq!(developer.unwrap().as_deref(), Some("222"));
}

#[test]
fn developer_comes_from_the_config_when_droidless_yml_names_none() {
    // Arrange
    let home = Home::new(&[]);
    home.config("developer: \"111\"\n");
    let (_project, global) = in_project("package: com.example.app\n");
    // Act
    let developer = developer_of(&home, &global);
    // Assert
    assert_eq!(developer.unwrap().as_deref(), Some("111"));
}

#[test]
fn developer_comes_from_the_flag_when_droidless_yml_names_another() {
    // Arrange
    let home = Home::new(&[]);
    home.config("developer: \"111\"\n");
    let (_project, mut global) = in_project("developer: \"222\"\n");
    global.developer = Some("333".to_owned());
    // Act
    let developer = developer_of(&home, &global);
    // Assert
    assert_eq!(developer.unwrap().as_deref(), Some("333"));
}

#[test]
fn developer_is_exit_10_when_droidless_yml_is_broken_and_no_flag_is_given() {
    // Arrange
    let home = Home::new(&[]);
    let (_project, broken) = in_project("unknownKey: x\n");
    let (_other, mut flagged) = in_project("unknownKey: x\n");
    flagged.developer = Some("333".to_owned());
    // Act
    let error = developer_of(&home, &broken).unwrap_err();
    let with_flag = developer_of(&home, &flagged);
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(error.cause().starts_with("droidless.yml: "), "{error}");
    assert_eq!(with_flag.unwrap().as_deref(), Some("333"));
}

#[test]
fn api_commands_are_exit_10_when_droidless_yml_is_broken_and_no_developer_is_given() {
    // Arrange
    let home = crate::home::Home::new(&[]).with_play();
    let project = home.project(&[("droidless.yml", b"unknownKey: x\n")]);
    let project = project.display().to_string();
    // Act
    let ran = home.run(
        &[
            "--project",
            &project,
            "builds",
            "list",
            "--app",
            "com.example.app",
        ],
        false,
    );
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(
        ran.messages.contains("[config] droidless.yml: "),
        "{}",
        ran.messages
    );
    assert!(home.calls().is_empty());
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
fn account_resolver_reads_the_chosen_store_when_no_variable_names_the_secret() {
    // Arrange
    let home = Home::new(&[]);
    home.system.put(&entry("P"), &value()).unwrap();
    // Act
    let (resolved, _) = with_context(&home, &global(), "secrets export", |context| {
        context.account_resolver().resolve("P", None)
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
        context.finish(&Ok(()));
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
        context.finish(&Ok(()));
    });
    // Assert
    assert_eq!(home.asker.asked().len(), 1);
    assert_eq!(messages, "");
}

/// Asks the vault's passphrase for `P` in the command at `path`, then finishes with `outcome`;
/// the messages.
fn finish_after_asking(home: &Home, path: &'static str, outcome: &Result<()>) -> String {
    with_context(home, &global(), path, |context| {
        let (store, _) = context.store().unwrap();
        store.get(&EntryName::parse("P").unwrap()).unwrap();
        context.finish(outcome);
    })
    .1
}

#[test]
fn finish_writes_no_hint_when_the_command_is_unlock_or_session() {
    // Arrange
    let home = Home::new(&[PASS, PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["P"]);
    // Act
    let unlock = finish_after_asking(&home, "unlock", &Ok(()));
    let session = finish_after_asking(&home, "session", &Ok(()));
    // Assert
    assert_eq!(home.asker.asked().len(), 2);
    assert_eq!(unlock, "");
    assert_eq!(session, "");
}

/// With no holder, no kernel keyring (the tests never reach it) and a kernel that cannot pin an
/// agent's callers, nothing holds an unlock.
#[test]
fn finish_writes_no_hint_when_nothing_here_can_hold_an_unlock() {
    // Arrange
    let home = Home::new(&[PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["P"]);
    let mut seams = home.seams();
    seams.holder = None;
    seams.pins_callers = || false;
    // Act
    let (_, messages) = with_context_seams(&home, &global(), "secrets export", seams, |context| {
        let (store, _) = context.store().unwrap();
        store.get(&EntryName::parse("P").unwrap()).unwrap();
        context.finish(&Ok(()));
    });
    // Assert
    assert_eq!(home.asker.asked().len(), 1);
    assert_eq!(messages, "");
}

#[test]
fn finish_writes_no_hint_when_the_command_failed() {
    // Arrange
    let home = Home::new(&[PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["P"]);
    let failed = Err(Error::new(Stage::Config, "the export failed"));
    // Act
    let messages = finish_after_asking(&home, "secrets export", &failed);
    // Assert
    assert_eq!(home.asker.asked().len(), 1);
    assert_eq!(messages, "");
}

/// A system store whose status would fail, as a scan of every item might; its probe answers.
#[derive(Debug)]
struct ProbeOnly(MemoryStore);

impl SecretStore for ProbeOnly {
    fn adapter(&self) -> Adapter {
        self.0.adapter()
    }
    fn get(&self, name: &EntryName) -> Result<Option<(Entry, Secret)>> {
        self.0.get(name)
    }
    fn put(&self, entry: &Entry, secret: &Secret) -> Result<()> {
        self.0.put(entry, secret)
    }
    fn remove(&self, name: &EntryName) -> Result<bool> {
        self.0.remove(name)
    }
    fn list(&self) -> Result<Vec<Entry>> {
        self.0.list()
    }
    fn status(&self) -> Result<StoreStatus> {
        Err(Error::new(Stage::Config, "the status was read"))
    }
    fn value_max(&self) -> usize {
        self.0.value_max()
    }
    fn probe(&self) -> Result<()> {
        Ok(())
    }
}

#[test]
fn store_chooses_the_systems_by_its_probe_alone_when_nothing_else_decides() {
    // Arrange
    let home = Home::new(&[]);
    let adapter = system_adapter(home.env.os());
    let mut seams = home.seams();
    seams.system_store = Some(Arc::new(ProbeOnly(MemoryStore::new(adapter))));
    let settings =
        Settings::from(&global(), &home.env, true, true, prompts_at("secrets list")).unwrap();
    let (messages, _) = Messages::capture();
    let mut out = Vec::new();
    let mut input = Cursor::new(Vec::new());
    let global = global();
    let context = Context::new(
        &home.env,
        &global,
        settings,
        seams,
        Ui::new(&mut out, messages, settings.mode),
        &mut input,
        "secrets list",
    )
    .unwrap();
    // Act
    let choice = context.store().map(|(_, choice)| choice.clone());
    // Assert
    assert_eq!(choice.unwrap().adapter, adapter);
}

#[test]
fn store_value_max_is_the_systems_when_it_remembers_the_first_put() {
    // Arrange
    let home = Home::new(&[]);
    let adapter = system_adapter(home.env.os());
    let mut seams = home.seams();
    seams.system_store = Some(Arc::new(MemoryStore::holding_at_most(adapter, 64 * 1024)));
    // Act
    let (max, _) = with_context_seams(&home, &global(), "secrets import", seams, |context| {
        let (store, _) = context.store().unwrap();
        store.value_max()
    });
    // Assert
    assert_eq!(max, 64 * 1024);
}

#[cfg(unix)]
#[test]
fn store_put_succeeds_with_a_warning_when_the_state_file_cannot_be_written() {
    // Arrange
    let home = Home::new(&[]);
    if home.is_root() {
        return;
    }
    fs::create_private_dir(&home.dirs.state).unwrap();
    let locked = droidless_testkit::ModeGuard::set(&home.dirs.state, 0o500);
    // Act
    let (put, messages) = with_context(&home, &global(), "secrets import", |context| {
        let (store, _) = context.store().unwrap();
        let first = store.put(&entry("P"), &value());
        let second = store.put(&entry("Q"), &value());
        (first, second)
    });
    // Assert
    drop(locked);
    put.0.unwrap();
    put.1.unwrap();
    assert!(
        home.system
            .get(&EntryName::parse("P").unwrap())
            .unwrap()
            .is_some()
    );
    assert_eq!(remembered(&home.dirs).unwrap(), None);
    assert_eq!(messages.lines().count(), 1, "{messages}");
    assert!(
        messages.starts_with("the entry is stored, but "),
        "{messages}"
    );
    assert!(
        messages.contains(&state_file(&home.dirs).display().to_string()),
        "{messages}"
    );
}

#[test]
fn program_is_a_run_error_with_a_fix_when_the_running_program_was_not_found() {
    // Arrange
    let home = Home::new(&[]);
    let mut seams = home.seams();
    seams.program = Err("could not find the running program: gone".to_owned());
    let settings = Settings::from(&global(), &home.env, true, true, prompts_at("unlock")).unwrap();
    let (messages, _) = Messages::capture();
    let mut out = Vec::new();
    let mut input = Cursor::new(Vec::new());
    let global = global();
    let context = Context::new(
        &home.env,
        &global,
        settings,
        seams,
        Ui::new(&mut out, messages, settings.mode),
        &mut input,
        "unlock",
    )
    .unwrap();
    // Act
    let program = context.program();
    // Assert
    let error = program.unwrap_err();
    assert_eq!(error.stage(), Stage::Run);
    assert_eq!(error.cause(), "could not find the running program: gone");
    assert!(error.to_string().contains(" — "), "{error}");
}

#[cfg(unix)]
#[test]
fn run_ends_at_the_timeout_when_a_tool_leaves_a_grandchild() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let leader = dir.path().join("leader");
    let seams = Seams::real(&Env::from_process());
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

const CLOSED: &str = "[config] the secret store is closed here (DROIDLESS_NO_SECRET_STORE=1) — give \
                      the secret in its NAME or NAME_FILE variable";

#[test]
fn store_is_a_config_error_naming_the_variable_when_the_secret_store_is_closed() {
    // Arrange
    let home = Home::with_vars(&[], &[("DROIDLESS_NO_SECRET_STORE", "1")]);
    home.system.put(&entry("P"), &value()).unwrap();
    // Act
    let (store, _) = with_context(&home, &global(), "secrets export", |context| {
        context.store().map(drop)
    });
    // Assert
    let error = store.unwrap_err();
    assert_eq!(error.exit_code(), 10);
    assert_eq!(error.to_string(), CLOSED);
}

#[test]
fn vault_store_is_a_config_error_when_the_secret_store_is_closed() {
    // Arrange
    let home = Home::with_vars(&[], &[("DROIDLESS_NO_SECRET_STORE", "1")]);
    // Act
    let (vault, _) = with_context(&home, &global(), "secrets migrate", |context| {
        context.vault_store().map(drop)
    });
    // Assert
    let error = vault.unwrap_err();
    assert_eq!(error.exit_code(), 10);
    assert_eq!(error.to_string(), CLOSED);
}

#[test]
fn open_is_a_config_error_for_every_adapter_when_the_secret_store_is_closed() {
    // Arrange
    let home = Home::with_vars(&[], &[("DROIDLESS_NO_SECRET_STORE", "1")]);
    home.config("secrets:\n  helper: pass\n");
    let adapters = [
        Adapter::Vault,
        Adapter::Helper,
        system_adapter(home.env.os()),
    ];
    // Act
    let (opened, _) = with_context(&home, &global(), "secrets rm", |context| {
        adapters
            .iter()
            .map(|adapter| context.open(*adapter).map(drop))
            .collect::<Vec<_>>()
    });
    // Assert
    for result in opened {
        assert_eq!(result.unwrap_err().to_string(), CLOSED);
    }
}

#[test]
fn require_developer_is_a_usage_error_when_no_developer_is_chosen() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let (developer, _) = with_context(&home, &global(), "secrets list", |context| {
        context.require_developer().map(str::to_owned)
    });
    // Assert
    assert_eq!(
        developer.unwrap_err().to_string(),
        "[usage] which developer account is this for? — pass --developer <id>, or run droidless \
         developer use <id>"
    );
}

#[test]
fn account_store_answers_exit_20_when_the_store_is_gone() {
    // Arrange
    let home = Home::new(&[]);
    let system = system_adapter(home.env.os());
    remember(&home.dirs, system, now(), &SequenceRandom::new()).unwrap();
    home.system.answer(false);
    // Act
    let (opened, _) = with_context(&home, &global(), "secrets list", |context| {
        context.account_store().map(drop)
    });
    // Assert
    let error = opened.unwrap_err();
    assert_eq!(error.exit_code(), 20);
    assert!(error.to_string().contains("secrets migrate"), "{error}");
}

#[test]
fn account_store_answers_exit_20_when_a_put_fails() {
    // Arrange
    let home = Home::new(&[]);
    home.system.fail_puts(true);
    // Act
    let (put, _) = with_context(&home, &global(), "secrets import", |context| {
        let (store, _) = context.account_store().unwrap();
        store.put(&entry("P"), &value())
    });
    // Assert
    assert_eq!(put.unwrap_err().exit_code(), 20);
}

#[test]
fn account_store_is_exit_20_when_the_secret_store_is_closed() {
    // Arrange
    let home = Home::with_vars(&[], &[("DROIDLESS_NO_SECRET_STORE", "1")]);
    // Act
    let (opened, _) = with_context(&home, &global(), "secrets list", |context| {
        context.account_store().map(drop)
    });
    // Assert
    let error = opened.unwrap_err();
    assert_eq!(error.exit_code(), 20);
    assert!(
        error.to_string().contains("DROIDLESS_NO_SECRET_STORE=1"),
        "{error}"
    );
}

#[test]
fn account_store_forwards_value_max_when_asked() {
    // Arrange
    let home = Home::new(&[]);
    let mut seams = home.seams();
    let adapter = system_adapter(home.env.os());
    seams.system_store = Some(Arc::new(MemoryStore::holding_at_most(adapter, 64 * 1024)));
    // Act
    let (max, _) = with_context_seams(&home, &global(), "secrets import", seams, |context| {
        context.account_store().unwrap().0.value_max()
    });
    // Assert
    assert_eq!(max, 64 * 1024);
}

#[test]
fn require_amd64_probes_the_21_base_when_jdk_is_25() {
    // Arrange
    let home = Home::new(&[]);
    let project = TempDir::new().unwrap();
    std::fs::write(project.path().join("droidless.yml"), "jdk: 25\n").unwrap();
    let mut global = global();
    global.project = Some(project.path().to_path_buf());
    let answer = |stdout: &[u8]| droidless_core::Output {
        status: 0,
        stdout: stdout.to_vec().into(),
        stderr: Vec::new().into(),
    };
    let runner = Arc::new(
        ScriptedProcessRunner::new()
            .then(answer(b"linux\n"))
            .then(answer(b"")),
    );
    let mut seams = home.seams();
    seams.runner = runner.clone();
    seams.platform = droidless_core::Platform {
        os: droidless_core::Os::Linux,
        arch: droidless_core::Arch::Aarch64,
    };
    // Act
    let (result, _) = with_context_seams(&home, &global, "build", seams, |context| {
        let docker = Docker::require(&*runner, context.seams.platform)?;
        context.require_amd64(&docker, Pull::Never)
    });
    // Assert
    result.unwrap();
    let ran = runner.ran();
    assert_eq!(ran.len(), 2);
    let base = droidless_core::image_base(Some(21)).unwrap();
    assert!(ran[1].args.contains(&base), "{:?}", ran[1].args);
}
