use droidless_http::Body;
use serde_json::{Value, json};

use crate::home::{Home, Ran};

const APP: &str = "com.example.app";
const PLANS: &str = "/androidpublisher/v3/applications/com.example.app/subscriptions/pro/basePlans";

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

fn intro() -> Value {
    json!({
        "packageName": APP,
        "productId": "pro",
        "basePlanId": "monthly",
        "offerId": "intro",
        "state": "ACTIVE",
    })
}

fn trial() -> Value {
    json!({
        "packageName": APP,
        "productId": "pro",
        "basePlanId": "yearly",
        "offerId": "trial",
        "state": "DRAFT",
    })
}

#[test]
fn offers_list_reads_every_base_plan_when_none_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"subscriptionOffers": [intro(), trial()]}));
    // Act
    let ran = run(&home, &["offers", "list", "--subscription", "pro"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!("GET {PLANS}/-/offers?pageSize=1000")]
    );
    assert_eq!(
        ran.out,
        "pro  monthly  intro  ACTIVE\npro  yearly  trial  DRAFT\n"
    );
}

#[test]
fn offers_list_reads_one_base_plan_when_it_is_named() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({"subscriptionOffers": [intro()]}));
    // Act
    let ran = run(
        &home,
        &[
            "offers",
            "list",
            "--subscription",
            "pro",
            "--base-plan",
            "monthly",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!("GET {PLANS}/monthly/offers?pageSize=1000")]
    );
    assert_eq!(ran.json(), json!({"packageName": APP, "offers": [intro()]}));
}

#[test]
fn offers_show_holds_google_json_under_offer_when_in_json_mode() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, intro());
    // Act
    let ran = run(
        &home,
        &[
            "offers",
            "show",
            "intro",
            "--subscription",
            "pro",
            "--base-plan",
            "monthly",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json(), json!({"packageName": APP, "offer": intro()}));
    assert_eq!(home.calls(), [format!("GET {PLANS}/monthly/offers/intro")]);
}

#[test]
fn offers_commands_are_exit_64_when_an_id_is_not_one() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let attempts: [&[&str]; 4] = [
        &[
            "offers",
            "show",
            "Intro",
            "--subscription",
            "pro",
            "--base-plan",
            "monthly",
        ],
        &[
            "offers",
            "show",
            "intro",
            "--subscription",
            "Pro",
            "--base-plan",
            "monthly",
        ],
        &[
            "offers",
            "delete",
            "intro",
            "--subscription",
            "pro",
            "--base-plan",
            "-",
        ],
        &[
            "offers",
            "list",
            "--subscription",
            "pro",
            "--base-plan",
            "a.b",
        ],
    ];
    // Act
    let codes: Vec<u8> = attempts.iter().map(|args| run(&home, args).code).collect();
    // Assert
    assert_eq!(codes, [64; 4]);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn offers_activate_posts_the_offer_when_named() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, trial());
    // Act
    let ran = run(
        &home,
        &[
            "offers",
            "activate",
            "trial",
            "--subscription",
            "pro",
            "--base-plan",
            "yearly",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!("POST {PLANS}/yearly/offers/trial:activate")]
    );
    assert_eq!(
        last_body(&home),
        json!({"packageName": APP, "productId": "pro", "basePlanId": "yearly", "offerId": "trial"})
    );
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP,
            "subject": "offer trial of base plan yearly of pro",
            "action": "activate",
            "changed": true,
            "dryRun": false,
        })
    );
}

#[test]
fn offers_deactivate_asks_then_posts_when_answered_yes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, intro());
    // Act
    let ran = home.run_typing(
        &[
            "--app",
            APP,
            "offers",
            "deactivate",
            "intro",
            "--subscription",
            "pro",
            "--base-plan",
            "monthly",
        ],
        true,
        "y\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("Deactivate offer intro of base plan monthly of pro? New subscribers then cannot get it."),
        "{}",
        ran.messages
    );
    assert_eq!(
        home.calls(),
        [format!("POST {PLANS}/monthly/offers/intro:deactivate")]
    );
}

#[test]
fn offers_delete_dry_run_sends_nothing_when_asked() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(
        &home,
        &[
            "offers",
            "delete",
            "intro",
            "--subscription",
            "pro",
            "--base-plan",
            "monthly",
            "--dry-run",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.json()["dryRun"], json!(true));
    assert_eq!(ran.json()["action"], json!("delete"));
    assert!(home.transport.sent().is_empty());
}

#[test]
fn offers_delete_asks_then_deletes_when_answered_yes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.empty(200);
    // Act
    let ran = home.run_typing(
        &[
            "--app",
            APP,
            "offers",
            "delete",
            "intro",
            "--subscription",
            "pro",
            "--base-plan",
            "monthly",
        ],
        true,
        "y\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("Delete offer intro of base plan monthly of pro? It cannot be undone."),
        "{}",
        ran.messages
    );
    assert_eq!(
        home.calls(),
        [format!("DELETE {PLANS}/monthly/offers/intro")]
    );
}

#[test]
fn offers_delete_is_exit_23_when_no_input_and_no_yes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = home.run(
        &[
            "--app",
            APP,
            "--no-input",
            "offers",
            "delete",
            "intro",
            "--subscription",
            "pro",
            "--base-plan",
            "monthly",
        ],
        true,
    );
    // Assert
    assert!(ran.refused_to_ask(), "{} {}", ran.code, ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn offers_deactivate_says_the_file_disagrees_when_play_dir_has_it() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let project = home.project(&[(
        "play/subscriptions/pro.yml",
        b"regionsVersion: \"2022/02\"\nbasePlans:\n  - basePlanId: monthly\n    offers:\n      - offerId: intro\n        state: ACTIVE\n",
    )]);
    home.answer(200, intro());
    let project = project.display().to_string();
    // Act
    let ran = run(
        &home,
        &[
            "--yes",
            "--project",
            &project,
            "offers",
            "deactivate",
            "intro",
            "--subscription",
            "pro",
            "--base-plan",
            "monthly",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages.contains(
            "play/subscriptions/pro.yml still says ACTIVE; the next store push sets it back"
        ),
        "{}",
        ran.messages
    );
}
