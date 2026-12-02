use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use droidless_core::{Dirs, OsRandom};
use tempfile::TempDir;

use super::*;

fn answers(_: Adapter) -> Probe {
    Probe::Answers
}

fn absent(_: Adapter) -> Probe {
    Probe::Absent("no session bus".to_owned())
}

fn state_file() -> PathBuf {
    PathBuf::from("/state/secrets-backend.json")
}

fn dirs(state: &Path) -> Dirs {
    Dirs {
        config: state.join("config"),
        data: state.join("data"),
        state: state.join("state"),
        cache: state.join("cache"),
        runtime: None,
    }
}

#[test]
fn choose_is_a_config_error_naming_migrate_when_the_remembered_store_is_gone() {
    // Arrange
    let remembered = Some(Adapter::SecretService);
    // Act
    let error = choose(
        Backend::Auto,
        Os::Linux,
        remembered,
        false,
        &state_file(),
        &absent,
    )
    .unwrap_err();
    // Assert
    let text = error.to_string();
    assert_eq!(error.exit_code(), 10);
    assert!(text.starts_with("[config] the secret-service store, which holds your secrets, "));
    assert!(text.contains("does not answer (no session bus)"));
    assert!(text.contains("droidless secrets migrate --to vault"));
}

#[test]
fn choose_keeps_a_vault_that_has_entries_when_nothing_is_remembered() {
    // Arrange
    let calls = Cell::new(0);
    let probe = |_: Adapter| {
        calls.set(calls.get() + 1);
        Probe::Answers
    };
    // Act
    let choice = choose(Backend::Auto, Os::Linux, None, true, &state_file(), &probe).unwrap();
    // Assert
    assert_eq!(choice.adapter, Adapter::Vault);
    assert_eq!(choice.reason, "it holds your entries");
    assert!(!choice.remembered);
    assert_eq!(calls.get(), 0);
}

#[test]
fn choose_takes_the_system_store_when_it_answers_and_nothing_exists() {
    // Arrange
    let systems = [
        (Os::Macos, Adapter::Keychain),
        (Os::Windows, Adapter::CredentialManager),
        (Os::Linux, Adapter::SecretService),
    ];
    // Act
    let choices: Vec<_> = systems
        .iter()
        .map(|&(os, _)| choose(Backend::Auto, os, None, false, &state_file(), &answers).unwrap())
        .collect();
    // Assert
    for (choice, (_, want)) in choices.iter().zip(systems) {
        assert_eq!(choice.adapter, want);
        assert_eq!(choice.reason, "the system's store answers");
        assert!(!choice.remembered);
    }
}

#[test]
fn choose_takes_the_vault_when_the_system_store_is_absent_and_nothing_exists() {
    // Arrange
    let os = Os::Linux;
    // Act
    let choice = choose(Backend::Auto, os, None, false, &state_file(), &absent).unwrap();
    // Assert
    assert_eq!(choice.adapter, Adapter::Vault);
    assert_eq!(choice.reason, "no session bus; using the encrypted file");
}

#[test]
fn choose_keeps_the_remembered_vault_when_the_system_store_answers() {
    // Arrange
    let calls = Cell::new(0);
    let probe = |_: Adapter| {
        calls.set(calls.get() + 1);
        Probe::Answers
    };
    // Act
    let choice = choose(
        Backend::Auto,
        Os::Macos,
        Some(Adapter::Vault),
        false,
        &state_file(),
        &probe,
    )
    .unwrap();
    // Assert
    assert_eq!(choice.adapter, Adapter::Vault);
    assert!(choice.remembered);
    assert_eq!(choice.reason, "it holds your entries");
    assert_eq!(calls.get(), 0);
}

#[test]
fn choose_keeps_the_remembered_system_store_when_it_answers() {
    // Arrange
    let remembered = Some(Adapter::Keychain);
    // Act
    let choice = choose(
        Backend::Auto,
        Os::Macos,
        remembered,
        false,
        &state_file(),
        &answers,
    )
    .unwrap();
    // Assert
    assert_eq!(choice.adapter, Adapter::Keychain);
    assert!(choice.remembered);
}

#[test]
fn choose_takes_the_named_adapter_without_probing_when_the_config_names_one() {
    // Arrange
    let calls = Cell::new(0);
    let probe = |_: Adapter| {
        calls.set(calls.get() + 1);
        Probe::Absent("never asked".to_owned())
    };
    let named = [
        (Backend::Vault, Adapter::Vault),
        (Backend::Helper, Adapter::Helper),
        (Backend::SecretService, Adapter::SecretService),
    ];
    // Act
    let choices: Vec<_> = named
        .iter()
        .map(|&(backend, _)| {
            choose(
                backend,
                Os::Linux,
                Some(Adapter::Vault),
                true,
                &state_file(),
                &probe,
            )
            .unwrap()
        })
        .collect();
    // Assert
    for (choice, (_, want)) in choices.iter().zip(named) {
        assert_eq!(choice.adapter, want);
        assert_eq!(choice.reason, "secrets.backend in config.yml");
        assert!(!choice.remembered);
    }
    assert_eq!(calls.get(), 0);
}

#[test]
fn choose_is_a_config_error_when_the_named_store_is_another_systems() {
    // Arrange
    let cases = [
        (
            Backend::Keychain,
            Os::Linux,
            "the keychain store exists only on macOS",
        ),
        (
            Backend::CredentialManager,
            Os::Macos,
            "the credential-manager store exists only on Windows",
        ),
        (
            Backend::SecretService,
            Os::Windows,
            "the secret-service store exists only on Linux",
        ),
    ];
    // Act
    let errors: Vec<_> = cases
        .iter()
        .map(|&(backend, os, _)| {
            choose(backend, os, None, false, &state_file(), &answers).unwrap_err()
        })
        .collect();
    // Assert
    for (error, (_, _, want)) in errors.iter().zip(cases) {
        assert_eq!(error.exit_code(), 10);
        assert!(
            error
                .to_string()
                .starts_with(&format!("[config] {want} — "))
        );
    }
}

#[test]
fn remember_round_trips_when_written_then_read() {
    // Arrange
    let temp = TempDir::new().unwrap();
    let dirs = dirs(temp.path());
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_796_040_000);
    // Act
    remember(&dirs, Adapter::Keychain, now, &OsRandom).unwrap();
    // Assert
    let path = dirs.state.join("secrets-backend.json");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        r#"{"adapter":"keychain","since":1796040000}"#
    );
    assert_eq!(remembered(&dirs).unwrap(), Some(Adapter::Keychain));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        let dir = std::fs::metadata(&dirs.state).unwrap().permissions().mode() & 0o777;
        assert_eq!((file, dir), (0o600, 0o700));
    }
}

#[test]
fn remembered_is_none_when_there_is_no_state_file() {
    // Arrange
    let temp = TempDir::new().unwrap();
    let dirs = dirs(temp.path());
    // Act
    let adapter = remembered(&dirs).unwrap();
    // Assert
    assert_eq!(adapter, None);
}

#[test]
fn remembered_is_a_config_error_when_the_file_is_not_ours() {
    // Arrange
    let temp = TempDir::new().unwrap();
    let dirs = dirs(temp.path());
    std::fs::create_dir_all(&dirs.state).unwrap();
    let path = dirs.state.join("secrets-backend.json");
    let contents = [
        "hunter2",
        r#"{"adapter":"floppy","since":1}"#,
        r#"{"adapter":"vault"}"#,
        r#"{"adapter":"vault","since":1,"extra":true}"#,
    ];
    // Act
    let errors: Vec<_> = contents
        .iter()
        .map(|text| {
            std::fs::write(&path, text).unwrap();
            remembered(&dirs).unwrap_err()
        })
        .collect();
    // Assert
    for error in errors {
        assert_eq!(error.exit_code(), 10);
        assert_eq!(
            error.to_string(),
            format!(
                "[config] {} is not a droidless state file — delete it",
                path.display()
            )
        );
    }
}

#[test]
fn choose_is_a_config_error_naming_the_file_when_the_remembered_store_is_foreign() {
    // Arrange
    let calls = Cell::new(0);
    let probe = |_: Adapter| {
        calls.set(calls.get() + 1);
        Probe::Answers
    };
    let path = state_file();
    // Act
    let error = choose(
        Backend::Auto,
        Os::Linux,
        Some(Adapter::Keychain),
        true,
        &path,
        &probe,
    )
    .unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(
        error.to_string(),
        "[config] /state/secrets-backend.json remembers the keychain store, which exists only on macOS; the file was copied from another system — delete /state/secrets-backend.json, or set secrets.backend in config.yml to vault"
    );
    assert!(!error.to_string().contains("migrate"));
    assert_eq!(calls.get(), 0);
}

#[test]
fn choose_offers_auto_or_vault_when_the_named_store_is_another_systems() {
    // Arrange
    let backend = Backend::Keychain;
    // Act
    let error = choose(backend, Os::Windows, None, false, &state_file(), &answers).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[config] the keychain store exists only on macOS — set secrets.backend in config.yml to auto or vault"
    );
}

#[test]
fn choose_keeps_the_remembered_system_store_when_the_vault_also_has_entries() {
    // Arrange
    let remembered = Some(Adapter::SecretService);
    // Act
    let choice = choose(
        Backend::Auto,
        Os::Linux,
        remembered,
        true,
        &state_file(),
        &answers,
    )
    .unwrap();
    // Assert
    assert_eq!(choice.adapter, Adapter::SecretService);
    assert!(choice.remembered);
}

#[test]
fn choose_keeps_the_remembered_helper_without_probing_when_nothing_is_named() {
    // Arrange
    let calls = Cell::new(0);
    let probe = |_: Adapter| {
        calls.set(calls.get() + 1);
        Probe::Absent("never asked".to_owned())
    };
    // Act
    let choice = choose(
        Backend::Auto,
        Os::Windows,
        Some(Adapter::Helper),
        false,
        &state_file(),
        &probe,
    )
    .unwrap();
    // Assert
    assert_eq!(choice.adapter, Adapter::Helper);
    assert!(choice.remembered);
    assert_eq!(calls.get(), 0);
}

#[test]
fn choose_probes_only_the_systems_own_store_when_nothing_exists() {
    // Arrange
    let asked = std::cell::RefCell::new(Vec::new());
    let probe = |adapter: Adapter| {
        asked.borrow_mut().push(adapter);
        Probe::Answers
    };
    // Act
    choose(
        Backend::Auto,
        Os::Windows,
        None,
        false,
        &state_file(),
        &probe,
    )
    .unwrap();
    // Assert
    assert_eq!(*asked.borrow(), vec![Adapter::CredentialManager]);
}

#[test]
fn remembered_is_a_config_error_when_the_file_is_empty_or_not_utf8() {
    // Arrange
    let temp = TempDir::new().unwrap();
    let dirs = dirs(temp.path());
    std::fs::create_dir_all(&dirs.state).unwrap();
    let path = dirs.state.join("secrets-backend.json");
    let contents: [&[u8]; 2] = [b"", &[0xff, 0xfe, 0x7b, 0x80]];
    // Act
    let errors: Vec<_> = contents
        .iter()
        .map(|bytes| {
            std::fs::write(&path, bytes).unwrap();
            remembered(&dirs).unwrap_err()
        })
        .collect();
    // Assert
    for error in errors {
        assert_eq!(error.exit_code(), 10);
        assert!(
            error
                .to_string()
                .ends_with("is not a droidless state file — delete it")
        );
    }
}

#[cfg(unix)]
#[test]
fn remember_keeps_an_existing_state_dir_as_it_was_when_it_is_already_there() {
    // Arrange
    use std::os::unix::fs::PermissionsExt;
    let temp = TempDir::new().unwrap();
    let dirs = dirs(temp.path());
    std::fs::create_dir_all(&dirs.state).unwrap();
    std::fs::set_permissions(&dirs.state, std::fs::Permissions::from_mode(0o755)).unwrap();
    // Act
    remember(&dirs, Adapter::Vault, SystemTime::UNIX_EPOCH, &OsRandom).unwrap();
    // Assert
    let dir = std::fs::metadata(&dirs.state).unwrap().permissions().mode() & 0o777;
    let file = std::fs::metadata(dirs.state.join("secrets-backend.json"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!((dir, file), (0o755, 0o600));
}
