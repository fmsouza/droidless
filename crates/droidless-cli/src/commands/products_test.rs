use droidless_http::{Body, Method};
use serde_json::{Value, json};

use crate::home::{Home, Ran};

const APP: &str = "com.example.app";
const PRODUCTS: &str = "/androidpublisher/v3/applications/com.example.app/oneTimeProducts";

fn run(home: &Home, args: &[&str]) -> Ran {
    let mut argv = vec!["--app", APP];
    argv.extend_from_slice(args);
    home.run(&argv, false)
}

/// The JSON body of the last request sent.
fn last_body(home: &Home) -> Value {
    match home
        .transport
        .sent()
        .last()
        .map(|request| request.body.clone())
    {
        Some(Body::Json(value)) => value,
        other => panic!("not a JSON body: {other:?}"),
    }
}

fn premium() -> Value {
    json!({
        "packageName": APP,
        "productId": "premium",
        "listings": [{"languageCode": "en-US", "title": "Premium"}],
        "purchaseOptions": [{"purchaseOptionId": "buy", "state": "ACTIVE"}],
    })
}

fn coins() -> Value {
    json!({
        "packageName": APP,
        "productId": "coins",
        "listings": [{"languageCode": "en-US", "title": "Coins"}],
        "purchaseOptions": [
            {"purchaseOptionId": "small", "state": "DRAFT"},
            {"purchaseOptionId": "large", "state": "INACTIVE"},
        ],
    })
}

#[test]
fn products_list_prints_ids_and_option_states_when_play_has_two() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"oneTimeProducts": [premium(), coins()]}));
    // Act
    let ran = run(&home, &["products", "list"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        "premium  Premium  buy: ACTIVE\ncoins  Coins  small: DRAFT, large: INACTIVE\n"
    );
    assert_eq!(home.calls(), [format!("GET {PRODUCTS}?pageSize=1000")]);
}

#[test]
fn products_list_holds_google_json_under_products_when_in_json_mode() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"oneTimeProducts": [premium(), coins()]}));
    // Act
    let ran = run(&home, &["products", "list", "--json"]);
    // Assert
    assert_eq!(
        ran.json(),
        json!({"packageName": APP, "products": [premium(), coins()]})
    );
}

#[test]
fn products_list_says_so_when_the_app_has_none() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    // Act
    let ran = run(&home, &["products", "list"]);
    // Assert
    assert_eq!(ran.out, "No one-time products found.\n");
}

#[test]
fn products_show_holds_google_json_under_product_when_in_json_mode() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, premium());
    // Act
    let ran = run(&home, &["products", "show", "premium", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json(),
        json!({"packageName": APP, "product": premium()})
    );
    assert_eq!(home.calls(), [format!("GET {PRODUCTS}/premium")]);
}

#[test]
fn products_show_is_exit_64_when_the_id_has_a_capital() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["products", "show", "Premium"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert_eq!(
        ran.messages.trim_end(),
        "[usage] Premium is not a product ID: lower-case letters, digits, . and _ — pass the ID \
         that droidless products list prints"
    );
    assert_eq!(ran.messages.matches(" — ").count(), 1, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn products_activate_sends_a_batch_state_update_when_an_option_is_named() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"oneTimeProducts": [premium()]}));
    // Act
    let ran = run(
        &home,
        &[
            "products", "activate", "premium", "--option", "buy", "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!(
            "POST {PRODUCTS}/premium/purchaseOptions:batchUpdateStates"
        )]
    );
    assert_eq!(
        last_body(&home)["requests"][0]["activatePurchaseOptionRequest"],
        json!({"packageName": APP, "productId": "premium", "purchaseOptionId": "buy"})
    );
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP,
            "subject": "purchase option buy of premium",
            "action": "activate",
            "changed": true,
            "dryRun": false,
        })
    );
}

#[test]
fn products_deactivate_asks_then_posts_when_answered_yes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"oneTimeProducts": [premium()]}));
    // Act
    let ran = home.run_typing(
        &[
            "--app",
            APP,
            "products",
            "deactivate",
            "premium",
            "--option",
            "buy",
        ],
        true,
        "y\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("Deactivate purchase option buy of premium? New buyers then cannot buy it."),
        "{}",
        ran.messages
    );
    assert_eq!(
        last_body(&home)["requests"][0]["deactivatePurchaseOptionRequest"]["purchaseOptionId"],
        json!("buy")
    );
    assert_eq!(ran.out, "Deactivated purchase option buy of premium.\n");
}

#[test]
fn products_deactivate_sends_nothing_when_answered_no() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = home.run_typing(
        &[
            "--app",
            APP,
            "products",
            "deactivate",
            "premium",
            "--option",
            "buy",
            "--json",
        ],
        true,
        "n\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["changed"], json!(false));
    assert!(home.calls().is_empty());
}

#[test]
fn products_deactivate_sends_nothing_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(
        &home,
        &[
            "products",
            "deactivate",
            "premium",
            "--option",
            "buy",
            "--dry-run",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP,
            "subject": "purchase option buy of premium",
            "action": "deactivate",
            "changed": false,
            "dryRun": true,
        })
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn products_delete_asks_then_deletes_when_yes_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.empty(200);
    // Act
    let ran = run(&home, &["--yes", "products", "delete", "premium"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("DELETE {PRODUCTS}/premium")]);
    assert_eq!(ran.out, "Deleted one-time product premium.\n");
}

#[test]
fn products_delete_names_the_question_when_it_cannot_be_asked() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = home.run(
        &["--app", APP, "--no-input", "products", "delete", "premium"],
        true,
    );
    // Assert
    assert!(ran.refused_to_ask(), "{} {}", ran.code, ran.messages);
    assert!(
        ran.messages
            .contains("Delete one-time product premium? It cannot be undone."),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn products_activate_says_the_file_disagrees_when_play_dir_has_it() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[(
        "play/products/premium.yml",
        b"regionsVersion: \"2022/02\"\npurchaseOptions:\n  - purchaseOptionId: buy\n    state: INACTIVE\n",
    )]);
    home.answer(200, json!({"oneTimeProducts": [premium()]}));
    let project = project.display().to_string();
    // Act
    let ran = run(
        &home,
        &[
            "--project",
            &project,
            "products",
            "activate",
            "premium",
            "--option",
            "buy",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "play/products/premium.yml still says INACTIVE; the next store push sets it back"
        ),
        "{}",
        ran.messages
    );
}

#[test]
fn products_activate_adds_no_line_when_the_file_agrees() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[(
        "play/products/premium.yml",
        b"regionsVersion: \"2022/02\"\npurchaseOptions:\n  - purchaseOptionId: buy\n    state: ACTIVE\n",
    )]);
    home.answer(200, json!({"oneTimeProducts": [premium()]}));
    let project = project.display().to_string();
    // Act
    let ran = run(
        &home,
        &[
            "--project",
            &project,
            "products",
            "activate",
            "premium",
            "--option",
            "buy",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(!ran.messages.contains("still says"), "{}", ran.messages);
}

#[test]
fn products_commands_are_exit_64_when_an_id_is_not_one() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let attempts: [&[&str]; 3] = [
        &["products", "activate", "premium", "--option", "Buy"],
        &["products", "delete", "a/b"],
        &["products", "show", ""],
    ];
    // Act
    let codes: Vec<u8> = attempts.iter().map(|args| run(&home, args).code).collect();
    // Assert
    assert_eq!(codes, [64, 64, 64]);
    assert!(
        home.transport
            .sent()
            .iter()
            .all(|r| r.method != Method::Post)
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn products_deactivate_is_exit_23_and_mints_no_token_when_no_input_and_no_credential() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let ran = home.run(
        &[
            "--app",
            APP,
            "--no-input",
            "products",
            "deactivate",
            "premium",
            "--option",
            "buy",
        ],
        true,
    );
    // Assert
    assert!(ran.refused_to_ask(), "{} {}", ran.code, ran.messages);
    assert!(home.transport.sent().is_empty());
}
