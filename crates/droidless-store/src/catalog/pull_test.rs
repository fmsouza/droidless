use std::path::Path;
use std::sync::Arc;

use droidless_http::testing::ScriptedTransport;
use serde_json::{Value, json};

use crate::fixture_test::{
    PACKAGE, get, held_offer, held_pro, image_lists, options, parts, paths, play_over, pulled, put,
    scratch, script, yes,
};
use crate::plan::Action;
use crate::pull::PullItem;

const CONVERTED: &str =
    "Post /androidpublisher/v3/applications/com.example.app/pricing:convertRegionPrices";
const LIST_SUBSCRIPTIONS: &str =
    "Get /androidpublisher/v3/applications/com.example.app/subscriptions";
const LIST_PRODUCTS: &str = "Get /androidpublisher/v3/applications/com.example.app/oneTimeProducts";

/// Every request to the Play API so far, as `<Method> <path>`.
fn api_calls(transport: &ScriptedTransport) -> Vec<String> {
    transport
        .sent()
        .iter()
        .filter(|request| request.url.path().starts_with("/androidpublisher"))
        .map(|request| format!("{:?} {}", request.method, request.url.path()))
        .collect()
}

/// The answers of the catalog's read: the subscriptions, then each one's offers.
fn script_subscriptions(transport: &ScriptedTransport, held: &[(Value, Vec<Value>)]) {
    let subscriptions: Vec<Value> = held.iter().map(|(sub, _)| sub.clone()).collect();
    transport.then_json(200, json!({"subscriptions": subscriptions}));
    for (_, offers) in held {
        transport.then_json(200, json!({"subscriptionOffers": offers}));
    }
}

fn script_products(transport: &ScriptedTransport, products: &[Value]) {
    transport.then_json(200, json!({"oneTimeProducts": products}));
}

fn script_conversion(transport: &ScriptedTransport) {
    transport.then_json(
        200,
        json!({"regionVersion": {"version": "2022/02"}, "convertedRegionPrices": {}}),
    );
}

fn held_product(id: &str) -> Value {
    json!({
        "packageName": PACKAGE,
        "productId": id,
        "listings": [{"languageCode": "en-US", "title": "Coins"}],
        "regionsVersion": {"version": "2021/11"},
        "purchaseOptions": [{
            "purchaseOptionId": "buy",
            "state": "ACTIVE",
            "buyOption": {"legacyCompatible": true},
            "regionalPricingAndAvailabilityConfigs": [{
                "regionCode": "US",
                "availability": "AVAILABLE",
                "price": {"currencyCode": "USD", "nanos": 990_000_000}
            }]
        }]
    })
}

fn text(root: &Path, name: &str) -> String {
    String::from_utf8(get(root, name)).unwrap()
}

#[test]
fn pull_writes_a_subscription_file_with_nested_offers_when_play_has_one() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_subscriptions(&transport, &[(held_pro(), vec![held_offer("trial")])]);
    script_conversion(&transport);
    // Act
    let result = pulled(&play, &root, &options(&["subscriptions"], false), &mut yes).unwrap();
    // Assert
    assert!(result.changed);
    assert_eq!(
        paths(&result.plan),
        vec![("play/subscriptions/pro.yml", Action::Create)]
    );
    let file = text(&root, "subscriptions/pro.yml");
    assert!(file.starts_with("regionsVersion: 2022/02\n"), "{file}");
    assert!(file.contains("price: 4.99 USD"), "{file}");
    assert!(file.contains("offers:"), "{file}");
    assert!(file.contains("offerId: trial"), "{file}");
    assert!(!file.contains("packageName"), "{file}");
    assert!(!file.contains("productId"), "{file}");
    let local = droidless_manifest::load_for(&root, &parts(&["subscriptions"]))
        .unwrap()
        .unwrap();
    let read = &local.subscriptions["pro"];
    assert_eq!(read.offers["monthly"].len(), 1);
    assert_eq!(read.regions_version.as_deref(), Some("2022/02"));
}

#[test]
fn pull_asks_one_conversion_when_a_subscription_file_needs_a_regions_version() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let mut second = held_pro();
    second["productId"] = json!("team");
    script_subscriptions(
        &transport,
        &[
            (held_pro(), vec![held_offer("trial")]),
            (second, Vec::new()),
        ],
    );
    script_conversion(&transport);
    // Act
    pulled(&play, &root, &options(&["subscriptions"], false), &mut yes).unwrap();
    // Assert
    let calls = api_calls(&transport);
    assert_eq!(calls.iter().filter(|call| *call == CONVERTED).count(), 1);
    assert!(text(&root, "subscriptions/pro.yml").contains("regionsVersion: 2022/02"));
    assert!(text(&root, "subscriptions/team.yml").contains("regionsVersion: 2022/02"));
    let sent = transport
        .sent()
        .into_iter()
        .find(|request| request.url.path().ends_with(":convertRegionPrices"))
        .unwrap();
    let droidless_http::Body::Json(body) = sent.body else {
        panic!("no JSON body");
    };
    assert_eq!(body["price"], json!({"currencyCode": "USD", "units": "1"}));
}

#[test]
fn pull_keeps_the_old_regions_version_when_the_file_has_one() {
    // Arrange
    let (_dir, root) = scratch();
    put(
        &root,
        "subscriptions/pro.yml",
        b"regionsVersion: \"2020/01\"\nlistings: []\n",
    );
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_subscriptions(&transport, &[(held_pro(), vec![held_offer("trial")])]);
    // Act
    let result = pulled(&play, &root, &options(&["subscriptions"], false), &mut yes).unwrap();
    // Assert
    assert_eq!(
        paths(&result.plan),
        vec![("play/subscriptions/pro.yml", Action::Update)]
    );
    assert!(text(&root, "subscriptions/pro.yml").starts_with("regionsVersion: 2020/01\n"));
    assert!(!api_calls(&transport).contains(&CONVERTED.to_string()));
}

#[test]
fn pull_takes_the_regions_version_of_a_product_from_play_when_the_file_has_none() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_products(&transport, &[held_product("coins")]);
    // Act
    pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    // Assert
    let file = text(&root, "products/coins.yml");
    assert!(file.starts_with("regionsVersion: 2021/11\n"), "{file}");
    assert!(file.contains("price: 0.99 USD"), "{file}");
    assert!(!file.contains("packageName"), "{file}");
    assert_eq!(api_calls(&transport), vec![LIST_PRODUCTS.to_string()]);
}

#[test]
fn pull_carries_the_old_file_when_play_matches_it() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_products(&transport, &[held_product("coins")]);
    pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    let mine = format!("# mine\n{}", text(&root, "products/coins.yml"));
    put(&root, "products/coins.yml", mine.as_bytes());
    script_products(&transport, &[held_product("coins")]);
    // Act
    let result = pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    // Assert
    assert!(result.plan.items.is_empty());
    assert!(!result.changed);
    assert_eq!(get(&root, "products/coins.yml"), mine.as_bytes());
}

#[test]
fn pull_carries_the_old_file_byte_for_byte_when_another_file_changes() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_products(&transport, &[held_product("coins"), held_product("gems")]);
    pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    let mine = format!("# mine\n{}", text(&root, "products/coins.yml"));
    put(&root, "products/coins.yml", mine.as_bytes());
    let mut changed = held_product("gems");
    changed["listings"][0]["title"] = json!("Gems");
    script_products(&transport, &[held_product("coins"), changed]);
    // Act
    let result = pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    // Assert
    assert_eq!(
        paths(&result.plan),
        vec![("play/products/gems.yml", Action::Update)]
    );
    assert_eq!(get(&root, "products/coins.yml"), mine.as_bytes());
    assert!(text(&root, "products/gems.yml").contains("title: Gems"));
}

#[test]
fn pull_deletes_a_product_file_when_play_no_longer_has_it() {
    // Arrange
    let (_dir, root) = scratch();
    put(&root, "products/gone.yml", b"regionsVersion: \"2021/11\"\n");
    put(&root, "products/README.md", b"mine");
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_products(&transport, &[]);
    let mut seen: Vec<String> = Vec::new();
    let mut approve = |lost: &[&PullItem]| {
        seen.extend(lost.iter().map(|item| item.path.clone()));
        Ok(true)
    };
    // Act
    let result = pulled(&play, &root, &options(&["products"], false), &mut approve).unwrap();
    // Assert
    assert_eq!(seen, vec!["play/products/gone.yml".to_string()]);
    assert_eq!(
        paths(&result.plan),
        vec![("play/products/gone.yml", Action::Delete)]
    );
    assert!(!root.join("products").join("gone.yml").exists());
    assert_eq!(get(&root, "products/README.md"), b"mine");
}

#[test]
fn pull_keeps_a_product_file_when_the_deletion_is_declined() {
    // Arrange
    let (_dir, root) = scratch();
    put(&root, "products/gone.yml", b"regionsVersion: \"2021/11\"\n");
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_products(&transport, &[]);
    let mut no = |_lost: &[&PullItem]| Ok(false);
    // Act
    let result = pulled(&play, &root, &options(&["products"], false), &mut no).unwrap();
    // Assert
    assert!(result.declined);
    assert_eq!(
        get(&root, "products/gone.yml"),
        b"regionsVersion: \"2021/11\"\n"
    );
}

#[test]
fn pull_skips_an_id_that_cannot_name_a_file_when_play_sends_one() {
    // Arrange
    let (dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_products(&transport, &[held_product("../x"), held_product("coins")]);
    // Act
    let result = pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    // Assert
    assert_eq!(
        result.plan.warnings,
        vec![
            "Play holds the one-time product ../x, which droidless cannot name a file after; it was not pulled"
                .to_string()
        ]
    );
    assert_eq!(
        paths(&result.plan),
        vec![("play/products/coins.yml", Action::Create)]
    );
    assert!(!dir.path().join("x.yml").exists());
    assert!(!root.join("x.yml").exists());
    let written: Vec<_> = std::fs::read_dir(root.join("products"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(written, vec!["coins.yml"]);
}

#[test]
fn pull_skips_a_subscription_id_longer_than_forty_characters_when_play_sends_one() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let mut long = held_pro();
    long["productId"] = json!("a".repeat(41));
    script_subscriptions(&transport, &[(long, Vec::new())]);
    // Act
    let result = pulled(&play, &root, &options(&["subscriptions"], false), &mut yes).unwrap();
    // Assert
    assert_eq!(result.plan.warnings.len(), 1);
    assert!(result.plan.warnings[0].starts_with("Play holds the subscription aaaa"));
    assert!(result.plan.items.is_empty());
    assert!(!root.join("subscriptions").exists());
    assert!(!api_calls(&transport).contains(&CONVERTED.to_string()));
}

#[test]
fn pull_reads_no_catalog_when_neither_named_nor_present() {
    // Arrange
    let (_dir, root) = scratch();
    put(&root, "listings/en-US/title.txt", b"Old\n");
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script(&transport, "New", &image_lists(&[], &[]));
    // Act
    let result = pulled(&play, &root, &options(&[], false), &mut yes).unwrap();
    // Assert
    assert!(result.changed);
    let calls = api_calls(&transport);
    assert!(
        calls
            .iter()
            .all(|call| !call.contains("subscriptions") && !call.contains("oneTimeProducts")),
        "{calls:?}"
    );
    assert!(!root.join("products").exists());
    assert!(!root.join("subscriptions").exists());
}

#[test]
fn pull_reads_the_catalog_when_its_directory_exists_and_nothing_is_named() {
    // Arrange
    let (_dir, root) = scratch();
    put(&root, "products/README.md", b"mine");
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script(&transport, "New", &image_lists(&[], &[]));
    script_products(&transport, &[held_product("coins")]);
    // Act
    let result = pulled(&play, &root, &options(&[], false), &mut yes).unwrap();
    // Assert
    assert!(result.changed);
    assert!(api_calls(&transport).contains(&LIST_PRODUCTS.to_string()));
    assert!(!api_calls(&transport).contains(&LIST_SUBSCRIPTIONS.to_string()));
    assert!(root.join("products").join("coins.yml").is_file());
}

#[test]
fn pull_leaves_the_catalog_files_as_they_were_when_only_text_is_asked() {
    // Arrange
    let (_dir, root) = scratch();
    put(&root, "listings/en-US/title.txt", b"Old\n");
    put(&root, "products/gone.yml", b"not: [valid yaml");
    put(&root, "subscriptions/pro.yml", b"# mine\nlistings: []\n");
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script(&transport, "New", &[]);
    // Act
    let result = pulled(&play, &root, &options(&["text"], false), &mut yes).unwrap();
    // Assert
    assert!(result.changed);
    assert_eq!(get(&root, "products/gone.yml"), b"not: [valid yaml");
    assert_eq!(
        get(&root, "subscriptions/pro.yml"),
        b"# mine\nlistings: []\n"
    );
    assert_eq!(api_calls(&transport).len(), 4);
}

#[test]
fn pull_leaves_the_other_catalog_part_alone_when_only_one_is_asked() {
    // Arrange
    let (_dir, root) = scratch();
    put(&root, "subscriptions/pro.yml", b"# mine\nlistings: []\n");
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_products(&transport, &[held_product("coins")]);
    // Act
    pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    // Assert
    assert_eq!(
        get(&root, "subscriptions/pro.yml"),
        b"# mine\nlistings: []\n"
    );
    assert!(root.join("products").join("coins.yml").is_file());
}

#[test]
fn pull_writes_an_empty_offers_list_when_a_base_plan_holds_none() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_subscriptions(&transport, &[(held_pro(), Vec::new())]);
    script_conversion(&transport);
    // Act
    pulled(&play, &root, &options(&["subscriptions"], false), &mut yes).unwrap();
    // Assert
    assert!(text(&root, "subscriptions/pro.yml").contains("offers: []"));
    let local = droidless_manifest::load_for(&root, &parts(&["subscriptions"]))
        .unwrap()
        .unwrap();
    assert_eq!(
        local.subscriptions["pro"].offers["monthly"],
        Vec::<Value>::new()
    );
}

#[test]
fn pull_skips_an_item_whose_file_would_be_over_one_mib_when_play_sends_it() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let mut big = held_product("coins");
    big["listings"][0]["title"] = json!("x".repeat(1_100_000));
    script_products(&transport, &[big]);
    // Act
    let result = pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    // Assert
    assert_eq!(result.plan.warnings.len(), 1);
    assert!(
        result.plan.warnings[0].contains("coins"),
        "{:?}",
        result.plan.warnings
    );
    assert!(result.plan.items.is_empty());
}

#[test]
fn pull_then_plan_sends_nothing_when_a_pulled_catalog_meets_the_same_play_answer() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let mut cheap = held_pro();
    cheap["productId"] = json!("cheap");
    cheap["basePlans"][0]["regionalConfigs"][0]["price"] =
        json!({"currencyCode": "USD", "nanos": 990_000_000});
    cheap["basePlans"][0]["regionalConfigs"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "regionCode": "JP",
            "newSubscriberAvailability": true,
            "price": {"currencyCode": "JPY", "units": "500"}
        }));
    // Play lists the offers of the subscriptions in the order of their IDs.
    let subscriptions = vec![(cheap, Vec::new()), (held_pro(), vec![held_offer("trial")])];
    let products = vec![held_product("coins")];
    script_products(&transport, &products);
    script_subscriptions(&transport, &subscriptions);
    script_conversion(&transport);
    pulled(
        &play,
        &root,
        &options(&["products", "subscriptions"], false),
        &mut yes,
    )
    .unwrap();
    let local = droidless_manifest::load_for(&root, &parts(&["products", "subscriptions"]))
        .unwrap()
        .unwrap();
    let mut catalog = crate::Catalog::default();
    for product in &products {
        catalog.products.insert(
            product["productId"].as_str().unwrap().to_string(),
            product.clone(),
        );
    }
    for (sub, offers) in &subscriptions {
        let id = sub["productId"].as_str().unwrap().to_string();
        catalog.subscriptions.insert(id.clone(), sub.clone());
        if !offers.is_empty() {
            catalog
                .offers
                .insert((id, "monthly".to_string()), offers.clone());
        }
    }
    let mut planned = crate::StorePlan::new(PACKAGE);
    // Act
    crate::catalog::plan_catalog(
        &local,
        &catalog,
        &crate::PlanOptions {
            parts: parts(&["products", "subscriptions"]),
            prune: true,
        },
        &mut planned,
    )
    .unwrap();
    // Assert
    assert!(planned.steps.is_empty(), "{:?}", planned.steps);
    assert!(planned.changes.is_empty(), "{:?}", planned.changes);
    assert!(text(&root, "subscriptions/cheap.yml").contains("price: 0.99 USD"));
}

#[test]
fn pull_leaves_out_a_field_the_pin_lacks_when_play_sends_one_and_push_then_sends_nothing() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let mut pro = held_pro();
    pro["newTopField"] = json!({"a": 1});
    pro["basePlans"][0]["newPlanField"] = json!("x");
    let mut coins = held_product("coins");
    coins["purchaseOptions"][0]["newOptionField"] = json!(true);
    script_products(&transport, &[coins.clone()]);
    script_subscriptions(&transport, &[(pro.clone(), vec![held_offer("trial")])]);
    script_conversion(&transport);
    let both = parts(&["products", "subscriptions"]);
    // Act
    let result = pulled(
        &play,
        &root,
        &options(&["products", "subscriptions"], false),
        &mut yes,
    )
    .unwrap();
    // Assert
    let file = text(&root, "subscriptions/pro.yml");
    assert!(
        !file.contains("newTopField") && !file.contains("newPlanField"),
        "{file}"
    );
    assert!(!text(&root, "products/coins.yml").contains("newOptionField"));
    assert_eq!(
        result.plan.warnings,
        vec![
            "Play's one-time product coins has fields droidless does not know (purchaseOptions[].newOptionField); they were not pulled — run droidless live-check".to_string(),
            "Play's subscription pro has fields droidless does not know (basePlans[].newPlanField, newTopField); they were not pulled — run droidless live-check".to_string(),
        ]
    );
    let local = droidless_manifest::load_for(&root, &both).unwrap().unwrap();
    assert!(crate::catalog_findings(&local, &both).is_empty());
    let mut catalog = crate::Catalog::default();
    catalog.products.insert("coins".to_string(), coins);
    catalog.subscriptions.insert("pro".to_string(), pro);
    catalog.offers.insert(
        ("pro".to_string(), "monthly".to_string()),
        vec![held_offer("trial")],
    );
    let mut planned = crate::StorePlan::new(PACKAGE);
    crate::catalog::plan_catalog(
        &local,
        &catalog,
        &crate::PlanOptions {
            parts: both,
            prune: true,
        },
        &mut planned,
    )
    .unwrap();
    assert!(planned.steps.is_empty(), "{:?}", planned.steps);
}

#[test]
fn pull_carries_the_old_file_when_play_differs_only_in_array_order() {
    // Arrange
    let (_dir, root) = scratch();
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    let mut two = held_product("coins");
    two["listings"] = json!([
        {"languageCode": "en-US", "title": "Coins"},
        {"languageCode": "fr-FR", "title": "Pieces"}
    ]);
    script_products(&transport, &[two.clone()]);
    pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    let before = get(&root, "products/coins.yml");
    two["listings"].as_array_mut().unwrap().reverse();
    script_products(&transport, &[two]);
    // Act
    let result = pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    // Assert
    assert!(result.plan.items.is_empty());
    assert!(!result.changed);
    assert_eq!(get(&root, "products/coins.yml"), before);
}

#[test]
fn pull_keeps_a_yaml_file_and_a_nested_file_when_the_part_is_read() {
    // Arrange
    let (_dir, root) = scratch();
    put(&root, "products/a.yaml", b"mine: 1\n");
    put(&root, "products/sub/x.yml", b"mine: 2\n");
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script_products(&transport, &[held_product("coins")]);
    // Act
    let result = pulled(&play, &root, &options(&["products"], false), &mut yes).unwrap();
    // Assert
    assert!(result.changed);
    assert!(root.join("products").join("coins.yml").is_file());
    assert_eq!(get(&root, "products/a.yaml"), b"mine: 1\n");
    assert_eq!(get(&root, "products/sub/x.yml"), b"mine: 2\n");
}
