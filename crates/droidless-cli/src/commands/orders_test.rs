use serde_json::{Value, json};

use crate::home::{Home, Ran};

const APP: &str = "com.example.app";
const ORDERS: &str = "/androidpublisher/v3/applications/com.example.app/orders";

fn run(home: &Home, args: &[&str]) -> Ran {
    let mut argv = vec!["--app", APP];
    argv.extend_from_slice(args);
    home.run(&argv, false)
}

fn order(id: &str) -> Value {
    json!({
        "orderId": id,
        "state": "PROCESSED",
        "total": {"currencyCode": "USD", "units": "4", "nanos": 990_000_000},
        "purchaseToken": "T0K-SECRET",
    })
}

#[test]
fn orders_show_batches_when_given_two_ids() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"orders": [order("GPA.1"), order("GPA.2")]}));
    // Act
    let ran = run(&home, &["orders", "show", "GPA.1", "GPA.2"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!(
            "GET {ORDERS}:batchGet?orderIds=GPA.1&orderIds=GPA.2"
        )]
    );
}

#[test]
fn orders_show_reads_one_order_when_given_one_id() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, order("GPA.1"));
    // Act
    let ran = run(&home, &["orders", "show", "GPA.1", "--json"]);
    // Assert
    assert_eq!(home.calls(), [format!("GET {ORDERS}/GPA.1")]);
    assert_eq!(ran.json()["orders"][0]["orderId"], "GPA.1");
}

#[test]
fn orders_show_prints_no_purchase_token_when_google_sends_one() {
    // Arrange
    let (first, second) = (Home::new(&[]).with_play(), Home::new(&[]).with_play());
    first.answer(200, order("GPA.1"));
    second.answer(200, order("GPA.1"));
    // Act
    let human = run(&first, &["--verbose", "orders", "show", "GPA.1"]);
    let json = run(&second, &["--verbose", "orders", "show", "GPA.1", "--json"]);
    // Assert
    assert_eq!(human.code, 0, "{}", human.messages);
    assert!(human.out.contains("<redacted>"), "{}", human.out);
    assert_eq!(json.json()["orders"][0]["purchaseToken"], "<redacted>");
    for ran in [&human, &json] {
        assert!(!ran.out.contains("T0K-SECRET"), "{}", ran.out);
        assert!(!ran.messages.contains("T0K-SECRET"), "{}", ran.messages);
    }
}

#[test]
fn orders_show_is_exit_64_when_an_id_is_not_an_order_id() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["orders", "show", "GPA.1", "a/b"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("is not an order ID — pass an ID such as GPA.1234-5678-9012-34567"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn orders_show_is_exit_64_when_given_more_than_a_thousand_ids() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let ids: Vec<String> = (0..1001).map(|n| format!("GPA.{n}")).collect();
    let mut args = vec!["orders", "show"];
    args.extend(ids.iter().map(String::as_str));
    // Act
    let ran = run(&home, &args);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn orders_show_explains_the_permission_when_google_answers_403() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        403,
        json!({"error": {"code": 403, "status": "PERMISSION_DENIED"}}),
    );
    // Act
    let ran = run(&home, &["orders", "show", "GPA.1"]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("View financial data in Play Console › Users and permissions"),
        "{}",
        ran.messages
    );
}

#[test]
fn orders_refund_asks_then_sends_revoke_when_answered_yes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.empty(200);
    // Act
    let ran = home.run_typing(
        &["--app", APP, "orders", "refund", "GPA.1", "--revoke"],
        true,
        "y\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!("POST {ORDERS}/GPA.1:refund?revoke=true")]
    );
    assert!(
        ran.messages
            .contains("Refund order GPA.1 and revoke the purchased item? This cannot be undone."),
        "{}",
        ran.messages
    );
    assert_eq!(
        ran.out,
        "Refunded order GPA.1 and revoked the purchased item.\n"
    );
}

#[test]
fn orders_refund_sends_no_revoke_when_the_flag_is_absent() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.empty(200);
    // Act
    let ran = run(&home, &["--yes", "orders", "refund", "GPA.1"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("POST {ORDERS}/GPA.1:refund")]);
}

#[test]
fn orders_refund_sends_nothing_when_the_answer_is_no() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = home.run_typing(&["--app", APP, "orders", "refund", "GPA.1"], true, "n\n");
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.calls().is_empty());
    assert_eq!(ran.out, "Kept order GPA.1.\n");
}

#[test]
fn orders_refund_is_exit_23_when_no_input_and_no_yes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = home.run(
        &["--app", APP, "--no-input", "orders", "refund", "GPA.1"],
        true,
    );
    // Assert
    assert!(ran.refused_to_ask(), "{} {}", ran.code, ran.messages);
    assert!(home.calls().is_empty());
}

#[test]
fn orders_refund_reads_the_order_and_sends_no_refund_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, order("GPA.1"));
    // Act
    let ran = run(&home, &["orders", "refund", "GPA.1", "--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("GET {ORDERS}/GPA.1")]);
    assert_eq!(ran.out, "Would refund order GPA.1: 4.99 USD, PROCESSED.\n");
}

#[test]
fn orders_refund_holds_the_total_in_json_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, order("GPA.1"));
    // Act
    let ran = run(&home, &["orders", "refund", "GPA.1", "--dry-run", "--json"]);
    // Assert
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["changed"], false);
    assert_eq!(json["total"], "4.99 USD");
    assert_eq!(json["state"], "PROCESSED");
    assert!(!ran.out.contains("T0K-SECRET"), "{}", ran.out);
}

#[test]
fn orders_refund_is_exit_23_and_mints_no_token_when_no_input_and_no_credential() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let ran = home.run(
        &["--app", APP, "--no-input", "orders", "refund", "GPA.1"],
        true,
    );
    // Assert
    assert!(ran.refused_to_ask(), "{} {}", ran.code, ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn orders_show_says_so_when_google_returns_none_of_the_orders() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    // Act
    let ran = run(&home, &["orders", "show", "GPA.1", "GPA.2"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "No orders found.\n");
}

#[test]
fn orders_show_names_the_ids_google_did_not_return_when_some_are_missing() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"orders": [order("GPA.2")]}));
    // Act
    let ran = run(&home, &["orders", "show", "GPA.1", "GPA.2", "GPA.3"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("Google returned no order for GPA.1, GPA.3."),
        "{}",
        ran.messages
    );
    assert!(ran.out.contains("\"orderId\": \"GPA.2\""), "{}", ran.out);
}
