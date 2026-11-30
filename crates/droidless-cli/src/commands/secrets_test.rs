use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{Dirs, Env, Interaction, Messages, Os, Secret, fs};
use droidless_secrets::{
    Adapter, Entry, EntryName, Kind, Metadata, SecretStore, remember, remembered, system_adapter,
};
use droidless_testkit::{
    FakeClock, MemoryStore, RecordingSleeper, ScriptedPassphrase, ScriptedProcessRunner,
    SequenceRandom,
};
use droidless_vault::{KdfParams, VaultDeps, VaultLocation, VaultStore};
use serde_json::Value;
use tempfile::TempDir;

use super::*;
use crate::app::{Io, run_with};
use crate::context::Seams;

const PASS: &str = "correct horse";
const NEW_PASS: &str = "battery staple";
const HINT: &str = "Run droidless unlock to be asked once per terminal.";
const KDF: KdfParams = KdfParams {
    log_n: 10,
    r: 8,
    p: 1,
};

/// A scratch home: its directories, the passphrases the user will type and a system store.
struct Home {
    _dir: TempDir,
    env: Env,
    dirs: Dirs,
    user: u32,
    asker: Arc<ScriptedPassphrase>,
    system: Arc<MemoryStore>,
}

/// What a run wrote.
struct Ran {
    code: u8,
    out: String,
    messages: String,
}

impl Ran {
    fn json(&self) -> Value {
        serde_json::from_str(&self.out).unwrap()
    }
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
            system: Arc::new(MemoryStore::new(system_adapter(Os::current()))),
        }
    }

    fn config(&self, yaml: &str) {
        fs::create_private_dir(&self.dirs.config).unwrap();
        std::fs::write(self.dirs.config.join("config.yml"), yaml).unwrap();
    }

    fn location(&self) -> VaultLocation {
        VaultLocation::from_dirs(&self.dirs)
    }

    /// A vault store that answers with `answers`, apart from the one a run uses.
    fn vault_with(&self, answers: &[&str]) -> VaultStore {
        VaultStore::new(
            self.location(),
            VaultDeps {
                asker: Arc::new(ScriptedPassphrase::new(answers.iter().copied())),
                interaction: Interaction {
                    yes: false,
                    no_input: false,
                    terminal: true,
                },
                cache: None,
                clock: Arc::new(FakeClock::at(
                    UNIX_EPOCH + Duration::from_secs(1_700_000_000),
                )),
                random: Arc::new(SequenceRandom::new()),
                kdf: KDF,
                user_id: self.user,
            },
        )
    }

    /// A vault holding `s3cret` under each of `names`, made with a passphrase typed elsewhere.
    fn vault(&self, names: &[&str]) {
        let vault = self.vault_with(&[PASS, PASS]);
        vault.init().unwrap();
        for name in names {
            let fields = BTreeMap::from([("clientEmail".to_owned(), "a@b".to_owned())]);
            let entry = Entry {
                name: EntryName::parse(name).unwrap(),
                metadata: Metadata {
                    kind: Kind::ServiceAccount,
                    developer: name.split_once('@').map(|(_, id)| id.to_owned()),
                    created: 1_700_000_000,
                    expires: None,
                    fields,
                },
            };
            vault
                .put(&entry, &Secret::from("s3cret".to_owned()))
                .unwrap();
        }
    }

    fn seams(&self) -> Seams {
        Seams {
            clock: Arc::new(FakeClock::at(
                UNIX_EPOCH + Duration::from_secs(1_700_000_000),
            )),
            sleeper: Arc::new(RecordingSleeper::new()),
            runner: Arc::new(ScriptedProcessRunner::new()),
            random: Arc::new(SequenceRandom::new()),
            asker: self.asker.clone(),
            program: Ok(PathBuf::from("droidless")),
            user_id: self.user,
            system_store: Some(self.system.clone()),
            holder: Some(Arc::new(Held)),
        }
    }

    fn run(&self, args: &[&str], terminal: bool) -> Ran {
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

/// An unlock agent that holds nothing.
#[derive(Debug)]
struct Held;

impl droidless_vault::KeyCache for Held {
    fn get(&self, _: &str) -> droidless_core::Result<Option<Secret>> {
        Ok(None)
    }

    fn put(
        &self,
        store_id: &str,
        _: &Secret,
        _: droidless_vault::Hold,
    ) -> droidless_core::Result<droidless_vault::Held> {
        Ok(droidless_vault::Held {
            store_id: store_id.to_owned(),
            place: droidless_vault::Place::Agent,
            until: 0,
            idle_until: None,
            lease: false,
        })
    }

    fn forget(&self) -> droidless_core::Result<usize> {
        Ok(0)
    }

    fn held(&self) -> droidless_core::Result<Vec<droidless_vault::Held>> {
        Ok(Vec::new())
    }
}

#[test]
fn status_names_the_adapter_and_why_when_asked_as_json() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    // Act
    let ran = home.run(&["--json", "secrets", "status"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["adapter"], "vault");
    assert_eq!(json["reason"], "secrets.backend in config.yml");
    assert_eq!(json["entries"], 0);
    assert_eq!(json["locked"], true);
    assert_eq!(json["held"], Value::Array(Vec::new()));
    assert!(home.asker.asked().is_empty());
}

#[test]
fn status_names_the_adapter_in_a_sentence_when_asked_as_text() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["P"]);
    // Act
    let ran = home.run(&["secrets", "status"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.out
            .starts_with("Secrets are kept in vault (secrets.backend in config.yml).\n"),
        "{}",
        ran.out
    );
    assert!(home.asker.asked().is_empty());
}

#[test]
fn status_is_exit_10_naming_migrate_when_the_remembered_store_is_gone() {
    // Arrange
    let home = Home::new(&[]);
    let adapter = system_adapter(Os::current());
    remember(
        &home.dirs,
        adapter,
        UNIX_EPOCH + Duration::from_secs(1_700_000_000),
        &SequenceRandom::new(),
    )
    .unwrap();
    home.system.answer(false);
    // Act
    let ran = home.run(&["secrets", "status"], true);
    // Assert
    assert_eq!(ran.code, 10);
    assert!(ran.messages.starts_with("[config] "), "{}", ran.messages);
    assert!(ran.messages.contains("migrate"), "{}", ran.messages);
}

#[test]
fn screen_lock_ends_an_unlock_when_the_system_is_macos_and_the_config_leaves_it_on() {
    // Arrange / Act
    let texts = [Os::Macos, Os::Linux, Os::Windows].map(|os| screen_lock(os, true));
    // Assert
    assert_eq!(
        texts,
        [
            "ends an unlock",
            "no effect on this system",
            "no effect on this system"
        ]
    );
}

#[test]
fn screen_lock_is_off_when_the_config_turns_it_off_on_any_system() {
    // Arrange / Act
    let texts = [Os::Macos, Os::Linux, Os::Windows].map(|os| screen_lock(os, false));
    // Assert
    assert_eq!(texts, ["off", "off", "off"]);
}

#[test]
fn list_prints_names_and_never_a_value_when_the_store_has_entries() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["NAME@123", "OTHER"]);
    // Act
    let text = home.run(&["secrets", "list"], true);
    let json = home.run(&["--json", "secrets", "list"], true);
    // Assert
    for ran in [&text, &json] {
        assert_eq!(ran.code, 0, "{}", ran.messages);
        assert!(!ran.out.contains("s3cret"));
        assert!(!ran.messages.contains("s3cret"));
    }
    assert!(home.asker.asked().is_empty());
    assert_eq!(
        text.out,
        "NAME@123  service-account  2023-11-14  clientEmail=a@b\n\
         OTHER  service-account  2023-11-14  clientEmail=a@b\n"
    );
}

#[test]
fn list_is_a_sorted_array_of_entries_when_asked_as_json() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["NAME@123"]);
    // Act
    let ran = home.run(&["--json", "secrets", "list"], true);
    // Assert
    let expected: Value = serde_json::json!({"entries": [{
        "created": "2023-11-14T22:13:20Z",
        "developer": "123",
        "expires": null,
        "fields": {"clientEmail": "a@b"},
        "kind": "service-account",
        "name": "NAME@123"
    }]});
    assert_eq!(ran.json(), expected);
}

#[test]
fn init_creates_the_vault_and_remembers_it_when_no_system_store_answers() {
    // Arrange
    let home = Home::new(&[PASS, PASS]);
    home.system.answer(false);
    // Act
    let ran = home.run(&["--json", "secrets", "init"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.location().file().exists());
    assert_eq!(remembered(&home.dirs).unwrap(), Some(Adapter::Vault));
    let json = ran.json();
    assert_eq!(json["adapter"], "vault");
    assert_eq!(json["created"], true);
    assert_eq!(json["dryRun"], false);
    assert_eq!(
        json["location"],
        home.location().file().display().to_string()
    );
}

#[test]
fn init_creates_nothing_and_asks_nothing_when_it_is_a_dry_run() {
    // Arrange
    let home = Home::new(&[]);
    home.system.answer(false);
    // Act
    let ran = home.run(&["--json", "secrets", "init", "--dry-run"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.asker.asked().is_empty());
    assert!(!home.location().dir.exists());
    assert_eq!(remembered(&home.dirs).unwrap(), None);
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["created"], false);
}

#[test]
fn init_needs_no_setup_when_the_system_store_answers() {
    // Arrange
    let home = Home::new(&[]);
    let label = system_adapter(Os::current()).label();
    // Act
    let ran = home.run(&["secrets", "init"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, format!("The {label} needs no setup.\n"));
    assert!(!home.location().dir.exists());
    assert!(home.asker.asked().is_empty());
}

#[test]
fn init_is_exit_23_and_creates_nothing_when_run_with_no_input() {
    // Arrange
    let home = Home::new(&[]);
    home.system.answer(false);
    // Act
    let ran = home.run(&["--no-input", "secrets", "init"], true);
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(home.asker.asked().is_empty());
    assert!(!home.location().dir.exists());
    assert_eq!(remembered(&home.dirs).unwrap(), None);
}

#[test]
fn init_is_exit_23_when_stdin_is_not_a_terminal() {
    // Arrange
    let home = Home::new(&[]);
    home.system.answer(false);
    // Act
    let ran = home.run(&["secrets", "init"], false);
    // Assert
    assert_eq!(ran.code, 23, "{}", ran.messages);
    assert!(home.asker.asked().is_empty());
    assert!(!home.location().dir.exists());
}

#[test]
fn passwd_changes_nothing_when_it_is_a_dry_run() {
    // Arrange
    let home = Home::new(&[PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["P"]);
    // Act
    let ran = home.run(&["--json", "secrets", "passwd", "--dry-run"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.asker.asked().len(), 1);
    let json = ran.json();
    assert_eq!(json["changed"], false);
    assert_eq!(json["dryRun"], true);
    let opened = home
        .vault_with(&[PASS])
        .get(&EntryName::parse("P").unwrap());
    assert!(opened.unwrap().is_some());
}

#[test]
fn passwd_changes_the_passphrase_when_the_new_one_is_given_twice() {
    // Arrange
    let home = Home::new(&[PASS, NEW_PASS, NEW_PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["P"]);
    // Act
    let ran = home.run(&["--json", "secrets", "passwd"], true);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["changed"], true);
    let name = EntryName::parse("P").unwrap();
    assert!(home.vault_with(&[NEW_PASS]).get(&name).unwrap().is_some());
    assert!(home.vault_with(&[PASS]).get(&name).is_err());
}

#[test]
fn passwd_is_a_config_error_when_the_store_is_the_systems() {
    // Arrange
    let home = Home::new(&[]);
    let label = system_adapter(Os::current()).label();
    home.config(&format!("secrets:\n  backend: {label}\n"));
    // Act
    let ran = home.run(&["secrets", "passwd"], true);
    // Assert
    assert_eq!(ran.code, 10);
    assert_eq!(
        ran.messages,
        format!(
            "[config] the {label} has no passphrase of droidless's — change it with the \
             system's own tool\n"
        )
    );
    assert!(home.asker.asked().is_empty());
}

#[test]
fn the_unlock_hint_follows_a_command_when_it_asked_the_passphrase() {
    // Arrange
    let home = Home::new(&[PASS, PASS]);
    home.config("secrets:\n  backend: vault\n");
    home.vault(&["P"]);
    // Act
    let text = home.run(&["secrets", "passwd", "--dry-run"], true);
    let json = home.run(&["--json", "secrets", "passwd", "--dry-run"], true);
    // Assert
    assert_eq!(text.code, 0, "{}", text.messages);
    assert!(
        text.messages.ends_with(&format!("{HINT}\n")),
        "{}",
        text.messages
    );
    assert!(!json.messages.contains(HINT), "{}", json.messages);
}

#[test]
fn nothing_is_written_to_the_streams_apart_from_the_result_when_status_is_asked() {
    // Arrange
    let home = Home::new(&[]);
    home.config("secrets:\n  backend: vault\n");
    // Act
    let ran = home.run(&["secrets", "status"], true);
    // Assert
    assert_eq!(ran.messages, "");
}
