use super::*;
use crate::contract;
use droidless_core::{Env, OsRandom};

fn store(dir: &std::path::Path) -> CredentialManagerStore {
    CredentialManagerStore::new(dir.join("credential-manager.lock"), Arc::new(OsRandom))
}

#[test]
fn adapter_is_credential_manager_when_asked() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let store = store(dir.path());
    // Act
    let adapter = store.adapter();
    // Assert
    assert_eq!(adapter, Adapter::CredentialManager);
}

#[test]
fn refusal_names_the_credential_manager_and_the_fix_when_a_call_fails() {
    // Arrange
    let error = io::Error::other("A specified logon session does not exist.");
    // Act
    let text = refused(&error).to_string();
    // Assert
    assert_eq!(
        text,
        format!(
            "[config] the Credential Manager refused: A specified logon session does not exist. — {FIX}"
        )
    );
}

#[test]
fn write_refusal_says_the_credential_manager_is_full_when_it_has_no_room_left() {
    // Arrange
    // ERROR_NOT_ENOUGH_MEMORY: what CredWriteW answers once the user's credentials fill their room.
    let error = io::Error::from_raw_os_error(8);
    // Act
    let text = write_refused(&error).to_string();
    // Assert
    assert_eq!(
        text,
        format!("[config] the Credential Manager is full ({error}) — {FULL_FIX}")
    );
}

#[test]
fn refusal_does_not_say_full_when_a_read_meets_error_8() {
    // Arrange
    let error = io::Error::from_raw_os_error(8);
    // Act
    let text = refused(&error).to_string();
    // Assert
    assert_eq!(
        text,
        format!("[config] the Credential Manager refused: {error} — {FIX}")
    );
}

#[test]
fn value_max_is_64_kib_when_asked() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let store = store(dir.path());
    // Act
    let max = store.value_max();
    // Assert
    assert_eq!(max, 64 * 1024);
}

#[test]
#[ignore = "touches the real Credential Manager; CI sets DROIDLESS_TEST_SYSTEM_STORE=1 on its Windows runner"]
fn contract_passes_when_run_against_the_system_store() {
    // Arrange
    let env = Env::from_process();
    assert_eq!(env.get("DROIDLESS_TEST_SYSTEM_STORE"), Some("1"));
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (store(dir.path()), store(dir.path()));
    // Act
    contract::run(&a);
    contract::run_concurrent(&a, &b);
    // Assert
    assert!(a.probe().is_ok());
}
