use droidless_http::Body;
use serde_json::{Value, json};

use crate::home::{Home, Ran};

const APP: &str = "com.example.app";
const BASE: &str = "/androidpublisher/v3/applications/com.example.app/purchases";

/// Runs with the token `T0K` piped in, as a script does.
fn piped(home: &Home, args: &[&str]) -> Ran {
    typed(home, args, "T0K\n")
}

fn typed(home: &Home, args: &[&str], stdin: &str) -> Ran {
    let mut argv = vec!["--app", APP];
    argv.extend_from_slice(args);
    home.run_typing(&argv, false, stdin)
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

#[test]
fn purchases_show_reads_the_token_from_standard_input_when_piped() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"orderId": "GPA.1", "kind": "x"}));
    // Act
    let ran = piped(&home, &["--verbose", "purchases", "show", "product"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("GET {BASE}/productsv2/tokens/T0K")]);
    assert!(!ran.messages.contains("T0K"), "{}", ran.messages);
    assert!(!ran.out.contains("T0K"), "{}", ran.out);
    assert!(ran.out.contains("GPA.1"), "{}", ran.out);
}

#[test]
fn purchases_show_is_exit_64_when_standard_input_is_a_terminal() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = home.run(&["--app", APP, "purchases", "show", "product"], true);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[usage] droidless reads the purchase token from standard input, which is a terminal — pipe it in: droidless purchases show product < token.txt"
        ),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn purchases_show_is_exit_64_when_standard_input_is_empty() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = typed(&home, &["purchases", "show", "product"], " \n");
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[usage] there is no purchase token on standard input — pipe the token into droidless"
        ),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn purchases_show_is_exit_64_when_the_token_is_longer_than_4096_bytes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let long = "a".repeat(5000);
    // Act
    let ran = typed(&home, &["purchases", "show", "product"], &long);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "[usage] the purchase token on standard input is longer than 4096 bytes — pipe the token alone"
        ),
        "{}",
        ran.messages
    );
    assert!(!ran.messages.contains("aaaa"), "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn purchases_show_accepts_a_token_of_exactly_4096_bytes_when_a_newline_follows() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"orderId": "GPA.1"}));
    let token = "a".repeat(4096);
    // Act
    let ran = typed(
        &home,
        &["purchases", "show", "product"],
        &format!("{token}\n"),
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.transport.sent().len(), 2);
}

#[test]
fn purchases_show_prints_no_linked_token_when_google_sends_one() {
    // Arrange
    let (home, second) = (Home::new(&[]).with_play(), Home::new(&[]).with_play());
    let purchase = json!({"subscriptionState": "ACTIVE", "linkedPurchaseToken": "OLD-T0K"});
    home.answer(200, purchase.clone());
    second.answer(200, purchase);
    // Act
    let human = piped(&home, &["--verbose", "purchases", "show", "subscription"]);
    let json = piped(
        &second,
        &["--verbose", "purchases", "show", "subscription", "--json"],
    );
    // Assert
    assert_eq!(human.code, 0, "{}", human.messages);
    assert_eq!(
        home.calls()[0],
        format!("GET {BASE}/subscriptionsv2/tokens/T0K")
    );
    assert_eq!(json.json()["purchase"]["linkedPurchaseToken"], "<redacted>");
    assert_eq!(json.json()["packageName"], APP);
    for ran in [&human, &json] {
        assert!(!ran.out.contains("OLD-T0K"), "{}", ran.out);
        assert!(!ran.messages.contains("OLD-T0K"), "{}", ran.messages);
        assert!(!ran.messages.contains("T0K"), "{}", ran.messages);
    }
    assert!(human.out.contains("<redacted>"), "{}", human.out);
}

#[test]
fn purchases_show_explains_the_permission_when_google_answers_403() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        403,
        json!({"error": {"code": 403, "status": "PERMISSION_DENIED"}}),
    );
    // Act
    let ran = piped(&home, &["purchases", "show", "product"]);
    // Assert
    assert_eq!(ran.code, 20, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("View financial data in Play Console › Users and permissions"),
        "{}",
        ran.messages
    );
    assert!(!ran.messages.contains("T0K"), "{}", ran.messages);
}

#[test]
fn purchases_acknowledge_posts_an_empty_body_when_a_product_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.empty(200);
    // Act
    let ran = piped(
        &home,
        &["purchases", "acknowledge", "product", "--product", "coins"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!("POST {BASE}/products/coins/tokens/T0K:acknowledge")]
    );
    assert_eq!(last_body(&home), json!({}));
    assert_eq!(ran.out, "Acknowledged the purchase of product coins.\n");
}

#[test]
fn purchases_acknowledge_posts_for_the_subscription_when_one_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.empty(200);
    // Act
    let ran = piped(
        &home,
        &[
            "purchases",
            "acknowledge",
            "subscription",
            "--subscription",
            "pro",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!(
            "POST {BASE}/subscriptions/pro/tokens/T0K:acknowledge"
        )]
    );
}

#[test]
fn purchases_acknowledge_sends_nothing_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = piped(
        &home,
        &[
            "purchases",
            "acknowledge",
            "product",
            "--product",
            "coins",
            "--dry-run",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.calls().is_empty());
    assert_eq!(
        ran.out,
        "Would acknowledge the purchase of product coins.\n"
    );
}

#[test]
fn purchases_acknowledge_is_exit_64_when_the_product_is_not_an_id() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = piped(
        &home,
        &["purchases", "acknowledge", "product", "--product", "A/b"],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn purchases_consume_posts_when_yes_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.empty(200);
    // Act
    let ran = piped(
        &home,
        &["--yes", "purchases", "consume", "--product", "coins"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!("POST {BASE}/products/coins/tokens/T0K:consume")]
    );
    assert_eq!(ran.out, "Consumed the purchase of product coins.\n");
}

#[test]
fn purchases_consume_is_exit_23_when_no_input_and_no_yes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = piped(&home, &["purchases", "consume", "--product", "coins"]);
    // Assert
    assert!(ran.refused_to_ask(), "{} {}", ran.code, ran.messages);
    assert!(ran.messages.contains("pass --yes"), "{}", ran.messages);
    assert!(!ran.messages.contains("T0K"), "{}", ran.messages);
    assert!(home.calls().is_empty());
}

#[test]
fn purchases_consume_sends_nothing_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = piped(
        &home,
        &["purchases", "consume", "--product", "coins", "--dry-run"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.calls().is_empty());
    assert_eq!(ran.out, "Would consume the purchase of product coins.\n");
}

#[test]
fn purchases_revoke_sends_a_prorated_refund_when_yes_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    // Act
    let ran = piped(
        &home,
        &["--yes", "purchases", "revoke", "--refund", "prorated"],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!("POST {BASE}/subscriptionsv2/tokens/T0K:revoke")]
    );
    assert_eq!(
        last_body(&home),
        json!({"revocationContext": {"proratedRefund": {}}})
    );
}

#[test]
fn purchases_revoke_sends_a_full_refund_when_full_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    // Act
    let ran = piped(&home, &["--yes", "purchases", "revoke", "--refund", "full"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        last_body(&home),
        json!({"revocationContext": {"fullRefund": {}}})
    );
}

#[test]
fn purchases_revoke_is_exit_23_when_no_input_and_no_yes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = piped(&home, &["purchases", "revoke", "--refund", "full"]);
    // Assert
    assert!(ran.refused_to_ask(), "{} {}", ran.code, ran.messages);
    assert!(home.calls().is_empty());
}

#[test]
fn purchases_defer_sends_validate_only_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"subscriptionState": "ACTIVE", "etag": "E1"}));
    home.answer(200, json!({}));
    // Act
    let ran = piped(&home, &["purchases", "defer", "--by", "P30D", "--dry-run"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [
            format!("GET {BASE}/subscriptionsv2/tokens/T0K"),
            format!("POST {BASE}/subscriptionsv2/tokens/T0K:defer"),
        ]
    );
    assert_eq!(
        last_body(&home),
        json!({"deferralContext": {"etag": "E1", "deferDuration": "P30D", "validateOnly": true}})
    );
}

#[test]
fn purchases_defer_defers_for_real_when_not_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"etag": "E1"}));
    home.answer(
        200,
        json!({"itemExpiryTimeDetails": [{"expiryTime": "2027-01-01T00:00:00Z"}]}),
    );
    // Act
    let ran = piped(&home, &["purchases", "defer", "--by", "P2W"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        last_body(&home),
        json!({"deferralContext": {"etag": "E1", "deferDuration": "P2W"}})
    );
    assert_eq!(ran.out, "Deferred the subscription by P2W.\n");
}

#[test]
fn purchases_defer_is_exit_64_when_the_duration_is_not_one_droidless_sends() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = piped(&home, &["purchases", "defer", "--by", "30 days"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("is not a duration droidless sends — write it as P30D, P2W, P1M or P1Y"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn purchase_options_are_not_named_like_a_token_when_the_tree_is_walked() {
    // Arrange
    let mut pending = vec![<crate::cli::Cli as clap::CommandFactory>::command()];
    let mut named = Vec::new();
    // Act
    while let Some(command) = pending.pop() {
        for argument in command.get_arguments() {
            named.push(argument.get_id().to_string());
        }
        pending.extend(command.get_subcommands().cloned());
    }
    // Assert
    assert!(
        named.iter().all(|name| !name.contains("token")),
        "{named:?}"
    );
}

#[test]
fn purchases_dry_runs_need_no_credential_when_they_send_nothing() {
    // Arrange
    let home = Home::new(&[]);
    let attempts: [&[&str]; 4] = [
        &[
            "purchases",
            "acknowledge",
            "product",
            "--product",
            "coins",
            "--dry-run",
        ],
        &[
            "purchases",
            "acknowledge",
            "subscription",
            "--subscription",
            "pro",
            "--dry-run",
        ],
        &["purchases", "consume", "--product", "coins", "--dry-run"],
        &["purchases", "revoke", "--refund", "full", "--dry-run"],
    ];
    // Act
    let codes: Vec<u8> = attempts
        .iter()
        .map(|args| piped(&home, args).code)
        .collect();
    // Assert
    assert_eq!(codes, [0, 0, 0, 0]);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn purchases_consume_is_exit_23_and_mints_no_token_when_there_is_no_credential() {
    // Arrange
    let home = Home::new(&[]);
    // Act
    let ran = piped(&home, &["purchases", "consume", "--product", "coins"]);
    // Assert
    assert!(ran.refused_to_ask(), "{} {}", ran.code, ran.messages);
    assert!(home.transport.sent().is_empty());
}
