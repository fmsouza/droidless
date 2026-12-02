use droidless_manifest::{Finding, Part, Parts};

use super::*;
use crate::fixture_test::{catalog_tree, pro_file};

const PRO: &str = "subscriptions/pro.yml";

fn findings_of(text: &str) -> Vec<Finding> {
    let (_dir, local) = catalog_tree(&[(PRO, text)]);
    catalog_findings(&local, &Parts::all())
}

#[test]
fn catalog_findings_names_file_and_path_when_a_key_is_unknown() {
    // Arrange
    let text = pro_file("ACTIVE", "4.99 USD").replace("regionalConfigs:\n      - regionCode: US\n        newSubscriberAvailability: true\n        price", "regionalConfig:\n      - regionCode: US\n        newSubscriberAvailability: true\n        price");
    // Act
    let findings = findings_of(&text);
    // Assert
    let shown: Vec<(&str, &str)> = findings
        .iter()
        .map(|finding| (finding.path.as_str(), finding.message.as_str()))
        .collect();
    assert_eq!(
        shown,
        [(
            "play/subscriptions/pro.yml",
            "basePlans[].regionalConfig is not a field of BasePlan"
        )]
    );
    assert_eq!(findings[0].part, Some(Part::Subscriptions));
}

#[test]
fn catalog_findings_names_the_misfit_without_the_value_when_a_boolean_field_holds_text() {
    // Arrange
    let text = pro_file("ACTIVE", "4.99 USD").replacen(
        "newSubscriberAvailability: true\n        price",
        "newSubscriberAvailability: \"yes\"\n        price",
        1,
    );
    // Act
    let findings = findings_of(&text);
    // Assert
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].path, "play/subscriptions/pro.yml");
    let message = &findings[0].message;
    assert!(
        message.starts_with(
            "basePlans[monthly].regionalConfigs[US].newSubscriberAvailability does not fit Subscription:"
        ),
        "{message}"
    );
    assert!(message.contains("boolean"), "{message}");
    assert!(!message.contains("yes"), "{message}");
}

#[test]
fn catalog_findings_names_a_state_droidless_does_not_know_when_a_base_plan_has_one() {
    // Arrange
    let text = pro_file("ON_HOLD", "4.99 USD");
    // Act
    let findings = findings_of(&text);
    // Assert
    let messages: Vec<&str> = findings
        .iter()
        .map(|finding| finding.message.as_str())
        .collect();
    assert_eq!(
        messages,
        ["basePlans[monthly].state \"ON_HOLD\" is not a state — write ACTIVE or INACTIVE"]
    );
}

#[test]
fn catalog_findings_finds_nothing_when_the_file_fits() {
    // Arrange
    let text = pro_file("ACTIVE", "4.99 USD");
    // Act
    let findings = findings_of(&text);
    // Assert
    assert!(findings.is_empty(), "{findings:?}");
    assert!(text.contains("regionsVersion"));
}

#[test]
fn catalog_findings_refuses_identity_and_output_keys_when_a_subscription_file_holds_them() {
    // Arrange
    let text = pro_file("ACTIVE", "4.99 USD")
        .replacen(
            "listings:\n",
            "packageName: com.other\nproductId: pro2\narchived: false\nlistings:\n",
            1,
        )
        .replacen(
            "      - offerId: trial\n",
            "      - offerId: trial\n        basePlanId: yearly\n        productId: pro2\n",
            1,
        );
    // Act
    let findings = findings_of(&text);
    // Assert
    let messages: Vec<&str> = findings
        .iter()
        .map(|finding| finding.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "packageName is set by the app — remove it",
            "productId is set by the file name — remove it",
            "archived is set by Google — remove it",
            "basePlans[monthly].offers[trial].productId is set by the file name — remove it",
            "basePlans[monthly].offers[trial].basePlanId is set by its base plan — remove it",
        ]
    );
}

#[test]
fn catalog_findings_refuses_the_product_id_when_a_product_file_holds_it() {
    // Arrange
    let (_dir, local) = catalog_tree(&[(
        "products/coins.yml",
        "regionsVersion: \"2022/02\"\nproductId: coins\nlistings:\n  - languageCode: en-US\n    title: Coins\n",
    )]);
    // Act
    let findings = catalog_findings(&local, &Parts::all());
    // Assert
    let messages: Vec<&str> = findings
        .iter()
        .map(|finding| finding.message.as_str())
        .collect();
    assert_eq!(messages, ["productId is set by the file name — remove it"]);
}
