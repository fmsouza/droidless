use super::*;
use crate::Severity;

fn app(tags: &[&str]) -> AppFile {
    AppFile {
        tags: Some(tags.iter().map(|tag| (*tag).to_owned()).collect()),
        ..AppFile::default()
    }
}

fn known() -> Vec<String> {
    [
        "agenda",
        "local-guide",
        "maps-and-navigation",
        "travel-guide",
        "weather",
        "weather-radar",
        "news",
    ]
    .iter()
    .map(|tag| (*tag).to_owned())
    .collect()
}

#[test]
fn tag_slug_spells_ampersand_as_and_when_the_name_has_one() {
    // Arrange
    let name = "Maps & Navigation";
    // Act
    let slug = tag_slug(name);
    // Assert
    assert_eq!(slug, "maps-and-navigation");
}

#[test]
fn tag_slug_joins_runs_of_other_characters_with_one_dash_when_trimmed() {
    // Arrange
    let name = "  Travel guide / Local (city)! ";
    // Act
    let slug = tag_slug(name);
    // Assert
    assert_eq!(slug, "travel-guide-local-city");
}

#[test]
fn validate_names_three_nearest_when_a_tag_is_unknown() {
    // Arrange
    let app = app(&["travel-guide", "weathr"]);
    // Act
    let found = validate_tags(&app, Some(&known()));
    // Assert
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].severity, Severity::Error);
    assert_eq!(found[0].path, "play/app.yml");
    assert_eq!(
        found[0].message,
        "tags: weathr is not a Play Console tag; the nearest are weather, news and agenda"
    );
}

#[test]
fn validate_finds_nothing_when_every_tag_is_known() {
    // Arrange
    let app = app(&["maps-and-navigation", "weather"]);
    // Act
    let found = validate_tags(&app, Some(&known()));
    // Assert
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn validate_warns_once_when_no_tag_list_was_read() {
    // Arrange
    let app = app(&["weather", "unknown"]);
    // Act
    let found = validate_tags(&app, None);
    // Assert
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].severity, Severity::Warning);
    assert_eq!(found[0].message, "tags not checked: no tag list read yet");
}

#[test]
fn validate_finds_nothing_when_app_yml_lists_no_tags() {
    // Arrange
    let app = AppFile::default();
    // Act
    let found = validate_tags(&app, None);
    // Assert
    assert!(found.is_empty(), "{found:?}");
}
