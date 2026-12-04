use droidless_core::Stage;
use droidless_testkit::SequenceRandom;
use serde_json::{Value, json};

use super::*;
use crate::{ConsoleAction, ScriptedConsole};

const DEV: &str = "1111111111111111111";
const APP: &str = "2222222222222222222";
const READ: &str = "storesettings";

/// The recorded answer, with placeholders: four tags, two of them the app's, and the contact
/// details at `4` as example.com.
fn recorded() -> Value {
    serde_json::from_str(include_str!("../../fixtures/store-settings.json")).unwrap()
}

fn tag(id: &str, name: &str) -> Tag {
    Tag {
        id: id.to_owned(),
        name: name.to_owned(),
    }
}

fn read_list(body: Value) -> droidless_core::Result<TagList> {
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, body);
    Tags.read_list(&mut console, APP)
}

/// A console whose store settings answer the recorded shape, which holds a category (`3.1`), and
/// whose page shows `category` in its read-out.
fn showing(category: &str) -> ScriptedConsole {
    let console = ScriptedConsole::new(DEV);
    console.answer(READ, recorded());
    console.shows_text("category read-out", category);
    console
}

/// A console whose store settings answer `body` and whose page would show Travel & Local.
fn answering(body: Value) -> ScriptedConsole {
    let console = ScriptedConsole::new(DEV);
    console.answer(READ, body);
    console.shows_text("category read-out", "Travel & Local");
    console
}

#[test]
fn read_parses_tags_when_the_console_answers_the_recorded_shape() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, recorded());
    // Act
    let tags = Tags.read(&mut console, APP).unwrap();
    // Assert
    assert_eq!(tags, ["maps-and-navigation", "travel-guide"]);
    assert_eq!(
        console.actions(),
        [ConsoleAction::Read(format!(
            "v1/developers/{DEV}/apps/{APP}/storesettings"
        ))]
    );
}

#[test]
fn read_list_gives_every_tag_and_the_apps_when_the_console_answers_the_recorded_shape() {
    // Arrange
    let body = recorded();
    // Act
    let list = read_list(body).unwrap();
    // Assert
    assert_eq!(
        list.all,
        [
            tag("0000000000000001", "Travel guide"),
            tag("0000000000000002", "Maps & Navigation"),
            tag("0000000000000003", "Weather"),
            tag("0000000000000004", "Puzzle"),
        ]
    );
    assert_eq!(
        list.app,
        [
            tag("0000000000000002", "Maps & Navigation"),
            tag("0000000000000001", "Travel guide"),
        ]
    );
}

#[test]
fn read_parses_no_tags_when_the_app_has_none() {
    // Arrange
    let mut body = recorded();
    body["2"].as_object_mut().unwrap().remove("3");
    let mut console = ScriptedConsole::new(DEV);
    console.answer(READ, body);
    // Act
    let tags = Tags.read(&mut console, APP).unwrap();
    // Assert
    assert!(tags.is_empty());
}

#[test]
fn read_refuses_with_25_when_the_tag_list_is_missing() {
    // Arrange
    let mut body = recorded();
    body["2"].as_object_mut().unwrap().remove("2");
    // Act
    let refused = read_list(body).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(refused.exit_code(), 25);
    assert_eq!(
        refused.cause(),
        "the store settings answer holds no tag list"
    );
}

#[test]
fn read_refuses_with_25_when_a_tag_lacks_its_english_name() {
    // Arrange
    let mut body = recorded();
    body["2"]["2"][1].as_object_mut().unwrap().remove("2");
    // Act
    let refused = read_list(body).unwrap_err();
    // Assert
    assert_eq!(refused.exit_code(), 25);
    assert_eq!(
        refused.cause(),
        "a tag of the store settings lacks its id or its English name"
    );
}

#[test]
fn read_refuses_with_25_when_an_app_tag_is_not_in_the_list() {
    // Arrange
    let mut body = recorded();
    body["2"]["3"] = json!([{"1": "00000000000000ff"}]);
    // Act
    let refused = read_list(body).unwrap_err();
    // Assert
    assert_eq!(refused.exit_code(), 25);
    assert_eq!(
        refused.cause(),
        "the app's tag 00000000000000ff is not in the Console's tag list"
    );
}

#[test]
fn read_parses_the_category_when_the_page_shows_its_english_name() {
    // Arrange
    let mut console = showing("Travel & Local");
    // Act
    let category = Category.read(&mut console, APP).unwrap();
    // Assert
    assert_eq!(category.as_deref(), Some("TRAVEL_AND_LOCAL"));
    assert_eq!(
        console.actions(),
        [
            ConsoleAction::Read(format!("v1/developers/{DEV}/apps/{APP}/storesettings")),
            ConsoleAction::Open(format!("app/{APP}/store-settings")),
            ConsoleAction::WaitFor("category read-out"),
            ConsoleAction::Text("category read-out"),
        ]
    );
}

#[test]
fn read_gives_no_category_and_opens_no_page_when_the_answer_holds_no_category() {
    // Arrange
    let mut without_field = recorded();
    without_field["3"].as_object_mut().unwrap().remove("1");
    let mut without_message = recorded();
    without_message.as_object_mut().unwrap().remove("3");
    let mut consoles = [answering(without_field), answering(without_message)];
    // Act
    let categories: Vec<Option<String>> = consoles
        .iter_mut()
        .map(|console| Category.read(console, APP).unwrap())
        .collect();
    // Assert
    assert_eq!(categories, [None, None]);
    for console in &consoles {
        assert_eq!(
            console.actions(),
            [ConsoleAction::Read(format!(
                "v1/developers/{DEV}/apps/{APP}/storesettings"
            ))]
        );
    }
}

#[test]
fn read_refuses_with_25_when_a_category_is_held_and_the_read_out_is_empty() {
    // Arrange
    let mut console = showing("");
    // Act
    let refused = Category.read(&mut console, APP).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(refused.exit_code(), 25);
    assert_eq!(
        refused.cause(),
        "the Console holds a category, but its read-out on the store settings page is empty"
    );
}

#[test]
fn read_refuses_with_25_when_the_category_read_out_is_missing() {
    // Arrange
    let mut console = showing("Travel & Local");
    console.present("category read-out", None);
    // Act
    let refused = Category.read(&mut console, APP).unwrap_err();
    // Assert
    assert_eq!(refused.exit_code(), 25);
    assert_eq!(
        refused.cause(),
        "the Console page showed no category read-out"
    );
}

#[test]
fn category_id_spells_ampersand_as_and_when_the_name_has_one() {
    // Arrange
    let names = ["Travel & Local", "  Video Players & Editors ", "Tools", "—"];
    // Act
    let ids: Vec<Option<String>> = names.iter().map(|name| category_id(name)).collect();
    // Assert
    assert_eq!(
        ids,
        [
            Some("TRAVEL_AND_LOCAL".to_owned()),
            Some("VIDEO_PLAYERS_AND_EDITORS".to_owned()),
            Some("TOOLS".to_owned()),
            None,
        ]
    );
}

#[test]
fn read_refuses_with_25_when_the_category_read_out_is_not_in_english() {
    // Arrange
    let mut console = showing("Educação");
    // Act
    let refused = Category.read(&mut console, APP).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(refused.exit_code(), 25);
    assert!(refused.cause().contains("Educação"), "{}", refused.cause());
}

#[test]
fn category_id_is_none_when_the_name_holds_anything_but_a_to_z_words() {
    // Arrange
    let names = ["Educação", "旅行", "Tools 2", "Art & Design!"];
    // Act
    let ids: Vec<Option<String>> = names.iter().map(|name| category_id(name)).collect();
    // Assert
    assert_eq!(ids, [None, None, None, None]);
}

#[test]
fn category_name_spells_and_as_ampersand_when_the_id_has_one() {
    // Arrange
    let ids = ["TRAVEL_AND_LOCAL", "TOOLS", "VIDEO_PLAYERS_AND_EDITORS"];
    // Act
    let names: Vec<String> = ids.iter().map(|id| category_name(id)).collect();
    // Assert
    assert_eq!(
        names,
        ["Travel & Local", "Tools", "Video Players & Editors"]
    );
}

#[test]
fn write_hands_the_category_over_by_hand_when_asked_and_presses_nothing() {
    // Arrange
    let mut console = showing("Tools");
    // Act
    let refused = Category
        .write(&mut console, APP, &Some("TRAVEL_AND_LOCAL".to_owned()))
        .unwrap_err();
    // Assert
    assert!(!Category.writes());
    assert_eq!(refused.exit_code(), 24);
    assert!(
        refused
            .to_string()
            .contains("Choose the category and the tags"),
        "{refused}"
    );
    assert!(console.actions().is_empty());
}

#[test]
fn write_hands_the_tags_over_by_hand_when_asked_and_presses_nothing() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    // Act
    let refused = Tags
        .write(&mut console, APP, &vec!["weather".to_owned()])
        .unwrap_err();
    // Assert
    assert!(!Tags.writes());
    assert_eq!(refused.exit_code(), 24);
    assert!(console.actions().is_empty());
}

#[test]
fn read_tag_cache_gives_the_slugs_when_a_list_was_written() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let all = [
        tag("0000000000000003", "Weather"),
        tag("0000000000000002", "Maps & Navigation"),
    ];
    // Act
    write_tag_cache(dir.path(), &all, &SequenceRandom::new()).unwrap();
    let slugs = read_tag_cache(dir.path()).unwrap();
    // Assert
    assert_eq!(
        slugs,
        Some(vec!["maps-and-navigation".to_owned(), "weather".to_owned()])
    );
    assert!(tag_cache(dir.path()).ends_with("console/tags.json"));
}

#[test]
fn read_tag_cache_gives_none_when_no_list_was_written() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    // Act
    let slugs = read_tag_cache(dir.path()).unwrap();
    // Assert
    assert_eq!(slugs, None);
}

#[test]
fn read_tag_cache_refuses_in_config_when_the_file_is_not_a_tag_list() {
    // Arrange
    let dir = tempfile::tempdir().unwrap();
    let path = tag_cache(dir.path());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"[1, 2]").unwrap();
    // Act
    let refused = read_tag_cache(dir.path()).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::Config);
    assert!(refused.cause().contains("tags.json"), "{refused}");
}
