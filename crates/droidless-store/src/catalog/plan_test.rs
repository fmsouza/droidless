use droidless_manifest::{Part, Parts, PlayDir};
use droidless_play::from_wire;
use serde_json::{Value, json};

use super::*;
use crate::build::{PlanOptions, plan};
use crate::fixture_test::{PACKAGE, catalog_tree, held_offer, held_pro, pro_file, tree};
use crate::plan::{Action, FieldChange, RemoteOnly, Step, StorePlan};
use crate::remote::Remote;

const PRO: &str = "subscriptions/pro.yml";

fn plan_of(local: &PlayDir, catalog: Catalog, prune: bool) -> droidless_core::Result<StorePlan> {
    let remote = Remote {
        catalog,
        ..Remote::default()
    };
    plan(
        PACKAGE,
        local,
        &remote,
        &PlanOptions {
            parts: Parts::all(),
            prune,
        },
        None,
    )
}

/// Play holding `pro` as `subscription`, with the offers of `monthly` given.
fn holding(subscription: Value, offers: Vec<Value>) -> Catalog {
    let mut catalog = Catalog::default();
    catalog
        .subscriptions
        .insert("pro".to_string(), subscription);
    catalog
        .offers
        .insert(("pro".to_string(), "monthly".to_string()), offers);
    catalog
}

fn steps(plan: &StorePlan) -> Vec<&CatalogStep> {
    plan.steps
        .iter()
        .filter_map(|step| match step {
            Step::Catalog(step) => Some(step),
            _ => None,
        })
        .collect()
}

fn subjects(plan: &StorePlan) -> Vec<(Action, &str)> {
    plan.changes
        .iter()
        .map(|change| (change.action, change.subject.as_str()))
        .collect()
}

/// The body and mask of the one `PatchSubscription` among `plan`'s steps.
fn patched(plan: &StorePlan) -> (&Value, Option<&str>) {
    let found: Vec<_> = steps(plan)
        .into_iter()
        .filter_map(|step| match step {
            CatalogStep::PatchSubscription { body, mask, .. } => Some((body, mask.as_deref())),
            _ => None,
        })
        .collect();
    assert_eq!(found.len(), 1, "{:?}", steps(plan));
    found[0]
}

fn base_plan<'a>(body: &'a Value, id: &str) -> &'a Value {
    body["basePlans"]
        .as_array()
        .unwrap()
        .iter()
        .find(|plan| plan["basePlanId"] == id)
        .unwrap()
}

fn field(name: &str, from: Option<&str>, to: Option<&str>) -> FieldChange {
    FieldChange {
        name: name.to_string(),
        from: from.map(str::to_string),
        to: to.map(str::to_string),
    }
}

#[test]
fn plan_creates_a_subscription_with_its_offer_when_play_has_neither() {
    // Arrange
    let (_dir, local) = catalog_tree(&[(PRO, &pro_file("ACTIVE", "4.99 USD"))]);
    // Act
    let plan = plan_of(&local, Catalog::default(), false).unwrap();
    // Assert
    assert_eq!(
        subjects(&plan),
        [
            (Action::Create, "subscriptions/pro"),
            (Action::Create, "subscriptions/pro/monthly/trial"),
        ]
    );
    let steps = steps(&plan);
    assert_eq!(steps.len(), 4, "{steps:?}");
    let CatalogStep::PatchSubscription {
        id,
        body,
        mask,
        regions_version,
    } = steps[0]
    else {
        panic!("{:?}", steps[0]);
    };
    assert_eq!(
        (id.as_str(), mask, regions_version.as_str()),
        ("pro", &None, "2022/02")
    );
    assert_eq!(body["productId"], "pro");
    assert_eq!(body["packageName"], PACKAGE);
    assert_eq!(
        body["basePlans"][0]["regionalConfigs"][0]["price"],
        json!({"currencyCode": "USD", "units": "4", "nanos": 990_000_000})
    );
    assert!(body["basePlans"][0].get("state").is_none());
    let CatalogStep::PatchOffer {
        subscription,
        base_plan,
        offer,
        body,
        mask,
        ..
    } = steps[1]
    else {
        panic!("{:?}", steps[1]);
    };
    assert_eq!(
        (subscription.as_str(), base_plan.as_str(), offer.as_str()),
        ("pro", "monthly", "trial")
    );
    assert_eq!(mask, &None);
    assert_eq!(body["basePlanId"], "monthly");
    assert!(body.get("state").is_none());
    assert_eq!(
        steps[2],
        &CatalogStep::BasePlanState {
            subscription: "pro".to_string(),
            base_plan: "monthly".to_string(),
            activate: true,
        }
    );
    assert_eq!(
        steps[3],
        &CatalogStep::OfferState {
            subscription: "pro".to_string(),
            base_plan: "monthly".to_string(),
            offer: "trial".to_string(),
            activate: true,
        }
    );
}

#[test]
fn plan_sends_only_the_changed_top_level_field_when_a_listing_title_changes() {
    // Arrange
    let (_dir, local) = catalog_tree(&[(PRO, &pro_file("ACTIVE", "4.99 USD"))]);
    let mut held = held_pro();
    held["listings"][0]["title"] = json!("Old");
    // Act
    let plan = plan_of(&local, holding(held, vec![held_offer("trial")]), false).unwrap();
    // Assert
    assert_eq!(subjects(&plan), [(Action::Update, "subscriptions/pro")]);
    assert_eq!(
        plan.changes[0].fields,
        [field("listings[en-US].title", Some("Old"), Some("Pro"))]
    );
    assert_eq!(steps(&plan).len(), 1);
    let (body, mask) = patched(&plan);
    assert_eq!(mask, Some("listings"));
    assert_eq!(body["listings"][0]["title"], "Pro");
}

#[test]
fn plan_keeps_plays_value_when_the_file_omits_a_key() {
    // Arrange
    let (_dir, local) = catalog_tree(&[(PRO, &pro_file("ACTIVE", "5.99 USD"))]);
    // Act
    let plan = plan_of(
        &local,
        holding(held_pro(), vec![held_offer("trial")]),
        false,
    )
    .unwrap();
    // Assert
    let (body, mask) = patched(&plan);
    assert_eq!(mask, Some("basePlans"));
    let monthly = base_plan(body, "monthly");
    assert_eq!(
        monthly["autoRenewingBasePlanType"]["resubscribeState"],
        "RESUBSCRIBE_STATE_ACTIVE"
    );
    assert_eq!(
        monthly["regionalConfigs"][0]["price"],
        json!({"currencyCode": "USD", "units": "5", "nanos": 990_000_000})
    );
}

#[test]
fn plan_keeps_a_play_only_base_plan_in_the_body_when_prune_is_off() {
    // Arrange
    let (_dir, local) = catalog_tree(&[(PRO, &pro_file("ACTIVE", "5.99 USD"))]);
    let mut held = held_pro();
    let yearly = json!({"basePlanId": "yearly", "state": "ACTIVE"});
    held["basePlans"].as_array_mut().unwrap().push(yearly);
    // Act
    let plan = plan_of(&local, holding(held, vec![held_offer("trial")]), false).unwrap();
    // Assert
    let (body, mask) = patched(&plan);
    assert_eq!(mask, Some("basePlans"));
    let ids: Vec<&Value> = body["basePlans"]
        .as_array()
        .unwrap()
        .iter()
        .map(|plan| &plan["basePlanId"])
        .collect();
    assert_eq!(ids, [&json!("monthly"), &json!("yearly")]);
    assert!(base_plan(body, "yearly").get("state").is_none());
    assert!(
        !steps(&plan)
            .iter()
            .any(|step| matches!(step, CatalogStep::DeleteBasePlan { .. }))
    );
    assert_eq!(
        plan.remote_only,
        [RemoteOnly {
            part: Part::Subscriptions,
            subject: "subscriptions/pro/yearly".to_string(),
        }]
    );
}

#[test]
fn plan_keeps_a_region_the_file_omits_in_the_body_when_a_price_changes() {
    // Arrange
    let (_dir, local) = catalog_tree(&[(PRO, &pro_file("ACTIVE", "5.99 USD"))]);
    let mut held = held_pro();
    let brazil = json!({
        "regionCode": "BR",
        "newSubscriberAvailability": true,
        "price": {"currencyCode": "BRL", "units": "20"}
    });
    held["basePlans"][0]["regionalConfigs"]
        .as_array_mut()
        .unwrap()
        .push(brazil.clone());
    // Act
    let plan = plan_of(&local, holding(held, vec![held_offer("trial")]), false).unwrap();
    // Assert
    let (body, _) = patched(&plan);
    let regions = base_plan(body, "monthly")["regionalConfigs"]
        .as_array()
        .unwrap();
    assert_eq!(regions.len(), 2);
    assert!(regions.contains(&brazil));
    assert_eq!(
        plan.changes[0].fields,
        [field(
            "basePlans[monthly].regionalConfigs[US].price",
            Some("4.99 USD"),
            Some("5.99 USD")
        )]
    );
}

/// `value` with each ID-keyed list in it reversed, at any depth.
fn reversed(value: &mut Value) {
    match value {
        Value::Array(items) => {
            items.reverse();
            items.iter_mut().for_each(reversed);
        }
        Value::Object(map) => map.values_mut().for_each(reversed),
        _ => {}
    }
}

#[test]
fn pull_then_plan_sends_nothing_when_play_holds_defaults_the_file_omits() {
    // Arrange
    let mut held = held_pro();
    held["listings"]
        .as_array_mut()
        .unwrap()
        .push(json!({"languageCode": "de-DE", "title": "Pro", "benefits": ["Keine Werbung"]}));
    held["basePlans"][0]["regionalConfigs"]
        .as_array_mut()
        .unwrap()
        .push(json!({"regionCode": "BR", "newSubscriberAvailability": false, "price": {"currencyCode": "BRL", "units": "20"}}));
    let mut file = from_wire("Subscription", &held);
    let mut offer = from_wire("SubscriptionOffer", &held_offer("trial"));
    for key in ["packageName", "productId", "basePlanId"] {
        file.as_object_mut().unwrap().remove(key);
        offer.as_object_mut().unwrap().remove(key);
    }
    let defaults = file["basePlans"][0]["autoRenewingBasePlanType"]
        .as_object_mut()
        .unwrap();
    defaults.remove("resubscribeState");
    defaults.remove("prorationMode");
    file["basePlans"][0]["regionalConfigs"][1]
        .as_object_mut()
        .unwrap()
        .remove("newSubscriberAvailability");
    file["basePlans"][0]["offers"] = json!([offer]);
    file["regionsVersion"] = json!("2022/02");
    reversed(&mut file["listings"]);
    reversed(&mut file["basePlans"][0]["regionalConfigs"]);
    let text = serde_json::to_string_pretty(&file).unwrap();
    let (_dir, local) = catalog_tree(&[(PRO, &text)]);
    // Act
    let plan = plan_of(&local, holding(held, vec![held_offer("trial")]), true).unwrap();
    // Assert
    assert!(plan.changes.is_empty(), "{:?}", plan.changes);
    assert!(plan.steps.is_empty());
    assert!(plan.remote_only.is_empty());
    assert!(local.subscriptions["pro"].offers["monthly"].len() == 1);
}

#[test]
fn plan_compares_money_by_value_when_play_sends_units_only() {
    // Arrange
    let (_dir, local) = catalog_tree(&[(PRO, &pro_file("ACTIVE", "5 USD"))]);
    let with_price = |price: Value| {
        let mut held = held_pro();
        held["basePlans"][0]["regionalConfigs"][0]["price"] = price;
        holding(held, vec![held_offer("trial")])
    };
    // Act
    let units_only = plan_of(
        &local,
        with_price(json!({"currencyCode": "USD", "units": "5"})),
        false,
    )
    .unwrap();
    let zero_nanos = plan_of(
        &local,
        with_price(json!({"currencyCode": "USD", "units": "5", "nanos": 0})),
        false,
    )
    .unwrap();
    // Assert
    assert!(units_only.changes.is_empty(), "{:?}", units_only.changes);
    assert!(units_only.steps.is_empty());
    assert!(zero_nanos.changes.is_empty(), "{:?}", zero_nanos.changes);
    assert_eq!(local.subscriptions.len(), 1);
}

#[test]
fn plan_deletes_nothing_under_prune_when_the_catalog_files_were_not_loaded() {
    // Arrange
    let pro = pro_file("ACTIVE", "4.99 USD");
    let (_dir, local) = tree(&[(PRO, pro.as_bytes())]);
    // Act
    let plan = plan_of(&local, holding(held_pro(), vec![held_offer("trial")]), true).unwrap();
    // Assert
    assert!(steps(&plan).is_empty(), "{:?}", steps(&plan));
    assert!(plan.changes.is_empty() && plan.remote_only.is_empty());
}

#[test]
fn plan_counts_a_deactivation_when_a_base_plan_goes_inactive() {
    // Arrange
    let (_dir, local) = catalog_tree(&[(PRO, &pro_file("INACTIVE", "4.99 USD"))]);
    // Act
    let plan = plan_of(
        &local,
        holding(held_pro(), vec![held_offer("trial")]),
        false,
    )
    .unwrap();
    // Assert
    assert_eq!(plan.deactivations(), 1);
    assert_eq!(subjects(&plan), [(Action::Update, "subscriptions/pro")]);
    assert_eq!(
        plan.changes[0].fields,
        [field(
            "basePlans[monthly].state",
            Some("ACTIVE"),
            Some("INACTIVE")
        )]
    );
    assert_eq!(
        steps(&plan),
        [&CatalogStep::BasePlanState {
            subscription: "pro".to_string(),
            base_plan: "monthly".to_string(),
            activate: false,
        }]
    );
}

#[test]
fn plan_lists_a_play_only_offer_as_remote_only_when_prune_is_off() {
    // Arrange
    let (_dir, local) = catalog_tree(&[(PRO, &pro_file("ACTIVE", "4.99 USD"))]);
    let offers = vec![held_offer("trial"), held_offer("intro")];
    // Act
    let kept = plan_of(&local, holding(held_pro(), offers.clone()), false).unwrap();
    let pruned = plan_of(&local, holding(held_pro(), offers), true).unwrap();
    // Assert
    assert_eq!(
        kept.remote_only,
        [RemoteOnly {
            part: Part::Subscriptions,
            subject: "subscriptions/pro/monthly/intro".to_string(),
        }]
    );
    assert!(kept.changes.is_empty());
    assert!(pruned.remote_only.is_empty());
    assert_eq!(
        subjects(&pruned),
        [(Action::Delete, "subscriptions/pro/monthly/intro")]
    );
    assert_eq!(pruned.deletions(), 1);
    assert_eq!(
        steps(&pruned),
        [&CatalogStep::DeleteOffer {
            subscription: "pro".to_string(),
            base_plan: "monthly".to_string(),
            offer: "intro".to_string(),
        }]
    );
}

const COINS: &str = r#"regionsVersion: "2022/02"
listings:
  - languageCode: en-US
    title: Coins
purchaseOptions:
  - purchaseOptionId: buy
    state: ACTIVE
    buyOption:
      legacyCompatible: true
    regionalPricingAndAvailabilityConfigs:
      - regionCode: US
        price: 0.99 USD
        availability: AVAILABLE
"#;

fn held_coins(title: &str) -> Value {
    json!({
        "packageName": PACKAGE,
        "productId": "coins",
        "regionsVersion": {"version": "2022/02"},
        "listings": [{"languageCode": "en-US", "title": title}],
        "purchaseOptions": [{
            "purchaseOptionId": "buy",
            "state": "ACTIVE",
            "buyOption": {"legacyCompatible": true, "multiQuantityEnabled": false},
            "regionalPricingAndAvailabilityConfigs": [{
                "regionCode": "US",
                "price": {"currencyCode": "USD", "units": "0", "nanos": 990_000_000},
                "availability": "AVAILABLE"
            }]
        }]
    })
}

#[test]
fn plan_notes_the_one_time_products_api_when_it_updates_a_product() {
    // Arrange
    let (_dir, local) = catalog_tree(&[("products/coins.yml", COINS)]);
    let mut catalog = Catalog::default();
    catalog
        .products
        .insert("coins".to_string(), held_coins("Old coins"));
    // Act
    let plan = plan_of(&local, catalog, false).unwrap();
    // Assert
    assert_eq!(
        plan.notes,
        [
            "one-time products are sent through Google's new one-time products API; a product it changes can no longer be managed through the older inappproducts API"
        ]
    );
    assert_eq!(subjects(&plan), [(Action::Update, "products/coins")]);
    let CatalogStep::PatchProduct { body, mask, .. } = steps(&plan)[0] else {
        panic!("{:?}", steps(&plan));
    };
    assert_eq!(mask.as_deref(), Some("listings"));
    assert!(body.get("regionsVersion").is_none());
    assert!(body["purchaseOptions"][0].get("state").is_none());
}

#[test]
fn plan_notes_nothing_when_it_creates_a_product() {
    // Arrange
    let (_dir, local) = catalog_tree(&[("products/coins.yml", COINS)]);
    // Act
    let plan = plan_of(&local, Catalog::default(), false).unwrap();
    // Assert
    assert!(plan.notes.is_empty());
    assert_eq!(subjects(&plan), [(Action::Create, "products/coins")]);
    assert_eq!(
        steps(&plan)[1],
        &CatalogStep::ProductStates {
            id: "coins".to_string(),
            activate: vec!["buy".to_string()],
            deactivate: Vec::new(),
        }
    );
}

#[test]
fn plan_is_exit_20_when_a_file_says_draft_and_play_holds_active() {
    // Arrange
    let (_dir, local) = catalog_tree(&[(PRO, &pro_file("DRAFT", "4.99 USD"))]);
    // Act
    let error = plan_of(
        &local,
        holding(held_pro(), vec![held_offer("trial")]),
        false,
    )
    .unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[listing] play/subscriptions/pro.yml: basePlans[monthly].state DRAFT cannot be set: Play holds ACTIVE — write ACTIVE or INACTIVE"
    );
    assert_eq!(error.exit_code(), 20);
}

#[test]
fn plan_is_exit_20_when_a_file_says_inactive_published_and_play_holds_active() {
    // Arrange
    let text = COINS.replace("state: ACTIVE", "state: INACTIVE_PUBLISHED");
    let (_dir, local) = catalog_tree(&[("products/coins.yml", &text)]);
    let mut catalog = Catalog::default();
    catalog
        .products
        .insert("coins".to_string(), held_coins("Coins"));
    // Act
    let error = plan_of(&local, catalog, false).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[listing] play/products/coins.yml: purchaseOptions[buy].state INACTIVE_PUBLISHED cannot be set: Play holds ACTIVE — write ACTIVE or INACTIVE"
    );
    assert_eq!(error.exit_code(), 20);
}

#[test]
fn plan_keeps_a_new_base_plan_a_draft_when_its_file_says_inactive() {
    // Arrange
    let (_dir, local) = catalog_tree(&[(PRO, &pro_file("INACTIVE", "4.99 USD"))]);
    // Act
    let plan = plan_of(&local, Catalog::default(), false).unwrap();
    // Assert
    assert_eq!(plan.deactivations(), 0);
    assert!(
        !steps(&plan)
            .iter()
            .any(|step| matches!(step, CatalogStep::BasePlanState { .. })),
        "{:?}",
        steps(&plan)
    );
    assert!(
        !plan.changes[0]
            .fields
            .iter()
            .any(|field| field.name == "basePlans[monthly].state")
    );
    assert_eq!(steps(&plan).len(), 3);
}

#[test]
fn plan_sends_nothing_when_a_file_says_inactive_and_play_holds_a_draft() {
    // Arrange
    let (_dir, local) = catalog_tree(&[(PRO, &pro_file("INACTIVE", "4.99 USD"))]);
    let mut held = held_pro();
    held["basePlans"][0]["state"] = json!("DRAFT");
    // Act
    let plan = plan_of(&local, holding(held, vec![held_offer("trial")]), false).unwrap();
    // Assert
    assert!(plan.changes.is_empty(), "{:?}", plan.changes);
    assert!(plan.steps.is_empty());
    assert_eq!(plan.deactivations(), 0);
}

#[test]
fn plan_sends_nothing_when_a_file_says_inactive_and_play_holds_inactive_published() {
    // Arrange
    let text = COINS.replace("state: ACTIVE", "state: INACTIVE");
    let (_dir, local) = catalog_tree(&[("products/coins.yml", &text)]);
    let mut held = held_coins("Coins");
    held["purchaseOptions"][0]["state"] = json!("INACTIVE_PUBLISHED");
    let mut catalog = Catalog::default();
    catalog.products.insert("coins".to_string(), held);
    // Act
    let plan = plan_of(&local, catalog, false).unwrap();
    // Assert
    assert!(plan.changes.is_empty(), "{:?}", plan.changes);
    assert!(plan.steps.is_empty());
    assert_eq!(plan.deactivations(), 0);
}

#[test]
fn pull_then_plan_sends_nothing_when_a_product_was_just_pulled() {
    // Arrange
    let mut held = held_coins("Coins");
    held["purchaseOptions"][0]["regionalPricingAndAvailabilityConfigs"]
        .as_array_mut()
        .unwrap()
        .push(json!({"regionCode": "BR", "price": {"currencyCode": "BRL", "units": "5"}, "availability": "AVAILABLE"}));
    let mut file = from_wire("OneTimeProduct", &held);
    for key in ["packageName", "productId", "regionsVersion"] {
        file.as_object_mut().unwrap().remove(key);
    }
    file["purchaseOptions"][0]["buyOption"]
        .as_object_mut()
        .unwrap()
        .remove("multiQuantityEnabled");
    file["regionsVersion"] = json!("2022/02");
    reversed(&mut file["purchaseOptions"][0]["regionalPricingAndAvailabilityConfigs"]);
    let text = serde_json::to_string_pretty(&file).unwrap();
    let (_dir, local) = catalog_tree(&[("products/coins.yml", &text)]);
    let mut catalog = Catalog::default();
    catalog.products.insert("coins".to_string(), held);
    // Act
    let plan = plan_of(&local, catalog, true).unwrap();
    // Assert
    assert!(plan.changes.is_empty(), "{:?}", plan.changes);
    assert!(plan.steps.is_empty());
    assert!(plan.notes.is_empty());
    assert_eq!(local.products.len(), 1);
}

#[test]
fn plan_keeps_a_tax_region_the_file_omits_in_the_body_when_another_changes() {
    // Arrange
    let text = format!(
        "{COINS}taxAndComplianceSettings:\n  regionalTaxConfigs:\n    - regionCode: US\n      eligibleForStreamingServiceTaxRate: true\n"
    );
    let (_dir, local) = catalog_tree(&[("products/coins.yml", &text)]);
    let mut held = held_coins("Coins");
    let brazil = json!({"regionCode": "BR", "eligibleForStreamingServiceTaxRate": false});
    held["taxAndComplianceSettings"] = json!({"regionalTaxConfigs": [
        {"regionCode": "US", "eligibleForStreamingServiceTaxRate": false},
        brazil.clone()
    ]});
    let mut catalog = Catalog::default();
    catalog.products.insert("coins".to_string(), held);
    // Act
    let plan = plan_of(&local, catalog, false).unwrap();
    // Assert
    let CatalogStep::PatchProduct { body, mask, .. } = steps(&plan)[0] else {
        panic!("{:?}", steps(&plan));
    };
    assert_eq!(mask.as_deref(), Some("taxAndComplianceSettings"));
    let regions = body["taxAndComplianceSettings"]["regionalTaxConfigs"]
        .as_array()
        .unwrap();
    assert_eq!(regions.len(), 2);
    assert!(regions.contains(&brazil));
}

/// [`pro_file`] with `monthly`'s offers written as `offers` (`None`: no key).
fn pro_with_offers(offers: Option<&str>) -> String {
    let full = pro_file("ACTIVE", "4.99 USD");
    let head = &full[..full.find("    offers:").unwrap()];
    match offers {
        Some(offers) => format!("{head}    offers: {offers}\n"),
        None => head.to_string(),
    }
}

#[test]
fn plan_keeps_plays_offers_when_a_base_plan_has_no_offers_key() {
    // Arrange
    let (_dir, local) = catalog_tree(&[(PRO, &pro_with_offers(None))]);
    let offers = vec![held_offer("trial"), held_offer("intro")];
    // Act
    let plan = plan_of(&local, holding(held_pro(), offers), true).unwrap();
    // Assert
    assert!(plan.changes.is_empty(), "{:?}", plan.changes);
    assert!(plan.remote_only.is_empty(), "{:?}", plan.remote_only);
    assert!(plan.steps.is_empty());
    assert_eq!(local.subscriptions.len(), 1);
}

#[test]
fn plan_lists_plays_offers_as_remote_only_when_offers_is_empty() {
    // Arrange
    let (_dir, local) = catalog_tree(&[(PRO, &pro_with_offers(Some("[]")))]);
    let offers = vec![held_offer("trial")];
    // Act
    let kept = plan_of(&local, holding(held_pro(), offers.clone()), false).unwrap();
    let pruned = plan_of(&local, holding(held_pro(), offers), true).unwrap();
    // Assert
    assert_eq!(
        kept.remote_only,
        [RemoteOnly {
            part: Part::Subscriptions,
            subject: "subscriptions/pro/monthly/trial".to_string(),
        }]
    );
    assert_eq!(
        steps(&pruned),
        [&CatalogStep::DeleteOffer {
            subscription: "pro".to_string(),
            base_plan: "monthly".to_string(),
            offer: "trial".to_string(),
        }]
    );
}

#[test]
fn plan_keeps_plays_base_plans_when_a_file_has_no_base_plans_key() {
    // Arrange
    let text = "regionsVersion: \"2022/02\"\nlistings:\n  - languageCode: en-US\n    title: Pro\n";
    let (_dir, local) = catalog_tree(&[(PRO, text)]);
    // Act
    let plan = plan_of(&local, holding(held_pro(), vec![held_offer("trial")]), true).unwrap();
    // Assert
    assert!(plan.changes.is_empty(), "{:?}", plan.changes);
    assert!(plan.remote_only.is_empty(), "{:?}", plan.remote_only);
    assert!(plan.steps.is_empty());
}

/// A short name of a catalog step, for D7's order.
fn step_name(step: &CatalogStep) -> String {
    match step {
        CatalogStep::PatchProduct { id, .. } => format!("patch product {id}"),
        CatalogStep::ProductStates { id, .. } => format!("states of product {id}"),
        CatalogStep::PatchSubscription { id, .. } => format!("patch {id}"),
        CatalogStep::PatchOffer { offer, .. } => format!("patch offer {offer}"),
        CatalogStep::BasePlanState {
            base_plan,
            activate,
            ..
        } => format!("{} {base_plan}", if *activate { "on" } else { "off" }),
        CatalogStep::OfferState {
            offer, activate, ..
        } => format!("{} {offer}", if *activate { "on" } else { "off" }),
        CatalogStep::DeleteOffer { offer, .. } => format!("delete offer {offer}"),
        CatalogStep::DeleteBasePlan { base_plan, .. } => format!("delete base plan {base_plan}"),
        CatalogStep::DeleteSubscription { id } => format!("delete subscription {id}"),
        CatalogStep::DeleteProduct { id } => format!("delete product {id}"),
    }
}

#[test]
fn plan_orders_states_and_deletions_as_d7_says_when_prune_mixes_them() {
    // Arrange
    let yearly = |state: &str| {
        json!({
            "basePlanId": "yearly",
            "state": state,
            "autoRenewingBasePlanType": {"billingPeriodDuration": "P1Y"},
            "regionalConfigs": [{
                "regionCode": "US",
                "newSubscriberAvailability": true,
                "price": {"currencyCode": "USD", "units": "40"}
            }]
        })
    };
    let mut held = held_pro();
    held["basePlans"][0]["state"] = json!("DRAFT");
    held["basePlans"].as_array_mut().unwrap().extend([
        yearly("ACTIVE"),
        json!({"basePlanId": "old", "state": "ACTIVE"}),
    ]);
    let mut trial = held_offer("trial");
    trial["state"] = json!("DRAFT");
    let mut promo = held_offer("promo");
    promo["basePlanId"] = json!("yearly");
    let mut catalog = holding(held, vec![trial, held_offer("stale")]);
    catalog
        .offers
        .insert(("pro".to_string(), "yearly".to_string()), vec![promo]);
    catalog
        .subscriptions
        .insert("legacy".to_string(), json!({"productId": "legacy"}));
    catalog
        .products
        .insert("gone".to_string(), json!({"productId": "gone"}));
    let file = format!(
        "{}  - basePlanId: yearly\n    state: INACTIVE\n    autoRenewingBasePlanType:\n      \
         billingPeriodDuration: P1Y\n    regionalConfigs:\n      - regionCode: US\n        \
         newSubscriberAvailability: true\n        price: 40 USD\n    offers:\n      - offerId: \
         promo\n        state: INACTIVE\n        phases:\n          - duration: P7D\n            \
         recurrenceCount: 1\n            regionalConfigs:\n              - regionCode: US\n                \
         free: {{}}\n        regionalConfigs:\n          - regionCode: US\n            \
         newSubscriberAvailability: true\n",
        pro_file("ACTIVE", "4.99 USD")
    );
    let (_dir, local) = catalog_tree(&[(PRO, &file), ("products/.keep", "")]);
    // Act
    let plan = plan_of(&local, catalog, true).unwrap();
    // Assert
    let names: Vec<String> = steps(&plan).into_iter().map(step_name).collect();
    assert_eq!(
        names,
        [
            "on monthly",
            "on trial",
            "off promo",
            "off yearly",
            "delete offer stale",
            "delete base plan old",
            "delete subscription legacy",
            "delete product gone",
        ],
        "{names:?}"
    );
    assert_eq!(plan.deactivations(), 2);
}
