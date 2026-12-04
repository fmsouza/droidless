use std::path::{Path, PathBuf};
use std::time::Duration;

use droidless_core::{Secret, Stage};
use serde_json::json;

use super::*;
use crate::Page;

#[test]
fn evaluate_answers_in_order_when_a_fragment_has_several_answers() {
    // Arrange
    let page = ScriptedPage::new();
    page.on("readyState", json!("loading"))
        .on("readyState", json!("complete"))
        .on("title", json!("Play Console"));
    let mut driven = page.clone();
    // Act
    let first = driven.evaluate("document.readyState").unwrap();
    let title = driven.evaluate("document.title").unwrap();
    let second = driven.evaluate("document.readyState").unwrap();
    // Assert
    assert_eq!(
        [first, title, second],
        [json!("loading"), json!("Play Console"), json!("complete")]
    );
    assert_eq!(
        page.scripts(),
        [
            "document.readyState",
            "document.title",
            "document.readyState"
        ]
    );
}

#[test]
fn evaluate_refuses_naming_the_script_when_no_answer_is_left() {
    // Arrange
    let mut page = ScriptedPage::new();
    let script = format!("document.querySelector('{}')", "x".repeat(100));
    // Act
    let refused = page.evaluate(&script).unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::Run);
    let named: String = script.chars().take(80).collect();
    assert_eq!(
        refused.cause(),
        format!("ScriptedPage has no answer for {named}")
    );
}

#[test]
fn page_records_navigations_and_clicks_and_keeps_its_url_when_driven() {
    // Arrange
    let page = ScriptedPage::new();
    page.at("https://accounts.google.com/signin");
    let mut driven = page.clone();
    // Act
    driven.navigate("https://play.example/console").unwrap();
    driven.click_at(10.0, 20.5).unwrap();
    let url = driven.url().unwrap();
    // Assert
    assert_eq!(page.navigations(), ["https://play.example/console"]);
    assert_eq!(page.clicks(), [(10.0, 20.5)]);
    assert_eq!(url, "https://accounts.google.com/signin");
}

#[test]
fn wait_until_returns_when_an_answer_turns_true() {
    // Arrange
    let page = ScriptedPage::new();
    page.on("saved", json!(false)).on("saved", json!(true));
    let mut driven = page.clone();
    // Act
    let waited = driven.wait_until("the saved banner", "!!saved", Duration::from_secs(10));
    // Assert
    assert!(waited.is_ok(), "{waited:?}");
    assert_eq!(page.scripts().len(), 2);
}

#[test]
fn wait_until_times_out_with_what_it_waited_for_when_no_answer_is_true() {
    // Arrange
    let page = ScriptedPage::new();
    page.on("saved", json!(false));
    let mut driven = page.clone();
    // Act
    let refused = driven
        .wait_until("the saved banner", "!!saved", Duration::from_secs(10))
        .unwrap_err();
    // Assert
    assert_eq!(refused.stage(), Stage::ConsoleShape);
    assert_eq!(
        refused.cause(),
        "the Console did not show the saved banner in 10 s"
    );
}

#[test]
fn wait_download_returns_the_scripted_file_when_one_is_given() {
    // Arrange
    let page = ScriptedPage::new();
    page.download(PathBuf::from("/tmp/report.csv"));
    let mut driven = page.clone();
    driven.allow_downloads(Path::new("/tmp")).unwrap();
    // Act
    let file = driven.wait_download(Duration::from_secs(60)).unwrap();
    let none_left = driven.wait_download(Duration::from_secs(60));
    // Assert
    assert_eq!(file, PathBuf::from("/tmp/report.csv"));
    assert!(none_left.is_err());
}

#[test]
fn call_with_secret_records_a_stand_in_when_given_a_secret() {
    // Arrange
    let page = ScriptedPage::new();
    page.on("this.value = value", json!(true));
    let mut driven = page.clone();
    let secret = Secret::from("hunter2".to_owned());
    // Act
    let value = driven
        .call_with_secret("function (value) { this.value = value; }", &secret)
        .unwrap();
    // Assert
    assert_eq!(value, json!(true));
    assert_eq!(
        page.scripts(),
        ["(function (value) { this.value = value; })(<secret>)"]
    );
    assert!(
        page.scripts()
            .iter()
            .all(|script| !script.contains("hunter2"))
    );
}

#[test]
fn closed_is_true_when_the_boxed_page_was_closed() {
    // Arrange
    let page = ScriptedPage::new();
    let boxed: Box<dyn Page> = Box::new(page.clone());
    let open_before = page.closed();
    // Act
    boxed.close().unwrap();
    // Assert
    assert!(!open_before);
    assert!(page.closed());
}

#[test]
fn press_enter_is_recorded_when_the_page_is_driven() {
    // Arrange
    let page = ScriptedPage::new();
    let mut driven = page.clone();
    // Act
    driven.press_enter().unwrap();
    driven.press_enter().unwrap();
    // Assert
    assert_eq!(page.keys(), ["Enter", "Enter"]);
}
