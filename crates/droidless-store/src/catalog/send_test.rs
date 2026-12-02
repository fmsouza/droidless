use std::sync::Arc;

use droidless_core::Stage;
use droidless_http::testing::ScriptedTransport;
use droidless_http::{Body, Method};
use serde_json::{Value, json};

use super::*;
use crate::fixture_test::{PACKAGE, play_over};

const SUBSCRIPTIONS: &str = "/androidpublisher/v3/applications/com.example.app/subscriptions";

/// Every request but the token's, as `METHOD path?query`.
fn sent(transport: &ScriptedTransport) -> Vec<String> {
    transport
        .sent()
        .iter()
        .filter(|request| request.url.path().contains("/applications/"))
        .map(|request| match request.url.query() {
            Some(query) => format!("{} {}?{query}", request.method.as_str(), request.url.path()),
            None => format!("{} {}", request.method.as_str(), request.url.path()),
        })
        .collect()
}

fn bodies(transport: &ScriptedTransport) -> Vec<Value> {
    transport
        .sent()
        .iter()
        .filter(|request| request.method != Method::Get)
        .filter_map(|request| match &request.body {
            Body::Json(value) => Some(value.clone()),
            _ => None,
        })
        .collect()
}

fn create_pro() -> CatalogStep {
    CatalogStep::PatchSubscription {
        id: "pro".to_string(),
        body: json!({
            "packageName": PACKAGE,
            "productId": "pro",
            "listings": [{"languageCode": "en-US", "title": "Pro"}],
        }),
        mask: None,
        regions_version: "2022/02".to_string(),
    }
}

fn activate_monthly() -> CatalogStep {
    CatalogStep::BasePlanState {
        subscription: "pro".to_string(),
        base_plan: "monthly".to_string(),
        activate: true,
    }
}

#[test]
fn send_catalog_sends_each_step_in_order_when_play_answers() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    transport.then_json(200, json!({"productId": "pro"}));
    transport.then_json(200, json!({"productId": "pro"}));
    let steps = [create_pro(), activate_monthly()];
    // Act
    let count = send_catalog(&play, PACKAGE, &steps).unwrap();
    // Assert
    assert_eq!(count, 2);
    assert_eq!(
        sent(&transport),
        [
            format!("PATCH {SUBSCRIPTIONS}/pro?allowMissing=true&regionsVersion.version=2022%2F02"),
            format!("POST {SUBSCRIPTIONS}/pro/basePlans/monthly:activate"),
        ]
    );
    assert_eq!(
        bodies(&transport)[1],
        json!({"packageName": PACKAGE, "productId": "pro", "basePlanId": "monthly"})
    );
}

#[test]
fn send_catalog_names_the_mask_when_it_updates_an_offer() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    transport.then_json(200, json!({"offerId": "trial"}));
    let steps = [CatalogStep::PatchOffer {
        subscription: "pro".to_string(),
        base_plan: "monthly".to_string(),
        offer: "trial".to_string(),
        body: json!({"offerId": "trial", "offerTags": [{"tag": "intro"}]}),
        mask: Some("offerTags".to_string()),
        regions_version: "2022/02".to_string(),
    }];
    // Act
    let count = send_catalog(&play, PACKAGE, &steps).unwrap();
    // Assert
    assert_eq!(count, 1);
    assert_eq!(
        sent(&transport),
        [format!(
            "PATCH {SUBSCRIPTIONS}/pro/basePlans/monthly/offers/trial?allowMissing=true&regionsVersion.version=2022%2F02&updateMask=offerTags"
        )]
    );
}

#[test]
fn send_catalog_refuses_a_body_before_any_request_when_it_does_not_fit_the_schema() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let steps = [
        activate_monthly(),
        CatalogStep::PatchSubscription {
            id: "pro".to_string(),
            body: json!({"listings": "Pro"}),
            mask: None,
            regions_version: "2022/02".to_string(),
        },
    ];
    // Act
    let error = send_catalog(&play, PACKAGE, &steps).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Listing);
    assert!(
        error
            .cause()
            .starts_with("play/subscriptions/pro.yml does not fit Google's Subscription: "),
        "{error}"
    );
    assert!(!error.cause().contains("\"Pro\""), "{error}");
    assert_eq!(error.fix(), Some("fix the file"));
    assert!(sent(&transport).is_empty());
    assert_eq!(check_bodies(&steps).unwrap_err().cause(), error.cause());
}

#[test]
fn send_catalog_counts_the_sent_changes_when_a_later_request_fails() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    transport.then_json(200, json!({"productId": "pro"}));
    transport.then_json(
        400,
        json!({"error": {"code": 400, "message": "bad", "status": "INVALID_ARGUMENT"}}),
    );
    let steps = [create_pro(), activate_monthly()];
    // Act
    let error = send_catalog(&play, PACKAGE, &steps).unwrap_err();
    // Assert
    assert_eq!(error.stage(), Stage::Account);
    assert_eq!(error.status(), Some(400));
    assert!(
        error
            .cause()
            .ends_with(", after 1 catalog change(s) were sent"),
        "{error}"
    );
    assert_eq!(
        error.fix(),
        Some("check the request's name, parameters and body")
    );
}

#[test]
fn send_catalog_keeps_googles_error_when_the_first_request_fails() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    transport.then_json(
        400,
        json!({"error": {"code": 400, "message": "bad", "status": "INVALID_ARGUMENT"}}),
    );
    // Act
    let error = send_catalog(&play, PACKAGE, &[create_pro()]).unwrap_err();
    // Assert
    assert!(!error.cause().contains("catalog change"), "{error}");
    assert_eq!(sent(&transport).len(), 1);
}

#[test]
fn send_catalog_sends_purchase_option_states_in_one_batch_when_a_product_has_some() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    transport.then_json(200, json!({}));
    let steps = [CatalogStep::ProductStates {
        id: "premium".to_string(),
        activate: vec!["buy".to_string()],
        deactivate: vec!["rent".to_string()],
    }];
    // Act
    let count = send_catalog(&play, PACKAGE, &steps).unwrap();
    // Assert
    assert_eq!(count, 1);
    assert_eq!(
        sent(&transport),
        [
            "POST /androidpublisher/v3/applications/com.example.app/oneTimeProducts/premium/purchaseOptions:batchUpdateStates"
        ]
    );
    let ids = json!({"packageName": PACKAGE, "productId": "premium"});
    let mut buy = ids.clone();
    buy["purchaseOptionId"] = json!("buy");
    let mut rent = ids;
    rent["purchaseOptionId"] = json!("rent");
    assert_eq!(
        bodies(&transport)[0],
        json!({"requests": [
            {"activatePurchaseOptionRequest": buy},
            {"deactivatePurchaseOptionRequest": rent},
        ]})
    );
}

#[test]
fn send_catalog_sends_each_deletion_to_its_endpoint_when_steps_prune() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    for _ in 0..4 {
        transport.then_json(200, json!({}));
    }
    let steps = [
        CatalogStep::DeleteOffer {
            subscription: "pro".to_string(),
            base_plan: "monthly".to_string(),
            offer: "trial".to_string(),
        },
        CatalogStep::DeleteBasePlan {
            subscription: "pro".to_string(),
            base_plan: "yearly".to_string(),
        },
        CatalogStep::DeleteSubscription {
            id: "old".to_string(),
        },
        CatalogStep::DeleteProduct {
            id: "coins".to_string(),
        },
    ];
    // Act
    let count = send_catalog(&play, PACKAGE, &steps).unwrap();
    // Assert
    assert_eq!(count, 4);
    assert_eq!(
        sent(&transport),
        [
            format!("DELETE {SUBSCRIPTIONS}/pro/basePlans/monthly/offers/trial"),
            format!("DELETE {SUBSCRIPTIONS}/pro/basePlans/yearly"),
            format!("DELETE {SUBSCRIPTIONS}/old"),
            "DELETE /androidpublisher/v3/applications/com.example.app/oneTimeProducts/coins"
                .to_string(),
        ]
    );
}
