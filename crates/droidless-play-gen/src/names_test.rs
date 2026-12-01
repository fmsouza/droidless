use super::*;

#[test]
fn snake_and_pascal_convert_googles_names_when_asked() {
    // Arrange
    let names = [
        "deviceTierConfigs",
        "getproductpurchasev2",
        "CAN_SEE_ALL_APPS",
        "batchGet",
        "basePlans",
    ];
    // Act
    let snaked: Vec<String> = names.iter().map(|name| snake(name)).collect();
    let pascaled: Vec<String> = names.iter().map(|name| pascal(name)).collect();
    let digit = pascal("1080p");
    let camel = pascal("inProgress");
    let shouted = pascal("CANCEL_IN_REVIEW");
    // Assert
    assert_eq!(
        snaked,
        [
            "device_tier_configs",
            "getproductpurchasev2",
            "can_see_all_apps",
            "batch_get",
            "base_plans",
        ]
    );
    assert_eq!(
        pascaled,
        [
            "DeviceTierConfigs",
            "Getproductpurchasev2",
            "CanSeeAllApps",
            "BatchGet",
            "BasePlans",
        ]
    );
    assert_eq!(digit, "V1080p");
    assert_eq!(camel, "InProgress");
    assert_eq!(shouted, "CancelInReview");
}

#[test]
fn snake_splits_a_run_of_capitals_as_one_word_when_one_starts_a_name() {
    // Arrange / Act
    let snaked = snake("APIKeyData");
    // Assert
    assert_eq!(snaked, "api_key_data");
}

#[test]
fn ident_makes_a_raw_identifier_when_the_name_is_a_keyword() {
    // Arrange / Act
    let keyword = ident("type");
    let reserved = ident("gen");
    let plain = ident("package_name");
    // Assert
    assert_eq!(keyword, "r#type");
    assert_eq!(reserved, "r#gen");
    assert_eq!(plain, "package_name");
}

#[test]
fn ident_appends_an_underscore_when_the_keyword_cannot_be_raw() {
    // Arrange / Act
    let names: Vec<String> = ["self", "Self", "super", "crate"]
        .iter()
        .map(|name| ident(name))
        .collect();
    // Assert
    assert_eq!(names, ["self_", "Self_", "super_", "crate_"]);
}

#[test]
fn ident_starts_with_a_letter_when_the_name_starts_with_a_digit() {
    // Arrange / Act
    let name = ident("1080p");
    // Assert
    assert_eq!(name, "v1080p");
}
