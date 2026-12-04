use droidless_core::Stage;
use serde_json::{Value, json};

use super::*;
use crate::ScriptedConsole;

const DEV: &str = "1111111111111111111";
const APP: &str = "2222222222222222222";
const PATH: &str = "appSummaries";

fn summary(app: &str, name: &str, package: &str) -> Value {
    json!({
        "1": {"1": {"1": DEV}, "2": {"1": app}},
        "2": name,
        "5": package,
        "16": "en-US",
    })
}

#[test]
fn app_id_finds_the_console_id_when_the_package_is_listed() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(
        PATH,
        json!({"1": [
            summary("3333333333333333333", "Other", "com.example.other"),
            summary(APP, "Example", "com.example.app"),
        ]}),
    );
    // Act
    let found = app_id(&mut console, "com.example.app");
    // Assert
    assert_eq!(found.unwrap(), APP);
    assert_eq!(
        console.actions(),
        [crate::ConsoleAction::Read(format!(
            "v1/developers/{DEV}/appSummaries?pageSize=500"
        ))]
    );
}

#[test]
fn app_id_refuses_with_apps_create_when_package_is_unknown() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(
        PATH,
        json!({"1": [summary(APP, "Example", "com.example.app")]}),
    );
    // Act
    let error = app_id(&mut console, "com.example.missing").unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Account);
    let text = error.to_string();
    assert!(
        text.contains(&format!(
            "com.example.missing is not among developer {DEV}'s apps"
        )),
        "{text}"
    );
    assert!(
        text.contains(
            "droidless apps create --package com.example.missing …, or check --developer"
        ),
        "{text}"
    );
}

#[test]
fn app_summaries_refuses_with_25_when_the_package_is_missing() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(
        PATH,
        json!({"1": [{"1": {"2": {"1": APP}}, "2": "Example"}]}),
    );
    // Act
    let error = app_summaries(&mut console).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(error.stage().exit_code(), 25);
}

#[test]
fn app_summaries_ignores_unknown_fields_when_the_app_has_them() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(
        PATH,
        json!({"1": [summary(APP, "Example", "com.example.app")], "9": 1}),
    );
    // Act
    let apps = app_summaries(&mut console).unwrap();
    // Assert
    assert_eq!(
        apps,
        [AppSummary {
            app_id: APP.to_owned(),
            package: "com.example.app".to_owned(),
            name: "Example".to_owned(),
        }]
    );
}

#[test]
fn app_summaries_lists_nothing_when_the_account_has_no_apps() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(PATH, json!({}));
    // Act
    let apps = app_summaries(&mut console).unwrap();
    // Assert
    assert!(apps.is_empty());
}

#[test]
fn app_summaries_refuses_with_25_when_the_answer_is_not_an_object() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(PATH, json!([]));
    // Act
    let error = app_summaries(&mut console).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(error.stage().exit_code(), 25);
}

#[test]
fn app_summaries_refuses_with_25_when_the_list_is_not_an_array() {
    // Arrange
    let mut console = ScriptedConsole::new(DEV);
    console.answer(PATH, json!({"1": "none"}));
    // Act
    let error = app_summaries(&mut console).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::ConsoleShape);
    assert_eq!(error.stage().exit_code(), 25);
}
