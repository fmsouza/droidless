use super::*;
use crate::AppFile;

const ALL_NAMES: &str = "text, media, details, data-safety, products, subscriptions, settings, availability, pricing, declarations or custom-listings";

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
fn parts_only_accepts_products_and_subscriptions_when_named() {
    // Arrange / Act
    let products = Parts::only(&names(&["products"])).unwrap();
    let both = Parts::only(&names(&["subscriptions", "products"])).unwrap();
    // Assert
    assert!(products.has(Part::Products));
    assert!(!products.has(Part::Subscriptions));
    assert!(!products.edit());
    assert!(both.has(Part::Subscriptions) && both.has(Part::Products));
}

#[test]
fn parts_reads_a_catalog_part_when_its_directory_exists() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let bare_root = dir.path().join("bare");
    let held_root = dir.path().join("held");
    std::fs::create_dir_all(&bare_root).unwrap();
    std::fs::create_dir_all(held_root.join("products")).unwrap();
    let bare = crate::load_for(&bare_root, &Parts::all()).unwrap().unwrap();
    let held = crate::load_for(&held_root, &Parts::all()).unwrap().unwrap();
    let named = Parts::only(&names(&["subscriptions"])).unwrap();
    let other = Parts::only(&names(&["text"])).unwrap();
    // Act / Assert
    assert!(!Parts::all().reads(Part::Products, &bare));
    assert!(Parts::all().reads(Part::Products, &held));
    assert!(!Parts::all().reads(Part::Subscriptions, &held));
    assert!(named.reads(Part::Subscriptions, &bare));
    assert!(!named.reads(Part::Products, &held));
    assert!(!other.reads(Part::Products, &held));
    assert!(other.reads(Part::Text, &bare));
}

#[test]
fn parts_reads_no_catalog_part_when_its_files_were_not_loaded() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("products")).unwrap();
    std::fs::write(dir.path().join("products").join("coins.yml"), "x: 1\n").unwrap();
    let products = Parts::only(&names(&["products"])).unwrap();
    let text = Parts::only(&names(&["text"])).unwrap();
    let unloaded = crate::load(dir.path()).unwrap().unwrap();
    let text_only = crate::load_for(dir.path(), &text).unwrap().unwrap();
    // Act / Assert
    assert!(!Parts::all().reads(Part::Products, &unloaded));
    assert!(!products.reads(Part::Products, &unloaded));
    assert!(!Parts::all().reads(Part::Products, &text_only));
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
        declarations: Some(crate::Declarations::default()),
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
    assert_eq!(
        api,
        [
            "text",
            "media",
            "details",
            "data-safety",
            "products",
            "subscriptions"
        ]
    );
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

#[test]
fn part_is_catalog_when_it_is_products_or_subscriptions() {
    // Arrange / Act
    let catalog: Vec<_> = Part::ALL
        .into_iter()
        .filter(|part| part.is_catalog())
        .collect();
    // Assert
    assert_eq!(catalog, [Part::Products, Part::Subscriptions]);
}

#[test]
fn parts_web_with_adds_the_session_parts_when_no_part_is_named() {
    // Arrange
    let parts = Parts::only(&[]).unwrap();
    let app = AppFile {
        category: Some("GAME".to_owned()),
        ..AppFile::default()
    };
    // Act
    let web = parts.web_with(Some(&app), &[WebPart::Declarations, WebPart::Settings]);
    // Assert
    assert_eq!(web, [WebPart::Settings, WebPart::Declarations]);
}

#[test]
fn parts_web_with_keeps_the_named_parts_when_only_names_some() {
    // Arrange
    let parts = Parts::only(&names(&["text"])).unwrap();
    // Act
    let web = parts.web_with(None, &[WebPart::Declarations]);
    // Assert
    assert!(web.is_empty());
}
