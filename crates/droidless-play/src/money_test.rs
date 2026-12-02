use droidless_core::parse_yaml_value;
use serde_json::json;

use super::*;

fn problem(path: &str, reason: &str) -> ShapeProblem {
    ShapeProblem {
        path: path.to_string(),
        reason: reason.to_string(),
    }
}

#[test]
fn parse_money_reads_units_and_nanos_when_given_a_decimal() {
    // Arrange
    let text = "4.99 USD";
    // Act
    let money = parse_money(text).unwrap();
    // Assert
    assert_eq!(
        money,
        json!({"currencyCode": "USD", "units": "4", "nanos": 990_000_000})
    );
}

#[test]
fn parse_money_reads_nine_decimals_when_given_the_smallest_amount() {
    // Arrange
    let text = "0.000000001 USD";
    // Act
    let money = parse_money(text).unwrap();
    // Assert
    assert_eq!(money["nanos"], json!(1));
    assert_eq!(money["units"], json!("0"));
}

#[test]
fn parse_money_leaves_nanos_out_when_the_amount_is_whole() {
    // Arrange
    let text = "1000000 JPY";
    // Act
    let money = parse_money(text).unwrap();
    // Assert
    assert_eq!(money, json!({"currencyCode": "JPY", "units": "1000000"}));
}

#[test]
fn parse_money_refuses_a_tenth_decimal_when_given_one() {
    // Arrange
    let text = "0.0000000001 USD";
    // Act
    let money = parse_money(text);
    // Assert
    assert!(money.is_err());
    assert!(parse_money("0.99 USD").is_ok());
}

#[test]
fn parse_money_refuses_a_comma_a_sign_or_a_lower_case_code_when_given_one() {
    // Arrange
    let texts = [
        "4,99 EUR", "-1 USD", "4.99 usd", "4.99", "+1 USD", "04 USD", "4. USD", ".5 USD",
    ];
    // Act
    let results: Vec<bool> = texts
        .iter()
        .map(|text| parse_money(text).is_err())
        .collect();
    // Assert
    assert_eq!(results, vec![true; texts.len()]);
}

#[test]
fn parse_money_refuses_nineteen_digits_when_given_them() {
    // Arrange
    let text = "1234567890123456789 USD";
    // Act
    let money = parse_money(text);
    // Assert
    assert!(money.is_err());
    assert!(parse_money("123456789012345678 USD").is_ok());
}

#[test]
fn money_text_writes_two_decimals_when_the_amount_has_a_fraction() {
    // Arrange
    let money = json!({"currencyCode": "EUR", "units": "4", "nanos": 900_000_000});
    // Act
    let text = money_text(&money);
    // Assert
    assert_eq!(text.as_deref(), Some("4.90 EUR"));
}

#[test]
fn money_text_writes_all_nine_decimals_when_the_amount_needs_them() {
    // Arrange
    let money = json!({"currencyCode": "USD", "units": "0", "nanos": 1});
    // Act
    let text = money_text(&money);
    // Assert
    assert_eq!(text.as_deref(), Some("0.000000001 USD"));
}

#[test]
fn money_text_writes_no_decimals_when_the_amount_is_whole() {
    // Arrange
    let money = json!({"currencyCode": "JPY", "units": "5"});
    // Act
    let text = money_text(&money);
    // Assert
    assert_eq!(text.as_deref(), Some("5 JPY"));
}

#[test]
fn money_text_reads_units_as_a_number_when_google_sends_one() {
    // Arrange
    let money = json!({"currencyCode": "USD", "units": 5});
    // Act
    let text = money_text(&money);
    // Assert
    assert_eq!(text.as_deref(), Some("5 USD"));
}

#[test]
fn money_text_reads_a_missing_units_as_zero_when_only_nanos_are_sent() {
    // Arrange
    let money = json!({"currencyCode": "USD", "nanos": 990_000_000});
    // Act
    let text = money_text(&money);
    // Assert
    assert_eq!(text.as_deref(), Some("0.99 USD"));
}

#[test]
fn money_text_gives_none_when_the_value_is_not_money() {
    // Arrange
    let values = [
        json!("4.99 USD"),
        json!({"units": "4"}),
        json!({"currencyCode": "usd", "units": "4"}),
        json!({"currencyCode": "USD", "units": "-4"}),
        json!({"currencyCode": "USD", "units": "4", "nanos": 1_000_000_000}),
        json!({"currencyCode": "USD", "units": "4", "nanos": -1}),
        json!({"currencyCode": "USD", "units": 4.5}),
    ];
    // Act
    let results: Vec<Option<String>> = values.iter().map(money_text).collect();
    // Assert
    assert_eq!(results, vec![None; values.len()]);
}

fn base_plan_with_price(price: Value) -> Value {
    json!({
        "basePlanId": "monthly",
        "regionalConfigs": [{"regionCode": "US", "price": price}],
    })
}

#[test]
fn to_wire_turns_price_text_into_money_when_the_shape_says_money() {
    // Arrange
    let plan = base_plan_with_price(json!("4.99 USD"));
    // Act
    let (wire, problems) = to_wire("BasePlan", &plan, &[]);
    // Assert
    assert!(problems.is_empty());
    assert_eq!(
        wire["regionalConfigs"][0]["price"],
        json!({"currencyCode": "USD", "units": "4", "nanos": 990_000_000})
    );
    assert_eq!(wire["basePlanId"], json!("monthly"));
}

#[test]
fn to_wire_accepts_a_money_object_when_written_in_full() {
    // Arrange
    let money = json!({"currencyCode": "USD", "units": "4", "nanos": 990_000_000});
    let plan = base_plan_with_price(money.clone());
    // Act
    let (wire, problems) = to_wire("BasePlan", &plan, &[]);
    // Assert
    assert!(problems.is_empty());
    assert_eq!(wire["regionalConfigs"][0]["price"], money);
}

#[test]
fn to_wire_names_the_path_when_a_key_is_not_a_field() {
    // Arrange
    let value = json!({"basePlans": [{"basePlanId": "m", "regionalConfig": []}]});
    // Act
    let (_, problems) = to_wire("Subscription", &value, &[]);
    // Assert
    assert_eq!(
        problems,
        vec![problem(
            "basePlans[].regionalConfig",
            "is not a field of BasePlan"
        )]
    );
}

#[test]
fn to_wire_names_the_path_when_a_price_is_a_number() {
    // Arrange
    let value = json!({"basePlans": [base_plan_with_price(json!(4.99))]});
    // Act
    let (_, problems) = to_wire("Subscription", &value, &[]);
    // Assert
    assert_eq!(
        problems,
        vec![problem(
            "basePlans[].regionalConfigs[].price",
            "is not a price droidless reads — write it as 4.99 USD"
        )]
    );
}

#[test]
fn to_wire_names_the_path_when_a_price_has_a_comma() {
    // Arrange
    let plan = base_plan_with_price(json!("4,99 EUR"));
    // Act
    let (_, problems) = to_wire("BasePlan", &plan, &[]);
    // Assert
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].path, "regionalConfigs[].price");
}

#[test]
fn to_wire_names_the_path_when_a_list_or_a_mapping_is_the_wrong_kind() {
    // Arrange
    let value = json!({"basePlans": {"basePlanId": "m"}, "listings": ["x"]});
    // Act
    let (_, problems) = to_wire("Subscription", &value, &[]);
    // Assert
    assert_eq!(
        problems,
        vec![
            problem("basePlans", "should be a list"),
            problem("listings[]", "should be a mapping"),
        ]
    );
}

#[test]
fn to_wire_keeps_region_no_as_text_when_read_from_yaml() {
    // Arrange
    let yaml = "basePlanId: monthly\nregionalConfigs:\n  - regionCode: NO\n    newSubscriberAvailability: true\n    price: 49 NOK\n";
    let value = parse_yaml_value(yaml, "base.yml").unwrap();
    // Act
    let (wire, problems) = to_wire("BasePlan", &value, &[]);
    // Assert
    assert!(problems.is_empty());
    assert_eq!(wire["regionalConfigs"][0]["regionCode"], json!("NO"));
    assert_eq!(
        wire["regionalConfigs"][0]["newSubscriberAvailability"],
        json!(true)
    );
}

#[test]
fn to_wire_leaves_out_the_extra_keys_when_named() {
    // Arrange
    let value = json!({"regionsVersion": "2022/02", "basePlans": []});
    // Act
    let (wire, problems) = to_wire("Subscription", &value, &["regionsVersion"]);
    // Assert
    assert!(problems.is_empty());
    assert_eq!(wire, json!({"basePlans": []}));
}

#[test]
fn to_wire_names_the_key_when_an_extra_key_is_not_named() {
    // Arrange
    let value = json!({"regionsVersion": "2022/02"});
    // Act
    let (_, problems) = to_wire("OneTimeProduct", &value, &[]);
    // Assert
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].path, "regionsVersion");
}

fn subscription_wire() -> Value {
    json!({
        "listings": [{"languageCode": "en-US", "title": "Pro", "benefits": ["No ads"]}],
        "basePlans": [{
            "basePlanId": "monthly",
            "state": "ACTIVE",
            "autoRenewingBasePlanType": {"billingPeriodDuration": "P1M"},
            "regionalConfigs": [
                {"regionCode": "US", "newSubscriberAvailability": true,
                 "price": {"currencyCode": "USD", "units": "4", "nanos": 990_000_000}},
                {"regionCode": "NO", "newSubscriberAvailability": true,
                 "price": {"currencyCode": "NOK", "units": "49"}},
                {"regionCode": "JP", "newSubscriberAvailability": false,
                 "price": {"currencyCode": "JPY", "units": "600"}},
            ],
        }],
    })
}

#[test]
fn from_wire_writes_prices_as_text_when_google_sends_money() {
    // Arrange
    let wire = subscription_wire();
    // Act
    let file = from_wire("Subscription", &wire);
    // Assert
    let configs = &file["basePlans"][0]["regionalConfigs"];
    assert_eq!(configs[0]["price"], json!("4.99 USD"));
    assert_eq!(configs[1]["price"], json!("49 NOK"));
    assert_eq!(configs[2]["price"], json!("600 JPY"));
    assert_eq!(configs[1]["regionCode"], json!("NO"));
}

#[test]
fn from_wire_then_to_wire_gives_googles_json_back_when_round_tripped() {
    // Arrange
    let wire = subscription_wire();
    // Act
    let (back, problems) = to_wire("Subscription", &from_wire("Subscription", &wire), &[]);
    // Assert
    assert!(problems.is_empty());
    assert_eq!(back, wire);
}

#[test]
fn from_wire_leaves_a_value_alone_when_it_is_not_money() {
    // Arrange
    let wire = json!({"basePlans": [{"regionalConfigs": [{"price": {"units": "x"}}]}]});
    // Act
    let file = from_wire("Subscription", &wire);
    // Assert
    assert_eq!(file, wire);
}

#[test]
fn redacted_hides_purchase_tokens_at_any_depth_when_an_order_holds_two() {
    // Arrange
    let order = json!({
        "orderId": "GPA.1",
        "purchaseToken": "SECRET-1",
        "nextPageToken": "page-2",
        "lineItems": [{"linkedPurchaseToken": "SECRET-2", "value": "5"}],
    });
    // Act
    let shown = redacted(order);
    // Assert
    assert_eq!(
        shown,
        json!({
            "orderId": "GPA.1",
            "purchaseToken": "<redacted>",
            "nextPageToken": "page-2",
            "lineItems": [{"linkedPurchaseToken": "<redacted>", "value": "5"}],
        })
    );
}

#[test]
fn to_wire_writes_units_as_text_when_a_money_object_gives_a_number() {
    // Arrange
    let plan = base_plan_with_price(json!({"currencyCode": "USD", "units": 5, "nanos": 0}));
    // Act
    let (wire, problems) = to_wire("BasePlan", &plan, &[]);
    // Assert
    assert!(problems.is_empty());
    assert_eq!(
        wire["regionalConfigs"][0]["price"],
        json!({"currencyCode": "USD", "units": "5"})
    );
}

#[test]
fn to_wire_names_the_path_when_a_money_object_has_an_extra_key() {
    // Arrange
    let plan = base_plan_with_price(json!({"currencyCode": "USD", "units": "5", "foo": 1}));
    // Act
    let (wire, problems) = to_wire("BasePlan", &plan, &[]);
    // Assert
    assert_eq!(
        problems,
        vec![problem(
            "regionalConfigs[].price.foo",
            "is not a field of Money"
        )]
    );
    assert_eq!(
        wire["regionalConfigs"][0]["price"],
        json!({"currencyCode": "USD", "units": "5"})
    );
}

#[test]
fn parse_money_leaves_nanos_out_when_the_decimals_are_zeros() {
    // Arrange
    let text = "5.00 USD";
    // Act
    let money = parse_money(text).unwrap();
    // Assert
    assert_eq!(money, parse_money("5 USD").unwrap());
}

#[test]
fn to_wire_names_the_path_when_a_price_text_is_malformed() {
    // Arrange
    let texts = [
        "4.99 usd",
        " 4.99 USD",
        "4.99  USD",
        "-1 USD",
        "1234567890123456789 USD",
    ];
    // Act
    let counts: Vec<usize> = texts
        .iter()
        .map(|text| {
            to_wire("BasePlan", &base_plan_with_price(json!(text)), &[])
                .1
                .len()
        })
        .collect();
    // Assert
    assert_eq!(counts, vec![1; texts.len()]);
}

#[test]
fn to_wire_keeps_yes_and_on_as_text_when_read_from_yaml() {
    // Arrange
    let yaml = "basePlanId: yes\nstate: on\n";
    let value = parse_yaml_value(yaml, "base.yml").unwrap();
    // Act
    let (wire, problems) = to_wire("BasePlan", &value, &[]);
    // Assert
    assert!(problems.is_empty());
    assert_eq!(wire, json!({"basePlanId": "yes", "state": "on"}));
}
