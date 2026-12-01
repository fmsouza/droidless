use super::*;
use crate::AppFile;

const ALL_NAMES: &str = "text, media, details, data-safety, settings, availability, pricing, declarations or custom-listings";

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| (*name).to_string()).collect()
}

#[test]
fn parts_only_is_a_usage_error_naming_the_part_when_it_is_unknown() {
    // Arrange / Act
    let error = Parts::only(&names(&["text", "colours"])).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 64);
    assert_eq!(
        error.to_string(),
        format!("[usage] colours is not a part — use {ALL_NAMES}")
    );
}

#[test]
fn parts_only_says_it_is_not_managed_yet_when_products_is_named() {
    // Arrange / Act
    let products = Parts::only(&names(&["products"])).unwrap_err();
    let subscriptions = Parts::only(&names(&["subscriptions"])).unwrap_err();
    // Assert
    assert_eq!(products.exit_code(), 64);
    assert_eq!(
        products.to_string(),
        format!("[usage] products is not managed yet — use {ALL_NAMES}")
    );
    assert_eq!(
        subscriptions.to_string(),
        format!("[usage] subscriptions is not managed yet — use {ALL_NAMES}")
    );
    assert_eq!(products.to_string().matches(" — ").count(), 1);
}

#[test]
fn parts_only_is_all_when_no_name_is_given() {
    // Arrange / Act
    let parts = Parts::only(&[]).unwrap();
    // Assert
    assert_eq!(parts, Parts::all());
    assert!(Part::ALL.iter().all(|part| parts.has(*part)));
    assert!(parts.edit());
}

#[test]
fn parts_only_keeps_the_asked_parts_when_names_are_given() {
    // Arrange / Act
    let parts = Parts::only(&names(&["data-safety", "pricing"])).unwrap();
    // Assert
    assert!(parts.has(Part::DataSafety));
    assert!(!parts.has(Part::Text));
    assert!(!parts.edit());
    assert_eq!(parts.web(None), vec![WebPart::Pricing]);
}

#[test]
fn parts_web_lists_what_app_yml_holds_when_no_part_is_asked() {
    // Arrange
    let app = AppFile {
        category: Some("TOOLS".into()),
        declarations: Some(std::collections::BTreeMap::new()),
        ..AppFile::default()
    };
    // Act
    let held = Parts::all().web(Some(&app));
    let none = Parts::all().web(None);
    // Assert
    assert_eq!(held, vec![WebPart::Settings, WebPart::Declarations]);
    assert!(none.is_empty());
}

#[test]
fn part_names_are_the_command_lines_when_listed_in_order() {
    // Arrange / Act
    let api: Vec<_> = Part::ALL.iter().map(|part| part.as_str()).collect();
    let web: Vec<_> = WebPart::ALL.iter().map(|part| part.as_str()).collect();
    // Assert
    assert_eq!(api, ["text", "media", "details", "data-safety"]);
    assert_eq!(
        web,
        [
            "settings",
            "availability",
            "pricing",
            "declarations",
            "custom-listings"
        ]
    );
    assert_eq!(
        WebPart::Pricing.console(),
        "Play Console › Monetize with Play › App pricing"
    );
}
