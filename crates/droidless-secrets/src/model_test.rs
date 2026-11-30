use super::*;

#[test]
fn parse_splits_base_and_developer_when_the_name_has_an_at() {
    // Arrange
    let text = "DROIDLESS_SERVICE_ACCOUNT@123";
    // Act
    let name = EntryName::parse(text).unwrap();
    // Assert
    assert_eq!(name.base(), "DROIDLESS_SERVICE_ACCOUNT");
    assert_eq!(name.developer(), Some("123"));
    assert_eq!(name.as_str(), text);
    assert_eq!(
        EntryName::of("A.b".to_uppercase().as_str(), Some("1"))
            .unwrap()
            .as_str(),
        "A.B@1"
    );
    assert_eq!(EntryName::parse("A-1_X").unwrap().developer(), None);
}

#[test]
fn parse_is_a_usage_error_when_the_name_is_not_one() {
    // Arrange
    let long = "A".repeat(129);
    let bad = [
        "",
        "@1",
        "A@",
        "A@x1",
        "A@1@2",
        "-A",
        "A B",
        "A/B",
        "A#1",
        "a",
        "droidless:A",
        &long,
    ];
    // Act
    let errors: Vec<_> = bad
        .iter()
        .map(|text| EntryName::parse(text).unwrap_err())
        .collect();
    // Assert
    for (text, error) in bad.iter().zip(&errors) {
        assert_eq!(error.stage(), Stage::Usage, "{text}");
        assert_eq!(
            error.to_string(),
            format!(
                "[usage] \"{text}\" is not an entry name — use upper-case letters, digits, . _ - and an optional @<developer id>"
            )
        );
    }
}

#[test]
fn parse_accepts_the_longest_name_when_it_has_128_letters_and_a_32_digit_developer() {
    // Arrange
    let text = format!("{}@{}", "A".repeat(128), "9".repeat(32));
    // Act
    let parsed = EntryName::parse(&text);
    // Assert
    assert!(parsed.is_ok());
    assert!(EntryName::parse(&format!("A@{}", "9".repeat(33))).is_err());
}

#[test]
fn describe_is_sorted_compact_json_with_every_field_when_some_are_unset() {
    // Arrange
    let metadata = Metadata {
        kind: Kind::ServiceAccount,
        developer: Some("123".to_string()),
        created: 1_796_040_000,
        expires: None,
        fields: BTreeMap::from([("clientEmail".to_string(), "a@b".to_string())]),
    };
    // Act
    let text = metadata.describe();
    // Assert
    assert_eq!(
        text,
        r#"{"created":1796040000,"developer":"123","expires":null,"fields":{"clientEmail":"a@b"},"kind":"service-account"}"#
    );
    assert_eq!(Metadata::from_description(&text).unwrap(), metadata);
}

#[test]
fn from_description_is_a_config_error_when_a_key_or_kind_is_unknown() {
    // Arrange
    let extra =
        r#"{"created":1,"developer":null,"expires":null,"fields":{},"kind":"generic","x":1}"#;
    let kind = r#"{"created":1,"developer":null,"expires":null,"fields":{},"kind":"wat"}"#;
    // Act
    let errors = [
        Metadata::from_description(extra).unwrap_err(),
        Metadata::from_description(kind).unwrap_err(),
        Metadata::from_description("not json").unwrap_err(),
    ];
    // Assert
    assert!(errors.iter().all(|e| e.stage() == Stage::Config));
}

#[test]
fn kind_for_name_follows_the_documented_names_when_asked() {
    // Arrange
    let cases = [
        ("DROIDLESS_SERVICE_ACCOUNT", Kind::ServiceAccount),
        ("DROIDLESS_UPLOAD_KEYSTORE", Kind::UploadKey),
        ("DROIDLESS_UPLOAD_PASSWORD", Kind::Password),
        ("X_PASSWORD_Y", Kind::Password),
        ("SOMETHING", Kind::Generic),
    ];
    // Act
    let kinds: Vec<_> = cases.iter().map(|(base, _)| Kind::for_name(base)).collect();
    // Assert
    let expected: Vec<_> = cases.iter().map(|(_, kind)| *kind).collect();
    assert_eq!(kinds, expected);
}

#[test]
fn labels_round_trip_when_every_kind_and_adapter_is_listed() {
    // Arrange
    let kinds = [
        Kind::ServiceAccount,
        Kind::UploadKey,
        Kind::GoogleSession,
        Kind::Password,
        Kind::Generic,
    ];
    let adapters = [
        Adapter::Keychain,
        Adapter::CredentialManager,
        Adapter::SecretService,
        Adapter::Vault,
        Adapter::Helper,
    ];
    // Act
    let kinds_back: Vec<_> = kinds.iter().map(|k| Kind::from_label(k.label())).collect();
    let adapters_back: Vec<_> = adapters
        .iter()
        .map(|a| Adapter::from_label(a.label()))
        .collect();
    // Assert
    assert_eq!(kinds_back, kinds.map(Some));
    assert_eq!(adapters_back, adapters.map(Some));
    assert_eq!(
        adapters.map(Adapter::is_system),
        [true, true, true, false, false]
    );
    assert_eq!(Adapter::from_label("nope"), None);
}

#[test]
fn describe_escapes_exactly_when_a_field_has_a_quote_a_newline_and_a_non_ascii_letter() {
    // Arrange
    let metadata = Metadata {
        kind: Kind::Generic,
        developer: None,
        created: 1,
        expires: Some(2),
        fields: BTreeMap::from([("k".to_string(), "say \"hi\"\nthen \u{e9}\u{1}".to_string())]),
    };
    // Act
    let text = metadata.describe();
    // Assert
    assert_eq!(
        text,
        "{\"created\":1,\"developer\":null,\"expires\":2,\"fields\":{\"k\":\"say \\\"hi\\\"\\nthen \u{e9}\\u0001\"},\"kind\":\"generic\"}"
    );
    assert_eq!(Metadata::from_description(&text).unwrap(), metadata);
}
