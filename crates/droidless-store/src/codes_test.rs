use std::sync::Arc;

use droidless_http::testing::ScriptedTransport;
use droidless_http::{Method, Response};
use droidless_manifest::MAX_VERSION_CODE;
use serde_json::json;

use super::*;
use crate::fixture_test::{PACKAGE, play_over};

const BASE: &str = "/androidpublisher/v3/applications/com.example.app/edits/e1";
const TODAY: (u32, u32, u32) = (2026, 12, 1);

fn on_play(codes: &[u32]) -> BTreeSet<u32> {
    codes.iter().copied().collect()
}

fn script(
    transport: &ScriptedTransport,
    bundles: serde_json::Value,
    apks: serde_json::Value,
    tracks: serde_json::Value,
) {
    transport.then_json(200, json!({"id": "e1", "expiryTimeSeconds": "1"}));
    transport.then_json(200, bundles);
    transport.then_json(200, apks);
    transport.then_json(200, tracks);
    transport.then(Response {
        status: 200,
        headers: Vec::new(),
        body: Vec::new(),
    });
}

#[test]
fn next_code_is_1_when_play_has_no_code() {
    // Arrange
    let none = on_play(&[]);
    // Act
    let code = next_code(&BuildNumber::Next, &none, TODAY).unwrap();
    // Assert
    assert_eq!(code, 1);
}

#[test]
fn next_code_is_highest_plus_one_when_next() {
    // Arrange
    let held = on_play(&[3, 41, 7]);
    // Act
    let code = next_code(&BuildNumber::Next, &held, TODAY).unwrap();
    // Assert
    assert_eq!(code, 42);
}

#[test]
fn next_code_is_exit_13_when_next_passes_the_most_play_allows() {
    // Arrange
    let held = on_play(&[MAX_VERSION_CODE]);
    // Act
    let error = next_code(&BuildNumber::Next, &held, TODAY).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 13);
    assert_eq!(
        error.to_string(),
        "[check] Play holds version code 2100000000, the most it allows — build with a version \
         code Play does not hold"
    );
}

#[test]
fn next_code_is_the_first_of_the_day_when_dated_and_none_today() {
    // Arrange
    let held = on_play(&[3, 26113001]);
    // Act
    let code = next_code(&BuildNumber::Dated, &held, TODAY).unwrap();
    // Assert
    assert_eq!(code, 26120101);
}

#[test]
fn next_code_follows_todays_highest_when_dated() {
    // Arrange
    let held = on_play(&[26120101, 26120103]);
    // Act
    let code = next_code(&BuildNumber::Dated, &held, TODAY).unwrap();
    // Assert
    assert_eq!(code, 26120104);
}

#[test]
fn next_code_is_exit_13_when_dated_reaches_100_in_a_day() {
    // Arrange
    let held = on_play(&[26120199]);
    // Act
    let error = next_code(&BuildNumber::Dated, &held, TODAY).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 13);
    assert_eq!(
        error.to_string(),
        "[check] Play holds the last dated version code of 2026-12-01, 26120199 — use build: next"
    );
}

#[test]
fn next_code_is_exit_13_when_dated_is_not_above_plays_highest() {
    // Arrange
    let held = on_play(&[26120599]);
    // Act
    let error = next_code(&BuildNumber::Dated, &held, TODAY).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 13);
    assert_eq!(
        error.to_string(),
        "[check] the dated version code 26120101 is not above 26120599, which Play holds — use \
         build: next"
    );
}

#[test]
fn next_code_is_the_integer_when_it_is_above_plays_highest() {
    // Arrange
    let held = on_play(&[5, 9]);
    // Act
    let code = next_code(&BuildNumber::Code(10), &held, TODAY).unwrap();
    // Assert
    assert_eq!(code, 10);
}

#[test]
fn next_code_is_exit_13_when_an_integer_is_not_above_plays_highest() {
    // Arrange
    let held = on_play(&[5, 9]);
    // Act
    let error = next_code(&BuildNumber::Code(9), &held, TODAY).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 13);
    assert_eq!(
        error.to_string(),
        "[check] build: 9 is not above 9, the highest version code on Play — use a higher number, \
         or build: next"
    );
}

#[test]
fn codes_on_play_joins_bundles_apks_and_releases_when_play_has_each() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script(
        &transport,
        json!({"bundles": [{"versionCode": 3}, {"versionCode": 5}]}),
        json!({"apks": [{"versionCode": 4}]}),
        json!({"tracks": [
            {"track": "alpha", "releases": [{"versionCodes": ["7", "3"]}, {"status": "draft"}]},
            {"track": "beta", "releases": [{"versionCodes": ["9"]}]},
            {"track": "internal"},
        ]}),
    );
    // Act
    let codes = play.read(PACKAGE, codes_on_play).unwrap();
    // Assert
    assert_eq!(codes, on_play(&[3, 4, 5, 7, 9]));
    let sent: Vec<String> = transport
        .sent()
        .iter()
        .filter(|request| request.method == Method::Get)
        .map(|request| request.url.path().to_string())
        .collect();
    assert_eq!(
        sent,
        [
            format!("{BASE}/bundles"),
            format!("{BASE}/apks"),
            format!("{BASE}/tracks")
        ]
    );
}

#[test]
fn codes_on_play_is_empty_when_play_holds_nothing() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script(&transport, json!({}), json!({}), json!({}));
    // Act
    let codes = play.read(PACKAGE, codes_on_play).unwrap();
    // Assert
    assert!(codes.is_empty());
}

#[test]
fn codes_on_play_is_exit_20_when_a_release_holds_a_code_that_is_not_a_number() {
    // Arrange
    let transport = Arc::new(ScriptedTransport::new());
    let play = play_over(&transport);
    script(
        &transport,
        json!({}),
        json!({}),
        json!({"tracks": [{"track": "alpha", "releases": [{"versionCodes": ["12x"]}]}]}),
    );
    // Act
    let error = play.read(PACKAGE, codes_on_play).unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 20);
    assert_eq!(
        error.to_string(),
        "[account] Play listed version code 12x, which droidless cannot read — run droidless \
         live-check, and report it"
    );
}
