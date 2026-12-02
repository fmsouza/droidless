use std::time::{Duration, UNIX_EPOCH};

use droidless_testkit::FakeClock;
use serde_json::{Value, json};

use crate::home::{Home, Ran};

const APP: &str = "com.example.app";
const VOIDED: &str = "/androidpublisher/v3/applications/com.example.app/purchases/voidedpurchases";

/// 2026-12-02T00:00:00Z.
const NOW: u64 = 1_796_169_600;

fn run(home: &Home, args: &[&str]) -> Ran {
    let mut argv = vec!["--app", APP];
    argv.extend_from_slice(args);
    let mut seams = home.seams();
    seams.clock = std::sync::Arc::new(FakeClock::at(UNIX_EPOCH + Duration::from_secs(NOW)));
    home.run_seams(&argv, false, "", seams)
}

fn voided(order: &str) -> Value {
    json!({
        "orderId": order,
        "purchaseToken": "T0K-SECRET",
        "purchaseTimeMillis": "1796083200000",
        "voidedTimeMillis": "1796126400000",
        "voidedSource": 1,
        "voidedReason": 1,
        "voidedQuantity": 1,
    })
}

#[test]
fn voided_list_follows_token_pages_when_google_sends_two() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({"voidedPurchases": [voided("GPA.1")], "tokenPagination": {"nextPageToken": "PAGE2"}}),
    );
    home.answer(200, json!({"voidedPurchases": [voided("GPA.2")]}));
    // Act
    let ran = run(&home, &["voided", "list"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("GET {VOIDED}?maxResults=1000"),
            format!("GET {VOIDED}?maxResults=1000&token=PAGE2"),
        ]
    );
    assert!(ran.out.contains("GPA.1"), "{}", ran.out);
    assert!(ran.out.contains("GPA.2"), "{}", ran.out);
}

#[test]
fn voided_list_asks_for_subscriptions_and_partial_refunds_when_flagged() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    // Act
    let ran = run(&home, &["voided", "list", "--subscriptions", "--partial"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!(
            "GET {VOIDED}?includeQuantityBasedPartialRefund=true&maxResults=1000&type=1"
        )]
    );
    assert_eq!(ran.out, "No voided purchases found.\n");
}

#[test]
fn voided_list_sends_the_day_as_milliseconds_when_since_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    // Act
    let ran = run(&home, &["voided", "list", "--since", "2026-11-25"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!(
            "GET {VOIDED}?maxResults=1000&startTime=1795564800000"
        )]
    );
}

#[test]
fn voided_list_prints_no_purchase_token_when_google_sends_one() {
    // Arrange
    let (first, second) = (Home::new(&[]).with_play(), Home::new(&[]).with_play());
    first.answer(200, json!({"voidedPurchases": [voided("GPA.1")]}));
    second.answer(200, json!({"voidedPurchases": [voided("GPA.1")]}));
    // Act
    let human = run(&first, &["--verbose", "voided", "list"]);
    let json = run(&second, &["--verbose", "voided", "list", "--json"]);
    // Assert
    assert_eq!(human.code, 0, "{}", human.messages);
    assert_eq!(
        json.json()["voidedPurchases"][0]["purchaseToken"],
        "<redacted>"
    );
    for ran in [&human, &json] {
        assert!(!ran.out.contains("T0K-SECRET"), "{}", ran.out);
        assert!(!ran.messages.contains("T0K-SECRET"), "{}", ran.messages);
    }
}

#[test]
fn voided_list_names_the_reason_and_source_when_google_sends_codes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"voidedPurchases": [voided("GPA.1")]}));
    // Act
    let ran = run(&home, &["voided", "list"]);
    // Assert
    assert_eq!(
        ran.out,
        "GPA.1  2026-12-01T12:00:00Z  remorse  developer  1\n"
    );
}

#[test]
fn voided_list_is_exit_64_when_since_is_older_than_thirty_days() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["voided", "list", "--since", "2026-10-01"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("Google keeps voided purchases for 30 days — pass a date after 2026-11-02"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn voided_list_is_exit_64_when_since_is_not_a_date() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["voided", "list", "--since", "yesterday"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}
