use droidless_http::Body;
use serde_json::{Value, json};

use crate::home::{Home, Ran};

const APP: &str = "com.example.app";
const CONVERT: &str =
    "POST /androidpublisher/v3/applications/com.example.app/pricing:convertRegionPrices";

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

fn answer() -> Value {
    json!({
        "convertedRegionPrices": {
            "US": {
                "regionCode": "US",
                "price": {"currencyCode": "USD", "units": "4", "nanos": 990000000},
                "taxAmount": {"currencyCode": "USD", "units": "0"},
            },
            "DE": {
                "regionCode": "DE",
                "price": {"currencyCode": "EUR", "units": "5", "nanos": 490000000},
                "taxAmount": {"currencyCode": "EUR", "units": "0", "nanos": 870000000},
            },
        },
        "convertedOtherRegionsPrice": {
            "usdPrice": {"currencyCode": "USD", "units": "4", "nanos": 990000000},
            "eurPrice": {"currencyCode": "EUR", "units": "4", "nanos": 500000000},
        },
        "regionVersion": {"version": "2022/02"},
    })
}

#[test]
fn pricing_convert_prints_the_regions_version_when_google_answers() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, answer());
    // Act
    let ran = run(&home, &["pricing", "convert", "4.99", "USD"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        "DE  5.49 EUR  (tax 0.87 EUR)\n\
         US  4.99 USD  (tax 0 USD)\n\
         other regions  4.99 USD  4.50 EUR\n\
         regions version 2022/02\n"
    );
    assert_eq!(home.calls(), [CONVERT.to_owned()]);
    assert_eq!(
        last_body(&home),
        json!({"price": {"currencyCode": "USD", "units": "4", "nanos": 990000000}})
    );
}

#[test]
fn pricing_convert_holds_googles_answer_under_conversion_when_in_json_mode() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, answer());
    // Act
    let ran = run(&home, &["pricing", "convert", "4.99", "USD", "--json"]);
    // Assert
    assert_eq!(
        ran.json(),
        json!({"packageName": APP, "conversion": answer()})
    );
}

#[test]
fn pricing_convert_sends_the_tax_category_when_one_is_given() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, answer());
    // Act
    let ran = run(
        &home,
        &[
            "pricing",
            "convert",
            "1",
            "USD",
            "--tax-category",
            "digital",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        last_body(&home),
        json!({
            "price": {"currencyCode": "USD", "units": "1"},
            "productTaxCategoryCode": "digital",
        })
    );
}

#[test]
fn pricing_convert_is_exit_64_when_the_price_has_a_comma() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["pricing", "convert", "4,99", "EUR"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[usage] 4,99 EUR is not a price — write it as 4.99 USD"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn pricing_convert_is_exit_64_when_the_currency_is_lower_case() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["pricing", "convert", "4.99", "usd"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn pricing_convert_says_so_when_google_answers_no_regions() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    // Act
    let ran = run(&home, &["pricing", "convert", "4.99", "USD"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(ran.out, "Google converted no regions.\n");
}
