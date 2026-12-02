use std::sync::Arc;

use droidless_http::testing::ScriptedTransport;
use droidless_manifest::Parts;
use serde_json::json;

use super::*;
use crate::fixture_test::{PACKAGE, calls, play_over, tree};

const APP: &str = "/androidpublisher/v3/applications/com.example.app";

fn only(names: &[&str]) -> Parts {
    Parts::only(
        &names
            .iter()
            .map(|name| (*name).to_string())
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

#[test]
fn read_catalog_reads_offers_of_every_base_plan_when_subscriptions_are_asked() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let (_dir, local) = tree(&[]);
    transport.then_json(
        200,
        json!({"subscriptions": [{
            "packageName": PACKAGE,
            "productId": "pro",
            "basePlans": [{"basePlanId": "monthly"}, {"basePlanId": "yearly"}]
        }]}),
    );
    transport.then_json(
        200,
        json!({"subscriptionOffers": [{
            "packageName": PACKAGE,
            "productId": "pro",
            "basePlanId": "monthly",
            "offerId": "trial"
        }]}),
    );
    // Act
    let catalog = read_catalog(&play, PACKAGE, &only(&["subscriptions"]), &local).unwrap();
    // Assert
    assert_eq!(
        calls(&transport),
        [
            format!("GET {APP}/subscriptions"),
            format!("GET {APP}/subscriptions/pro/basePlans/-/offers"),
        ]
    );
    let sent = transport.sent();
    let queries: Vec<Option<&str>> = sent
        .iter()
        .skip(1)
        .map(|request| request.url.query())
        .collect();
    assert_eq!(queries, [Some("pageSize=1000"), Some("pageSize=1000")]);
    assert_eq!(
        catalog.offers.keys().collect::<Vec<_>>(),
        [&("pro".to_string(), "monthly".to_string())]
    );
    assert_eq!(
        catalog.offers[&("pro".to_string(), "monthly".to_string())][0]["offerId"],
        "trial"
    );
    assert_eq!(
        catalog.subscriptions["pro"]["basePlans"][1]["basePlanId"],
        "yearly"
    );
    assert!(catalog.products.is_empty());
}

#[test]
fn read_catalog_reads_one_time_products_when_products_are_asked() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let (_dir, local) = tree(&[]);
    transport.then_json(
        200,
        json!({"oneTimeProducts": [{"packageName": PACKAGE, "productId": "coins"}]}),
    );
    // Act
    let catalog = read_catalog(&play, PACKAGE, &only(&["products"]), &local).unwrap();
    // Assert
    assert_eq!(calls(&transport), [format!("GET {APP}/oneTimeProducts")]);
    assert_eq!(transport.sent()[1].url.query(), Some("pageSize=1000"));
    assert_eq!(catalog.products["coins"]["productId"], "coins");
    assert!(catalog.subscriptions.is_empty());
}

#[test]
fn read_catalog_reads_nothing_when_no_catalog_part_is_asked() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let (_dir, local) = tree(&[("listings/en-US/title.txt", b"Title")]);
    // Act
    let catalog = read_catalog(&play, PACKAGE, &Parts::all(), &local).unwrap();
    // Assert
    assert!(transport.sent().is_empty());
    assert!(catalog.products.is_empty());
    assert!(catalog.subscriptions.is_empty());
    assert!(catalog.offers.is_empty());
}
