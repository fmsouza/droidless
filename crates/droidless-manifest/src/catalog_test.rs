use std::path::Path;

use serde_json::json;

use super::*;
use crate::{Finding, Parts, Severity, load, validate};

const SUBSCRIPTION: &str = r#"regionsVersion: "2022/02"
listings:
  - languageCode: en-US
    title: Pro
    benefits: [No ads]
basePlans:
  - basePlanId: monthly
    state: ACTIVE
    autoRenewingBasePlanType:
      billingPeriodDuration: P1M
    regionalConfigs:
      - regionCode: US
        newSubscriberAvailability: true
        price: 4.99 USD
    offers:
      - offerId: trial
        state: ACTIVE
        phases:
          - duration: P7D
            recurrenceCount: 1
            regionalConfigs:
              - regionCode: US
                free: {}
"#;

fn put(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn load_dir(root: &Path) -> crate::PlayDir {
    load(root).unwrap().unwrap()
}

fn findings(root: &Path) -> Vec<Finding> {
    validate(&load_dir(root), None, &Parts::all())
}

fn messages(found: &[Finding]) -> Vec<String> {
    found
        .iter()
        .map(|finding| format!("{}: {}", finding.path, finding.message))
        .collect()
}

#[test]
fn load_reads_offers_by_base_plan_when_a_subscription_nests_them() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "subscriptions/pro.yml", SUBSCRIPTION);
    // Act
    let play = load_dir(dir.path());
    // Assert
    let file = &play.subscriptions["pro"];
    assert_eq!(file.id, "pro");
    assert_eq!(file.regions_version.as_deref(), Some("2022/02"));
    assert_eq!(file.offers["monthly"].len(), 1);
    assert_eq!(file.offers["monthly"][0]["offerId"], "trial");
    assert!(file.body["basePlans"][0].get("offers").is_none());
    assert!(file.body.get("regionsVersion").is_none());
    assert!(
        file.path
            .ends_with(Path::new("subscriptions").join("pro.yml"))
    );
}

#[test]
fn load_gives_a_base_plan_without_offers_an_empty_list_when_it_has_none() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "subscriptions/pro.yml",
        "regionsVersion: \"1\"\nbasePlans:\n  - basePlanId: yearly\n",
    );
    // Act
    let play = load_dir(dir.path());
    // Assert
    assert_eq!(
        play.subscriptions["pro"].offers["yearly"],
        Vec::<serde_json::Value>::new()
    );
}

#[test]
fn catalog_file_reads_an_unquoted_regions_version_as_text_when_loaded() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "products/coins.yml",
        "regionsVersion: 2022/02\n",
    );
    // Act
    let play = load_dir(dir.path());
    // Assert
    assert_eq!(
        play.products["coins"].regions_version.as_deref(),
        Some("2022/02")
    );
}

#[test]
fn catalog_file_keeps_region_no_as_text_when_loaded() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "products/coins.yml",
        "regionsVersion: \"1\"\nregionalConfigs: [{regionCode: NO}, {regionCode: yes}]\n",
    );
    // Act
    let play = load_dir(dir.path());
    // Assert
    let body = &play.products["coins"].body;
    assert_eq!(body["regionalConfigs"][0]["regionCode"], json!("NO"));
    assert_eq!(body["regionalConfigs"][1]["regionCode"], json!("yes"));
}

#[test]
fn validate_finds_a_numeric_regions_version_when_it_is_not_quoted() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "products/coins.yml",
        "regionsVersion: 2022.02\n",
    );
    // Act
    let found = findings(dir.path());
    // Assert
    assert_eq!(
        messages(&found),
        [
            "play/products/coins.yml: regionsVersion is a number — quote it: regionsVersion: \"<version>\""
        ]
    );
    assert_eq!(found[0].severity, Severity::Error);
    assert_eq!(found[0].part, Some(Part::Products));
}

#[test]
fn validate_finds_a_missing_regions_version_when_a_file_has_none() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "subscriptions/pro.yml", "listings: []\n");
    // Act
    let found = findings(dir.path());
    // Assert
    assert_eq!(
        messages(&found),
        [
            "play/subscriptions/pro.yml: has no regionsVersion — add regionsVersion: \"<version>\"; droidless pricing convert 1 USD prints the current one"
        ]
    );
    assert_eq!(found[0].severity, Severity::Error);
}

#[test]
fn validate_finds_a_bad_id_when_the_file_name_has_a_capital() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "subscriptions/Pro.yml",
        "regionsVersion: \"1\"\n",
    );
    put(dir.path(), "products/Coins.yml", "regionsVersion: \"1\"\n");
    // Act
    let found = findings(dir.path());
    // Assert
    let paths: Vec<_> = found.iter().map(|finding| finding.path.as_str()).collect();
    assert_eq!(
        paths,
        ["play/products/Coins.yml", "play/subscriptions/Pro.yml"]
    );
    assert!(
        found
            .iter()
            .all(|finding| finding.severity == Severity::Error)
    );
}

#[test]
fn validate_finds_a_bad_id_when_a_subscription_name_is_too_long() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let long = "a".repeat(41);
    put(
        dir.path(),
        &format!("subscriptions/{long}.yml"),
        "regionsVersion: \"1\"\n",
    );
    put(
        dir.path(),
        &format!("products/{long}.yml"),
        "regionsVersion: \"1\"\n",
    );
    // Act
    let found = findings(dir.path());
    // Assert
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].part, Some(Part::Subscriptions));
}

#[test]
fn validate_finds_a_bad_id_when_a_base_plan_or_offer_id_has_a_capital() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "subscriptions/pro.yml",
        "regionsVersion: \"1\"\nbasePlans:\n  - basePlanId: Monthly\n    offers:\n      - offerId: a_b\n",
    );
    // Act
    let found = messages(&findings(dir.path()));
    // Assert
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found
            .iter()
            .any(|m| m.contains("basePlans[Monthly].basePlanId"))
    );
    assert!(
        found
            .iter()
            .any(|m| m.contains("basePlans[Monthly].offers[a_b].offerId"))
    );
}

#[test]
fn validate_finds_a_duplicate_when_a_base_plan_id_appears_twice() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "subscriptions/pro.yml",
        "regionsVersion: \"1\"\nlistings:\n  - languageCode: en-US\n  - languageCode: en-US\nbasePlans:\n  - basePlanId: monthly\n  - basePlanId: monthly\n",
    );
    // Act
    let found = messages(&findings(dir.path()));
    // Assert
    assert_eq!(
        found,
        [
            "play/subscriptions/pro.yml: basePlans holds monthly twice",
            "play/subscriptions/pro.yml: listings holds en-US twice",
        ]
    );
}

#[test]
fn validate_finds_a_duplicate_when_a_region_or_offer_or_purchase_option_repeats() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "subscriptions/pro.yml",
        "regionsVersion: \"1\"\nbasePlans:\n  - basePlanId: m\n    regionalConfigs: [{regionCode: US}, {regionCode: US}]\n    offers:\n      - offerId: t\n      - offerId: t\n",
    );
    put(
        dir.path(),
        "products/coins.yml",
        "regionsVersion: \"1\"\npurchaseOptions:\n  - purchaseOptionId: a\n  - purchaseOptionId: a\n",
    );
    // Act
    let found = messages(&findings(dir.path()));
    // Assert
    assert_eq!(
        found,
        [
            "play/products/coins.yml: purchaseOptions holds a twice",
            "play/subscriptions/pro.yml: basePlans[m].offers holds t twice",
            "play/subscriptions/pro.yml: basePlans[m].regionalConfigs holds US twice",
        ]
    );
}

#[test]
fn validate_finds_nothing_when_a_catalog_file_is_well_formed() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "subscriptions/pro.yml", SUBSCRIPTION);
    put(
        dir.path(),
        "products/coins.yml",
        "regionsVersion: 2022/02\n",
    );
    // Act
    let found = findings(dir.path());
    // Assert
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn validate_warns_when_a_catalog_file_ends_in_yaml() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "products/coins.yaml", "regionsVersion: \"1\"\n");
    put(dir.path(), "subscriptions/pro.yml", SUBSCRIPTION);
    // Act
    let found = findings(dir.path());
    // Assert
    assert_eq!(
        messages(&found),
        ["play/products/coins.yaml: is not read: droidless reads .yml files — rename it"]
    );
    assert_eq!(found[0].severity, Severity::Warning);
    assert!(load_dir(dir.path()).products.is_empty());
}

#[test]
fn validate_reports_no_catalog_finding_when_the_part_is_not_asked() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "products/Bad.yml", "listings: []\n");
    put(dir.path(), "products/coins.yaml", "regionsVersion: \"1\"\n");
    let play = load_dir(dir.path());
    let text = Parts::only(&["text".to_string()]).unwrap();
    let products = Parts::only(&["products".to_string()]).unwrap();
    // Act
    let unasked = validate(&play, None, &text);
    let asked = validate(&play, None, &products);
    // Assert
    assert!(unasked.is_empty(), "{unasked:?}");
    assert_eq!(asked.len(), 3);
}

#[test]
fn load_is_exit_10_naming_the_file_when_the_yaml_does_not_parse() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "subscriptions/pro.yml",
        "basePlans: [unclosed\n",
    );
    // Act
    let error = load(dir.path()).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(
        error
            .to_string()
            .starts_with("[config] play/subscriptions/pro.yml"),
        "{error}"
    );
}

#[test]
fn load_is_exit_10_when_the_top_level_is_not_a_mapping() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "products/coins.yml", "- a\n- b\n");
    // Act
    let error = load(dir.path()).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(
        error
            .to_string()
            .starts_with("[config] play/products/coins.yml is not a mapping")
    );
}

#[test]
fn load_is_exit_10_when_a_catalog_file_is_larger_than_one_mebibyte() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let big = format!("regionsVersion: \"1\"\n# {}\n", "a".repeat(1_048_576));
    put(dir.path(), "products/coins.yml", &big);
    // Act
    let error = load(dir.path()).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(
        error
            .to_string()
            .starts_with("[config] play/products/coins.yml is larger than 1 MiB"),
        "{error}"
    );
}

#[test]
fn load_is_exit_10_when_a_catalog_file_is_not_utf8() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("products");
    std::fs::create_dir_all(&path).unwrap();
    std::fs::write(path.join("coins.yml"), [0xff, 0xfe, 0x00]).unwrap();
    // Act
    let error = load(dir.path()).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(
        error
            .to_string()
            .starts_with("[config] play/products/coins.yml is not UTF-8")
    );
}

#[test]
fn to_yaml_then_load_gives_the_same_file_when_round_tripped() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "subscriptions/pro.yml", SUBSCRIPTION);
    put(
        dir.path(),
        "products/coins.yml",
        "regionsVersion: \"1.10\"\nlistings: [{languageCode: en-US, title: \"NO\"}]\nregionalConfigs: [{regionCode: NO}]\n",
    );
    let play = load_dir(dir.path());
    let again = tempfile::tempdir().unwrap();
    let pro = play.subscriptions["pro"].to_yaml().unwrap();
    let coins = play.products["coins"].to_yaml().unwrap();
    put(again.path(), "subscriptions/pro.yml", &pro);
    put(again.path(), "products/coins.yml", &coins);
    // Act
    let back = load_dir(again.path());
    // Assert
    assert!(pro.starts_with("regionsVersion: "), "{pro}");
    for (before, after) in [
        (&play.subscriptions["pro"], &back.subscriptions["pro"]),
        (&play.products["coins"], &back.products["coins"]),
    ] {
        assert_eq!(before.regions_version, after.regions_version);
        assert_eq!(before.body, after.body);
        assert_eq!(before.offers, after.offers);
    }
    assert_eq!(
        back.products["coins"].regions_version.as_deref(),
        Some("1.10")
    );
}
