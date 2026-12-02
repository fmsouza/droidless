use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use droidless_core::{Dirs, Interaction, Result, Secret, Stage, fs};
use droidless_secrets::{Entry, EntryName, Kind, Metadata, SecretStore, contract};
use droidless_testkit::{FakeClock, ScriptedPassphrase, SequenceRandom};
use tempfile::TempDir;

use super::*;
use crate::{Held, Hold, Place};

const PASS: &str = "correct horse";

const KDF: KdfParams = KdfParams {
    log_n: 10,
    r: 8,
    p: 1,
};

/// The id of whoever owns what a test creates: the current user on Unix, anything elsewhere.
fn current_user(dir: &Path) -> u32 {
    fs::owner_and_mode(dir).unwrap().map_or(0, |(uid, _)| uid)
}

fn location(dir: &TempDir) -> VaultLocation {
    VaultLocation::from_dirs(&Dirs {
        config: dir.path().join("config"),
        data: dir.path().join("data"),
        state: dir.path().join("state"),
        cache: dir.path().join("cache"),
        runtime: None,
    })
}

fn deps_in(dir: &TempDir, answers: &[&str]) -> (VaultDeps, Arc<ScriptedPassphrase>) {
    let asker = Arc::new(ScriptedPassphrase::new(answers.iter().copied()));
    let deps = VaultDeps {
        asker: asker.clone(),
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
        user_id: current_user(dir.path()),
    };
    (deps, asker)
}

/// A vault in `dir` whose passphrase source answers `answers` in order.
fn vault_in(dir: &TempDir, answers: &[&str]) -> (VaultStore, Arc<ScriptedPassphrase>) {
    let (deps, asker) = deps_in(dir, answers);
    (VaultStore::new(location(dir), deps), asker)
}

#[cfg(unix)]
fn mode_of(path: &Path) -> u32 {
    fs::owner_and_mode(path).unwrap().unwrap().1
}

#[cfg(unix)]
#[test]
fn init_makes_the_store_private_when_the_umask_is_open() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let (vault, _) = vault_in(&dir, &[PASS, PASS]);
    // Act
    vault.init().unwrap();
    // Assert
    let at = location(&dir);
    assert_eq!(mode_of(&at.dir), 0o700);
    assert_eq!(mode_of(&at.file()), 0o600);
    assert_eq!(mode_of(&at.lock()), 0o600);
}

#[test]
fn init_is_a_config_error_when_a_store_exists() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let (first, _) = vault_in(&dir, &[PASS, PASS]);
    first.init().unwrap();
    let before = fs::read(&location(&dir).file()).unwrap();
    let (second, asker) = vault_in(&dir, &["another one", "another one"]);
    // Act
    let error = second.init().unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
    assert_eq!(fs::read(&location(&dir).file()).unwrap(), before);
    assert!(asker.asked().is_empty());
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

fn secret(text: &str) -> Secret {
    Secret::new(text.as_bytes().to_vec())
}

/// A vault in `dir` made under `PASS`, holding `A` = `one`.
fn made_in(dir: &TempDir) {
    let (vault, _) = vault_in(dir, &[PASS, PASS]);
    vault.init().unwrap();
    vault.put(&entry("A"), &secret("one")).unwrap();
}

#[test]
fn list_asks_nothing_when_the_store_is_locked() {
    // Arrange
    let dir = TempDir::new().unwrap();
    made_in(&dir);
    let (vault, asker) = vault_in(&dir, &[]);
    // Act
    let listed = vault.list().unwrap();
    // Assert
    assert_eq!(listed, vec![entry("A")]);
    assert!(asker.asked().is_empty());
    assert!(!vault.asked());
}

#[test]
fn get_asks_once_when_two_secrets_are_read() {
    // Arrange
    let dir = TempDir::new().unwrap();
    made_in(&dir);
    let (writer, _) = vault_in(&dir, &[PASS]);
    writer.put(&entry("B"), &secret("two")).unwrap();
    let (vault, asker) = vault_in(&dir, &[PASS]);
    // Act
    let (a, one) = vault.get(&entry("A").name).unwrap().unwrap();
    let (b, two) = vault.get(&entry("B").name).unwrap().unwrap();
    // Assert
    assert_eq!((a, b), (entry("A"), entry("B")));
    assert_eq!((one.expose(), two.expose()), (&b"one"[..], &b"two"[..]));
    assert_eq!(asker.asked(), vec!["Secret store passphrase".to_string()]);
    assert!(vault.asked());
}

#[test]
fn contract_passes_when_run_against_the_vault() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let (vault, _) = vault_in(&dir, &[PASS, PASS]);
    vault.init().unwrap();
    let (other, _) = vault_in(&dir, &[PASS]);
    // Act
    contract::run(&vault);
    contract::run_concurrent(&vault, &other);
    // Assert
    assert!(vault.list().unwrap().is_empty());
}

#[test]
fn get_is_exit_23_when_the_store_is_locked_under_no_input() {
    // Arrange
    let dir = TempDir::new().unwrap();
    made_in(&dir);
    let (mut deps, asker) = deps_in(&dir, &[PASS]);
    deps.interaction.no_input = true;
    let vault = VaultStore::new(location(&dir), deps);
    // Act
    let error = vault.get(&entry("A").name).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 23);
    assert!(asker.asked().is_empty());
    assert!(!vault.asked());
}

/// A key cache that holds one key, whichever store asks, and counts what it is asked.
#[derive(Debug, Default)]
struct FakeCache {
    key: Mutex<Option<Secret>>,
    gets: AtomicUsize,
    forgets: AtomicUsize,
    /// While set, `forget` fails as an unreachable agent would.
    forget_fails: bool,
    /// What `held` lists; an error when `held_fails`.
    listed: Mutex<Vec<Held>>,
    held_fails: bool,
}

impl FakeCache {
    fn holding(key: Secret) -> Arc<Self> {
        Arc::new(Self {
            key: Mutex::new(Some(key)),
            ..Self::default()
        })
    }
}

impl KeyCache for FakeCache {
    fn get(&self, _store_id: &str) -> Result<Option<Secret>> {
        self.gets.fetch_add(1, Ordering::SeqCst);
        Ok(self.key.lock().unwrap().clone())
    }

    fn put(&self, store_id: &str, data_key: &Secret, hold: Hold) -> Result<Held> {
        *self.key.lock().unwrap() = Some(data_key.clone());
        Ok(Held {
            store_id: store_id.to_string(),
            place: Place::Agent,
            until: hold.duration.as_secs(),
            idle_until: None,
            lease: false,
            granted: true,
        })
    }

    fn forget(&self) -> Result<usize> {
        self.forgets.fetch_add(1, Ordering::SeqCst);
        if self.forget_fails {
            return Err(droidless_core::Error::new(
                Stage::Config,
                "the agent did not answer",
            ));
        }
        Ok(usize::from(self.key.lock().unwrap().take().is_some()))
    }

    fn held(&self) -> Result<Vec<Held>> {
        if self.held_fails {
            return Err(droidless_core::Error::new(
                Stage::Config,
                "the agent did not answer",
            ));
        }
        Ok(self.listed.lock().unwrap().clone())
    }
}

/// What a cache lists for the vault in `dir`.
fn listing(dir: &TempDir, granted: bool) -> Held {
    let id = VaultStore::new(location(dir), deps_in(dir, &[]).0)
        .load()
        .unwrap()
        .unwrap()
        .id()
        .to_string();
    Held {
        store_id: id,
        place: Place::Agent,
        until: 1,
        idle_until: None,
        lease: false,
        granted,
    }
}

/// A vault in `dir` with `cache` and the passphrase source answering `answers`.
fn cached_vault_in(
    dir: &TempDir,
    cache: Arc<FakeCache>,
    answers: &[&str],
) -> (VaultStore, Arc<ScriptedPassphrase>) {
    let (mut deps, asker) = deps_in(dir, answers);
    deps.cache = Some(cache);
    (VaultStore::new(location(dir), deps), asker)
}

#[test]
fn get_uses_the_cached_key_without_asking_when_it_verifies() {
    // Arrange
    let dir = TempDir::new().unwrap();
    made_in(&dir);
    let key = vault_in(&dir, &[PASS]).0.data_key().unwrap();
    let cache = FakeCache::holding(key);
    let (vault, asker) = cached_vault_in(&dir, cache.clone(), &[]);
    // Act
    let (_, value) = vault.get(&entry("A").name).unwrap().unwrap();
    // Assert
    assert_eq!(value.expose(), b"one");
    assert!(asker.asked().is_empty());
    assert!(!vault.asked());
    assert_eq!(vault.status().unwrap().locked, Some(false));
}

#[test]
fn status_is_unlocked_without_fetching_the_key_when_the_cache_grants_it() {
    // Arrange
    let dir = TempDir::new().unwrap();
    made_in(&dir);
    let cache = Arc::new(FakeCache::default());
    cache.listed.lock().unwrap().push(listing(&dir, true));
    let (vault, _) = cached_vault_in(&dir, cache.clone(), &[]);
    // Act
    let status = vault.status().unwrap();
    // Assert
    assert_eq!(status.locked, Some(false));
    assert_eq!(cache.gets.load(Ordering::SeqCst), 0);
}

#[test]
fn status_is_locked_when_the_unlock_belongs_to_another_terminal() {
    // Arrange
    let dir = TempDir::new().unwrap();
    made_in(&dir);
    let cache = Arc::new(FakeCache::default());
    cache.listed.lock().unwrap().push(listing(&dir, false));
    let (vault, _) = cached_vault_in(&dir, cache.clone(), &[]);
    // Act
    let status = vault.status().unwrap();
    // Assert
    assert_eq!(status.locked, Some(true));
    assert_eq!(cache.gets.load(Ordering::SeqCst), 0);
}

#[test]
fn status_is_locked_when_the_cache_fails() {
    // Arrange
    let dir = TempDir::new().unwrap();
    made_in(&dir);
    let cache = Arc::new(FakeCache {
        held_fails: true,
        ..FakeCache::default()
    });
    let (vault, _) = cached_vault_in(&dir, cache, &[]);
    // Act
    let status = vault.status().unwrap();
    // Assert
    assert_eq!(status.locked, Some(true));
}

#[test]
fn get_asks_when_the_cached_key_is_another_stores() {
    // Arrange
    let dir = TempDir::new().unwrap();
    made_in(&dir);
    let cache = FakeCache::holding(Secret::new(vec![0; 32]));
    let (vault, asker) = cached_vault_in(&dir, cache.clone(), &[PASS]);
    let locked = vault.status().unwrap().locked;
    // Act
    let (_, value) = vault.get(&entry("A").name).unwrap().unwrap();
    // Assert
    assert_eq!(locked, Some(true));
    assert_eq!(value.expose(), b"one");
    assert_eq!(asker.asked().len(), 1);
    assert!(cache.gets.load(Ordering::SeqCst) >= 1);
}

#[test]
fn change_passphrase_forgets_the_held_unlock_when_it_succeeds() {
    // Arrange
    let dir = TempDir::new().unwrap();
    made_in(&dir);
    let cache = Arc::new(FakeCache::default());
    let new = "a new passphrase";
    let (vault, asker) = cached_vault_in(&dir, cache.clone(), &[PASS, new, new]);
    // Act
    vault.change_passphrase().unwrap();
    // Assert
    assert_eq!(cache.forgets.load(Ordering::SeqCst), 1);
    assert_eq!(asker.asked().len(), 3);
    let (reader, _) = vault_in(&dir, &[new]);
    assert_eq!(
        reader.get(&entry("A").name).unwrap().unwrap().1.expose(),
        b"one"
    );
    let (old, _) = vault_in(&dir, &[PASS]);
    assert_eq!(
        old.get(&entry("A").name).unwrap_err().stage(),
        Stage::Config
    );
}

#[test]
fn change_passphrase_says_the_passphrase_changed_when_the_held_unlock_cannot_be_dropped() {
    // Arrange
    let dir = TempDir::new().unwrap();
    made_in(&dir);
    let cache = Arc::new(FakeCache {
        forget_fails: true,
        ..FakeCache::default()
    });
    let new = "a new passphrase";
    let (vault, _) = cached_vault_in(&dir, cache.clone(), &[PASS, new, new]);
    // Act
    let error = vault.change_passphrase().unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[config] the passphrase was changed, but the unlock held for this store could not be \
         dropped — run droidless lock"
    );
    let (reader, _) = vault_in(&dir, &[new]);
    assert_eq!(
        reader.get(&entry("A").name).unwrap().unwrap().1.expose(),
        b"one"
    );
}

#[test]
fn change_passphrase_leaves_the_store_readable_when_the_new_passphrase_is_not_confirmed() {
    // Arrange
    let dir = TempDir::new().unwrap();
    made_in(&dir);
    let (vault, asker) = vault_in(&dir, &[PASS, "a new passphrase", "another one"]);
    let error = vault.change_passphrase().unwrap_err();
    // Act
    let read = vault.get(&entry("A").name);
    // Assert
    assert_eq!(error.exit_code(), 23);
    assert_eq!(read.unwrap().unwrap().1.expose(), b"one");
    assert_eq!(asker.asked().len(), 3);
    let (old, _) = vault_in(&dir, &[PASS]);
    assert_eq!(
        old.get(&entry("A").name).unwrap().unwrap().1.expose(),
        b"one"
    );
}

/// Rewrites the vault file in `dir` with `change` applied to its JSON.
fn edit_file(dir: &TempDir, change: impl FnOnce(&mut serde_json::Value)) {
    let path = location(dir).file();
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    change(&mut value);
    let text = serde_json::to_string(&value).unwrap();
    fs::write_atomic(&path, text.as_bytes(), &SequenceRandom::new()).unwrap();
}

/// The names in the vault directory, sorted.
fn names_in(dir: &TempDir) -> Vec<String> {
    fs::list(&location(dir).dir)
        .unwrap()
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn put_leaves_the_old_file_when_the_write_is_refused() {
    // Arrange
    let dir = TempDir::new().unwrap();
    made_in(&dir);
    edit_file(&dir, |v| v["minimumReaderVersion"] = serde_json::json!(2));
    let before = fs::read(&location(&dir).file()).unwrap();
    let (vault, asker) = vault_in(&dir, &[PASS]);
    // Act
    let error = vault.put(&entry("B"), &secret("two")).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[config] the secret store is format version 2; this droidless writes version 1 \
         — upgrade droidless"
    );
    assert_eq!(fs::read(&location(&dir).file()).unwrap(), before);
    assert_eq!(names_in(&dir), vec!["lock", "secrets.vault"]);
    assert!(asker.asked().is_empty());
}

#[test]
fn remove_leaves_the_old_file_when_the_file_needs_a_newer_reader() {
    // Arrange
    let dir = TempDir::new().unwrap();
    made_in(&dir);
    edit_file(&dir, |v| v["minimumReaderVersion"] = serde_json::json!(2));
    let before = fs::read(&location(&dir).file()).unwrap();
    let (vault, _) = vault_in(&dir, &[]);
    // Act
    let error = vault.remove(&entry("A").name).unwrap_err();
    // Assert
    assert!(error.to_string().contains("format version 2"));
    assert_eq!(fs::read(&location(&dir).file()).unwrap(), before);
    assert_eq!(names_in(&dir), vec!["lock", "secrets.vault"]);
}

/// Makes the stored metadata of the first entry unreadable, and adds `B` = `two` after it.
fn spoil_first_entry(dir: &TempDir) {
    let (vault, _) = vault_in(dir, &[PASS]);
    vault.put(&entry("B"), &secret("two")).unwrap();
    edit_file(dir, |v| {
        v["entries"][0]["metadata"] = serde_json::json!("{}")
    });
}

#[test]
fn list_leaves_out_and_status_names_an_entry_when_its_metadata_is_malformed() {
    // Arrange
    let dir = TempDir::new().unwrap();
    made_in(&dir);
    spoil_first_entry(&dir);
    let (vault, _) = vault_in(&dir, &[]);
    // Act
    let listed = vault.list().unwrap();
    let status = vault.status().unwrap();
    // Assert
    assert_eq!(listed, vec![entry("B")]);
    assert_eq!(status.entries, 1);
    assert_eq!(
        status.detail,
        "cannot read A; remove each with droidless secrets rm <name>"
    );
}

#[test]
fn remove_removes_an_entry_when_its_metadata_is_malformed() {
    // Arrange
    let dir = TempDir::new().unwrap();
    made_in(&dir);
    spoil_first_entry(&dir);
    let (vault, asker) = vault_in(&dir, &[]);
    // Act
    let removed = vault.remove(&entry("A").name).unwrap();
    // Assert
    assert!(removed);
    assert!(asker.asked().is_empty());
    assert_eq!(vault.status().unwrap().detail, "");
    assert_eq!(vault.list().unwrap(), vec![entry("B")]);
}

#[test]
fn list_ignores_a_file_of_another_program_when_one_is_in_the_vault_directory() {
    // Arrange
    let dir = TempDir::new().unwrap();
    made_in(&dir);
    fs::write_new_private(&location(&dir).dir.join("other.txt"), b"NOT_OURS=1\n").unwrap();
    let (vault, _) = vault_in(&dir, &[]);
    // Act
    let listed = vault.list().unwrap();
    // Assert
    assert_eq!(listed, vec![entry("A")]);
    assert_eq!(vault.status().unwrap().entries, 1);
}

#[test]
fn get_put_and_remove_are_a_config_error_naming_init_when_there_is_no_store() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let (vault, asker) = vault_in(&dir, &[PASS]);
    let name = entry("A").name;
    // Act
    let errors = [
        vault.get(&name).unwrap_err(),
        vault.put(&entry("A"), &secret("one")).unwrap_err(),
        vault.remove(&name).unwrap_err(),
        vault.data_key().unwrap_err(),
    ];
    // Assert
    for error in errors {
        assert_eq!(
            error.to_string(),
            "[config] there is no secret store yet — run droidless secrets init"
        );
    }
    assert!(asker.asked().is_empty());
    assert!(!fs::exists(&location(&dir).dir));
}

#[test]
fn status_says_not_created_and_lists_nothing_when_there_is_no_store() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let (vault, _) = vault_in(&dir, &[]);
    // Act
    let status = vault.status().unwrap();
    // Assert
    assert!(status.available);
    assert_eq!(status.entries, 0);
    assert_eq!(status.detail, "not created");
    assert_eq!(status.locked, Some(true));
    assert!(vault.list().unwrap().is_empty());
    assert!(!vault.has_entries().unwrap());
    assert_eq!(vault.id().unwrap(), None);
}

#[test]
fn has_entries_and_id_ask_nothing_when_the_store_holds_an_entry() {
    // Arrange
    let dir = TempDir::new().unwrap();
    made_in(&dir);
    let (vault, asker) = vault_in(&dir, &[]);
    // Act
    let has = vault.has_entries().unwrap();
    let id = vault.id().unwrap().unwrap();
    // Assert
    assert!(has);
    assert_eq!(id.len(), 32);
    assert!(asker.asked().is_empty());
}

#[cfg(unix)]
#[test]
fn get_is_a_config_error_and_repairs_nothing_when_the_store_is_open_to_others() {
    // Arrange
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new().unwrap();
    made_in(&dir);
    let file = location(&dir).file();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
    let (vault, asker) = vault_in(&dir, &[PASS]);
    // Act
    let listed = vault.list().unwrap_err();
    let got = vault.get(&entry("A").name).unwrap_err();
    let status = vault.status().unwrap_err();
    // Assert
    for error in [listed, got, status] {
        assert_eq!(error.stage(), Stage::Config);
        assert!(
            error
                .to_string()
                .contains("can be read or written by others")
        );
    }
    assert_eq!(mode_of(&file), 0o640);
    assert!(asker.asked().is_empty());
}

#[cfg(unix)]
#[test]
fn check_is_a_config_error_when_the_directory_or_file_is_a_symlink() {
    // Arrange
    use std::os::unix::fs::symlink;
    let real = TempDir::new().unwrap();
    made_in(&real);
    let linked_dir = TempDir::new().unwrap();
    std::fs::create_dir(linked_dir.path().join("data")).unwrap();
    symlink(&location(&real).dir, &location(&linked_dir).dir).unwrap();
    let linked_file = TempDir::new().unwrap();
    let at = location(&linked_file);
    fs::create_private_dir(&at.dir).unwrap();
    symlink(location(&real).file(), at.file()).unwrap();
    let user = current_user(real.path());
    // Act
    let errors = [
        location(&linked_dir).check(user).unwrap_err(),
        at.check(user).unwrap_err(),
    ];
    // Assert
    for error in errors {
        assert_eq!(error.stage(), Stage::Config);
        assert!(error.to_string().contains("is a symlink"));
    }
}

#[test]
fn get_asks_no_more_when_the_passphrase_was_wrong() {
    // Arrange
    let dir = TempDir::new().unwrap();
    made_in(&dir);
    let (vault, asker) = vault_in(&dir, &["wrong passphrase", PASS]);
    let first = vault.get(&entry("A").name).unwrap_err();
    // Act
    let second = vault.get(&entry("A").name).unwrap_err();
    // Assert
    assert_eq!(
        first.to_string(),
        "[config] the passphrase is wrong, or the secret store was altered — try again"
    );
    assert_eq!(second.stage(), Stage::Config);
    assert_eq!(asker.asked().len(), 1);
}

#[test]
fn check_passphrase_asks_when_the_key_is_already_held() {
    // Arrange
    let dir = TempDir::new().unwrap();
    made_in(&dir);
    let (vault, asker) = vault_in(&dir, &[PASS, PASS]);
    vault.data_key().unwrap();
    // Act
    vault.check_passphrase().unwrap();
    // Assert
    assert_eq!(asker.asked().len(), 2);
    assert!(vault.asked());
}
