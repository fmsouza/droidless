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
