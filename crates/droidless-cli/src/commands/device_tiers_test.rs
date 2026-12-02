use droidless_http::Body;
use serde_json::{Value, json};

use crate::home::{Home, Ran};

const APP: &str = "com.example.app";
const CONFIGS: &str = "/androidpublisher/v3/applications/com.example.app/deviceTierConfigs";
const FOREVER: &str = "Device tier configs cannot be changed or deleted afterwards.";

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

fn config() -> Value {
    json!({
        "deviceGroups": [{
            "name": "high",
            "deviceSelectors": [{"deviceRam": {"minBytes": "8000000000"}}],
        }],
        "deviceTierSet": {"deviceTiers": [{"deviceGroupNames": ["high"], "level": 1}]},
    })
}

fn stored(id: &str) -> Value {
    let mut value = config();
    value["deviceTierConfigId"] = json!(id);
    value
}

#[test]
fn device_tiers_list_prints_ids_and_counts_when_play_has_two() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(
        200,
        json!({"deviceTierConfigs": [stored("7"), stored("5")]}),
    );
    // Act
    let ran = run(&home, &["device-tiers", "list"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.out,
        "7  1 tier, 1 device group\n5  1 tier, 1 device group\n"
    );
    assert_eq!(home.calls(), [format!("GET {CONFIGS}?pageSize=100")]);
}

#[test]
fn device_tiers_list_says_so_when_the_app_has_none() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, json!({}));
    // Act
    let ran = run(&home, &["device-tiers", "list"]);
    // Assert
    assert_eq!(ran.out, "No device tier configs found.\n");
}

#[test]
fn device_tiers_show_holds_google_json_when_in_json_mode() {
    // Arrange
    let home = Home::new(&[]).with_play();
    home.answer(200, stored("7"));
    // Act
    let ran = run(&home, &["device-tiers", "show", "7", "--json"]);
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json(),
        json!({"packageName": APP, "deviceTierConfig": stored("7")})
    );
    assert_eq!(home.calls(), [format!("GET {CONFIGS}/7")]);
}

#[test]
fn device_tiers_show_is_exit_64_when_the_id_is_not_digits() {
    // Arrange
    let home = Home::new(&[]).with_play();
    // Act
    let ran = run(&home, &["device-tiers", "show", "../7"]);
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("[usage] ../7 is not a device tier config ID"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn device_tiers_create_sends_the_file_when_it_fits_the_schema() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let file = home.file("tiers.json", &config().to_string());
    home.answer(200, stored("9"));
    // Act
    let ran = run(
        &home,
        &[
            "--yes",
            "device-tiers",
            "create",
            "--file",
            file.to_str().unwrap(),
            "--allow-unknown-devices",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        home.calls(),
        [format!("POST {CONFIGS}?allowUnknownDevices=true")]
    );
    assert_eq!(last_body(&home), config());
    assert!(ran.messages.contains(FOREVER), "{}", ran.messages);
    assert_eq!(ran.out, "Created device tier config 9.\n");
}

#[test]
fn device_tiers_create_reads_yaml_when_the_name_does_not_end_in_json() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let yaml = "deviceGroups:\n  - name: high\n    deviceSelectors:\n      - deviceRam:\n          minBytes: \"8000000000\"\ndeviceTierSet:\n  deviceTiers:\n    - deviceGroupNames: [high]\n      level: 1\n";
    let file = home.file("tiers.yml", yaml);
    home.answer(200, stored("9"));
    // Act
    let ran = run(
        &home,
        &[
            "--yes",
            "device-tiers",
            "create",
            "--file",
            file.to_str().unwrap(),
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(home.calls(), [format!("POST {CONFIGS}")]);
    assert_eq!(last_body(&home), config());
}

#[test]
fn device_tiers_create_is_exit_64_when_a_tier_has_level_zero() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let mut bad = config();
    bad["deviceTierSet"]["deviceTiers"][0]["level"] = json!(0);
    let file = home.file("tiers.json", &bad.to_string());
    // Act
    let ran = run(
        &home,
        &["device-tiers", "create", "--file", file.to_str().unwrap()],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("deviceTierSet.deviceTiers[].level 0 is Play's fallback tier — start at 1"),
        "{}",
        ran.messages
    );
    assert!(
        ran.messages
            .contains("is not a device tier config Google takes: 1 problem(s) — fix them"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn device_tiers_create_is_exit_64_when_the_file_sets_the_config_id() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let file = home.file("tiers.json", &stored("7").to_string());
    // Act
    let ran = run(
        &home,
        &["device-tiers", "create", "--file", file.to_str().unwrap()],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("deviceTierConfigId is set by Google — remove it"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn device_tiers_create_is_exit_64_naming_the_path_when_a_key_is_unknown() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let mut bad = config();
    bad["deviceGroups"][0]["deviceSelector"] = json!({});
    let file = home.file("tiers.json", &bad.to_string());
    // Act
    let ran = run(
        &home,
        &["device-tiers", "create", "--file", file.to_str().unwrap()],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages.contains("deviceGroups[].deviceSelector"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn device_tiers_create_is_exit_64_when_a_value_is_the_wrong_type() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let mut bad = config();
    bad["deviceTierSet"]["deviceTiers"][0]["level"] = json!("high");
    let file = home.file("tiers.json", &bad.to_string());
    // Act
    let ran = run(
        &home,
        &["device-tiers", "create", "--file", file.to_str().unwrap()],
    );
    // Assert
    assert_eq!(ran.code, 64, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("is not a device tier config Google takes: 1 problem(s)"),
        "{}",
        ran.messages
    );
    assert!(
        ran.messages
            .contains("deviceTierSet.deviceTiers[].level is not a whole number"),
        "{}",
        ran.messages
    );
    assert!(home.transport.sent().is_empty());
}

#[test]
fn device_tiers_create_prints_the_body_and_sends_nothing_when_dry_run() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let file = home.file("tiers.json", &config().to_string());
    // Act
    let ran = run(
        &home,
        &[
            "device-tiers",
            "create",
            "--file",
            file.to_str().unwrap(),
            "--dry-run",
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    let json = ran.json();
    assert_eq!(json["dryRun"], true);
    assert_eq!(json["changed"], false);
    assert_eq!(json["body"], config());
    assert!(ran.messages.contains(FOREVER), "{}", ran.messages);
    assert!(home.transport.sent().is_empty());
}

#[test]
fn device_tiers_create_is_exit_23_when_no_input_and_no_yes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let file = home.file("tiers.json", &config().to_string());
    // Act
    let ran = home.run(
        &[
            "--app",
            APP,
            "--no-input",
            "device-tiers",
            "create",
            "--file",
            file.to_str().unwrap(),
        ],
        true,
    );
    // Assert
    assert!(ran.refused_to_ask(), "{} {}", ran.code, ran.messages);
    assert!(home.calls().is_empty());
}

#[test]
fn device_tiers_create_asks_then_posts_when_answered_yes() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let file = home.file("tiers.json", &config().to_string());
    home.answer(200, stored("9"));
    // Act
    let ran = home.run_typing(
        &[
            "--app",
            APP,
            "device-tiers",
            "create",
            "--file",
            file.to_str().unwrap(),
        ],
        true,
        "y\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(
        ran.messages
            .contains("Create device tier config for com.example.app? It can never be deleted."),
        "{}",
        ran.messages
    );
    assert_eq!(home.calls(), [format!("POST {CONFIGS}")]);
}

#[test]
fn device_tiers_create_sends_nothing_when_the_answer_is_no() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let file = home.file("tiers.json", &config().to_string());
    // Act
    let ran = home.run_typing(
        &[
            "--app",
            APP,
            "device-tiers",
            "create",
            "--file",
            file.to_str().unwrap(),
        ],
        true,
        "n\n",
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert!(home.calls().is_empty());
    assert_eq!(ran.out, "Did not create a device tier config.\n");
}

#[test]
fn device_tiers_create_json_names_the_action_when_google_made_the_config() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let file = home.file("tiers.json", &config().to_string());
    home.answer(200, stored("9"));
    // Act
    let ran = run(
        &home,
        &[
            "--yes",
            "device-tiers",
            "create",
            "--file",
            file.to_str().unwrap(),
            "--json",
        ],
    );
    // Assert
    assert_eq!(ran.code, 0, "{}", ran.messages);
    assert_eq!(
        ran.json(),
        json!({
            "packageName": APP,
            "action": "create",
            "changed": true,
            "dryRun": false,
            "deviceTierConfig": stored("9"),
        })
    );
}

#[test]
fn device_tiers_create_refusal_has_one_dash_when_the_file_name_holds_one() {
    // Arrange
    let home = Home::new(&[]).with_play();
    let file = home.file("a \u{2014} b.json", "{");
    // Act
    let ran = run(
        &home,
        &["device-tiers", "create", "--file", file.to_str().unwrap()],
    );
    // Assert
    assert_eq!(ran.code, 10, "{}", ran.messages);
    assert!(
        ran.messages.contains("a; b.json is not valid JSON"),
        "{}",
        ran.messages
    );
    assert_eq!(
        ran.messages.matches(" \u{2014} ").count(),
        1,
        "{}",
        ran.messages
    );
}
