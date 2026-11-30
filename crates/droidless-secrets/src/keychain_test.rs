use super::*;
use crate::Kind;
use crate::contract;
use droidless_core::Env;

fn attrs(service: &str, account: &str, comment: &str) -> HashMap<String, String> {
    HashMap::from([
        ("svce".to_string(), service.to_string()),
        ("acct".to_string(), account.to_string()),
        ("icmt".to_string(), comment.to_string()),
    ])
}

fn comment(created: u64) -> String {
    Metadata {
        kind: Kind::Generic,
        developer: None,
        created,
        expires: None,
        fields: BTreeMap::new(),
    }
    .describe()
}

#[test]
fn adapter_is_keychain_when_asked() {
    // Arrange
    let store = KeychainStore::new();
    // Act
    let adapter = store.adapter();
    // Assert
    assert_eq!(adapter, Adapter::Keychain);
}

#[test]
#[ignore = "touches the real Keychain; CI sets DROIDLESS_TEST_SYSTEM_STORE=1 with a temporary default keychain"]
fn contract_passes_when_run_against_the_system_store() {
    // Arrange
    let env = Env::from_process();
    assert_eq!(env.get("DROIDLESS_TEST_SYSTEM_STORE"), Some("1"));
    let (a, b) = (KeychainStore::new(), KeychainStore::new());
    // Act
    contract::run(&a);
    contract::run_concurrent(&a, &b);
    // Assert
    assert!(a.list().unwrap().is_empty());
}

#[test]
fn entry_is_read_when_the_item_is_droidless_and_its_comment_parses() {
    // Arrange
    let item = attrs("droidless", "A@12", &comment(7));
    // Act
    let entry = entry_from(&item).unwrap().unwrap();
    // Assert
    assert_eq!(entry.name.as_str(), "A@12");
    assert_eq!(entry.metadata.created, 7);
}

#[test]
fn item_is_ignored_when_another_program_owns_its_service() {
    // Arrange
    let item = attrs("other-program", "A", &comment(7));
    // Act
    let entry = entry_from(&item).unwrap();
    // Assert
    assert!(entry.is_none());
}

#[test]
fn item_is_refused_when_its_comment_does_not_parse() {
    // Arrange
    let item = attrs("droidless", "A", "not json");
    // Act
    let error = entry_from(&item).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Config);
}

#[test]
fn item_is_refused_when_its_account_is_not_an_entry_name() {
    // Arrange
    let item = attrs("droidless", "lower case", &comment(7));
    // Act
    let result = entry_from(&item);
    // Assert
    assert!(result.is_err());
}

#[test]
fn scan_keeps_only_droidless_entries_sorted_and_counts_the_unreadable_when_items_are_mixed() {
    // Arrange
    let items = vec![
        attrs("droidless", "B", &comment(1)),
        attrs("other-program", "C", &comment(1)),
        attrs("droidless", "A", &comment(2)),
        attrs("droidless", "D", "garbage"),
        attrs("droidless", "A", &comment(2)),
    ];
    // Act
    let (entries, skipped) = scan_items(&items);
    // Assert
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["A", "B"]);
    assert_eq!(skipped, 1);
}

#[test]
fn refusal_says_access_was_denied_when_the_user_declines_or_authentication_fails() {
    // Arrange
    let codes = [ERR_AUTH_FAILED, ERR_USER_CANCELED];
    // Act
    let errors = codes.map(|code| refusal(code, Some("nope")));
    // Assert
    for error in errors {
        let text = error.to_string();
        assert_eq!(error.stage(), Stage::Config);
        assert!(text.starts_with("[config] the Keychain refused: access was denied"));
        assert!(text.ends_with(FIX));
    }
}

#[test]
fn refusal_carries_the_keychain_message_when_the_status_is_anything_else() {
    // Arrange
    let code = -25308;
    // Act
    let text = refusal(code, Some("User interaction is not allowed.")).to_string();
    // Assert
    assert_eq!(
        text,
        format!("[config] the Keychain refused: User interaction is not allowed. — {FIX}")
    );
}

#[test]
fn refusal_names_the_status_code_when_the_keychain_gives_no_message() {
    // Arrange
    let code = -1;
    // Act
    let text = refusal(code, None).to_string();
    // Assert
    assert!(text.contains("error code -1"));
}

#[test]
fn label_names_the_entry_when_an_item_is_written() {
    // Arrange
    let name = EntryName::parse("KEY@5").unwrap();
    // Act
    let label = label_for(&name);
    // Assert
    assert_eq!(label, "droidless KEY@5");
}
